// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Probe the two wires of a multi-finger switch under a resistive load.
//! Equal currents at each end alone cannot show how the two wires
//! redistribute current between fingers when both have a voltage drop.

use std::collections::{BTreeMap, BTreeSet};

use super::{
    Cards, Element,
    fit::Fit,
    solve::{Factor, Group, Resistor, inverse},
};

// With all wires ideal, the parallel probe resistors together contribute
// this fraction of the two wires' combined uniform-current resistance.
const LOAD: f64 = 0.5;

pub(super) struct Side<'a> {
    pub names: &'a [&'a str],
    pub edges: Vec<Resistor>,
    pub channels: Vec<Group>,
    pub index: usize,
}

struct Wire {
    n: usize,
    edges: Vec<Resistor>,
}

impl Wire {
    // Use consecutive node numbers, keeping the root at zero. Return
    // both the retained nodes and the new index of each old terminal.
    fn compact(fit: &Fit) -> (Self, Vec<usize>, Vec<usize>) {
        let mut ids = BTreeMap::from([(0, 0)]);
        let mut old = vec![0];
        let mut index = |i| {
            *ids.entry(i).or_insert_with(|| {
                old.push(i);
                old.len() - 1
            })
        };
        let edges = fit
            .resistors
            .iter()
            .map(|&(i, j, r)| (index(i), index(j), r))
            .collect();
        let mut map = vec![0; fit.weights.len()];
        for &(i, j) in &fit.terminals {
            map[i] = ids[&j];
        }
        (
            Self {
                n: ids.len(),
                edges,
            },
            old,
            map,
        )
    }

    fn mean(&self, pins: &[usize]) -> Option<f64> {
        let mut q = vec![0.; self.n];
        for &i in pins {
            q[i] += 1. / pins.len() as f64;
        }
        let v = Factor::new(self.n, &self.edges)?.unit(q)?;
        Some(pins.iter().map(|&i| v[i]).sum::<f64>() / pins.len() as f64)
    }

    // One resistor per finger between its actual contacts. Inject one
    // ampere at the other root and take it out at this one. Return the
    // resistance and current through each terminal of the first wire.
    fn probe(&self, other: &Self, pins: &[(usize, usize)], load: f64) -> Option<(f64, Vec<f64>)> {
        let n = self.n;
        let mut edges = self.edges.clone();
        edges.extend(other.edges.iter().map(|&(i, j, r)| (i + n, j + n, r)));
        let finger = load * pins.len() as f64;
        if !finger.is_finite() || finger <= 0. {
            return None;
        }
        edges.extend(pins.iter().map(|&(i, j)| (i, j + n, finger)));
        let v = Factor::new(n + other.n, &edges)?.solve(&vec![(n, 1)])?;
        let mut currents = vec![0.; n];
        for &(i, j) in pins {
            currents[i] += (v[j + n] - v[i]) / finger;
        }
        Some((v[n], currents))
    }

    // The small mesh has at most 16 non-root nodes.
    fn impedance(&self) -> Option<Vec<Vec<f64>>> {
        let mut y = vec![vec![0.; self.n - 1]; self.n - 1];
        for &(i, j, r) in &self.edges {
            if i > 0 {
                y[i - 1][i - 1] += 1. / r;
            }
            if j > 0 {
                y[j - 1][j - 1] += 1. / r;
            }
            if i > 0 && j > 0 {
                y[i - 1][j - 1] -= 1. / r;
                y[j - 1][i - 1] -= 1. / r;
            }
        }
        inverse(&y)
    }

    // Add t (diag(1/f) - 11') to the rail impedance on channel taps
    // only. This matrix annihilates the normalized contact-count vector
    // f. Group means, cross terms and the uniform-drive voltage spread
    // stay the same. Only nonuniform current costs more.
    fn with_penalty(&self, z: &[Vec<f64>], fraction: &[f64], t: f64) -> Option<Self> {
        let mut new = z.to_vec();
        for (i, u) in new.iter_mut().enumerate() {
            if fraction[i + 1] == 0. {
                continue;
            }
            for (j, p) in u.iter_mut().enumerate() {
                if fraction[j + 1] > 0. {
                    *p -= t;
                }
            }
            u[i] += t / fraction[i + 1];
        }
        // Keep the existing edges. If the desired impedance needs
        // new or negative conductances, the check below will fail.
        let y = inverse(&new)?;
        let mut edges = Vec::new();
        for &(i, j, _) in &self.edges {
            let (g, reverse, scale) = if i == 0 || j == 0 {
                let k = i.max(j) - 1;
                let g = y[k].iter().sum::<f64>();
                (g, g, y[k][k])
            } else {
                let (u, v) = (i - 1, j - 1);
                (-y[u][v], -y[v][u], y[u][u].min(y[v][v]))
            };
            // Both solves must resolve an existing mutual edge. Use
            // the stored orientation for its single reciprocal resistor.
            // Retain the previous mesh instead of failing the whole deck
            // at card emission if an attempted step cannot be printed.
            if !g.is_finite() || !reverse.is_finite() || g.min(reverse) <= 1e-12 * scale {
                return None;
            }
            let r = g.recip();
            if !r.is_finite()
                || r < magic_netlist::LEAST_OHMS
                || !matches!(circuit_cards::number(&ledare_literals::float(r), 0), Ok(v) if v > 0.)
            {
                return None;
            }
            edges.push((i, j, r));
        }
        let result = Self { n: self.n, edges };
        for (a, b) in result
            .impedance()?
            .iter()
            .flatten()
            .zip(new.iter().flatten())
        {
            if (a - b).abs() > 1e-8 * b.abs().max(1e-6) {
                return None;
            }
        }
        Some(result)
    }
}

fn tune(
    rail: &Side<'_>,
    shared: &Side<'_>,
    pins: &[(usize, usize)],
    models: &[(&[&str], Fit)],
) -> Option<Vec<Resistor>> {
    let (a, old, a_id) = Wire::compact(&models[rail.index].1);
    let (b, _, b_id) = Wire::compact(&models[shared.index].1);
    let mut fraction = vec![0.; a.n];
    let mut mapped = Vec::new();
    for &(i, j) in pins {
        let (x, y) = (a_id[i], b_id[j]);
        if x == 0 || y == 0 {
            return None;
        }
        fraction[x] += 1. / pins.len() as f64;
        mapped.push((x, y));
    }
    let mean = a.mean(&mapped.iter().map(|p| p.0).collect::<Vec<_>>())?;
    let load = LOAD * (mean + b.mean(&mapped.iter().map(|p| p.1).collect::<Vec<_>>())?);
    let original = |s: &Side| Wire {
        n: s.names.len(),
        edges: s.edges.clone(),
    };
    let (target, _) = original(rail).probe(&original(shared), pins, load)?;
    let (value, mut current) = a.probe(&b, &mapped, load)?;
    if value >= target * (1. - 5e-6) {
        return None;
    }
    let z = a.impedance()?;
    let mut t = 0.;
    let mut gap = target - value;
    let mut best = None;
    // At fixed total current, dissipation is stationary in the
    // individual flows. Its derivative in t is just the penalty at
    // the present currents. Take bounded Newton steps, backing off
    // when the updated mesh would be impossible to realize.
    for _ in 0..4 {
        let derivative = current
            .iter()
            .zip(&fraction)
            .filter(|(_, f)| **f > 0.)
            .map(|(i, f)| (i - f).powi(2) / f)
            .sum::<f64>();
        if derivative < 1e-10 || gap <= 0. {
            break;
        }
        let mut next = (t + gap / derivative).min(0.15 * mean);
        if next <= t {
            break;
        }
        let wire = (0..10).find_map(|_| {
            let candidate = a.with_penalty(&z, &fraction, next);
            if candidate.is_none() {
                next = 0.5 * (t + next);
            }
            candidate
        });
        let Some(wire) = wire else {
            break;
        };
        let Some((r, amps)) = wire.probe(&b, &mapped, load) else {
            break;
        };
        if (target - r).abs() >= gap {
            break;
        }
        t = next;
        current = amps;
        gap = target - r;
        best = Some(wire);
        if gap.abs() < 1e-10 * target {
            break;
        }
    }
    Some(
        best?
            .edges
            .iter()
            .map(|&(i, j, r)| (old[i], old[j], r))
            .collect(),
    )
}

// Pair by actual finger cards, including reversed source and drain.
// Change only a single-channel rail, never the wire it shares with the
// other switch. All contacts on both groups must be accounted for.
pub(super) fn adjust(cards: &Cards, sides: &[Side<'_>], models: &mut [(&[&str], Fit)]) {
    if sides.len() < 2 {
        return;
    }
    let mut contacts = BTreeMap::new();
    for (wire, side) in sides.iter().enumerate() {
        contacts.insert(side.names[0], (wire, 0, 0));
        for (channel, g) in side.channels.iter().enumerate() {
            for &(i, _) in g {
                contacts.insert(side.names[i], (wire, channel, i));
            }
        }
    }
    let mut pairs = BTreeMap::<_, Vec<_>>::new();
    let mut rooted = BTreeSet::new();
    for card in &cards.cards {
        let Some(Element::Device(d)) = &card.element else {
            continue;
        };
        let [drain, _, source, _] = d.nets.as_slice() else {
            continue;
        };
        let (Some(&start), Some(&end)) =
            (contacts.get(drain.as_str()), contacts.get(source.as_str()))
        else {
            continue;
        };
        let (a, b) = if sides[start.0].channels.len() == 1 {
            (start, end)
        } else {
            (end, start)
        };
        if sides[a.0].channels.len() != 1 || sides[b.0].channels.len() != 2 {
            continue;
        }
        if a.2 == 0 || b.2 == 0 {
            rooted.insert((a.0, b.0));
            continue;
        }
        pairs.entry((a.0, b.0, b.1)).or_default().push((a.2, b.2));
    }
    for ((a, b, j), mut pins) in pairs {
        let total = |g: &Group| g.iter().map(|t| t.1).sum::<usize>();
        if rooted.contains(&(a, b))
            || pins.len() != total(&sides[a].channels[0])
            || pins.len() != total(&sides[b].channels[j])
        {
            continue;
        }
        pins.sort_unstable();
        if let Some(new) = tune(&sides[a], &sides[b], &pins, models) {
            models[sides[a].index].1.resistors = new;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use circuit_cards_testing::cards;

    fn rail() -> Wire {
        // Two channel taps and a body contact.
        Wire {
            n: 4,
            edges: vec![
                (0, 1, 1.),
                (0, 2, 2.),
                (1, 2, 4.),
                (0, 3, 2.),
                (1, 3, 5.),
                (2, 3, 3.),
            ],
        }
    }

    fn reference() -> Wire {
        let wire = rail();
        wire.with_penalty(
            &wire.impedance().unwrap(),
            &[0., 1. / 3., 2. / 3., 0.],
            0.032,
        )
        .unwrap()
    }

    #[test]
    fn change_the_load_response_but_not_the_uniform_or_body_response() {
        let wire = rail();
        let other = reference();
        let uniform = vec![(1, 1), (2, 2)];
        let body = vec![(3, 1)];
        let asymmetric = vec![(1, 1)];
        let response =
            |wire: &Wire, g: &Group| Factor::new(wire.n, &wire.edges).unwrap().solve(g).unwrap();
        for g in [&uniform, &body] {
            for (p, q) in response(&wire, g).iter().zip(response(&other, g)) {
                assert!((p - q).abs() < 1e-12);
            }
        }
        let a = response(&wire, &asymmetric);
        let b = response(&other, &asymmetric);
        assert!((b[1] - a[1] - 0.064).abs() < 1e-12);
        assert!((b[2] - a[2] + 0.032).abs() < 1e-12);
        assert!((b[3] - a[3]).abs() < 1e-12);
        assert!(
            wire.with_penalty(&wire.impedance().unwrap(), &[0., 1. / 3., 2. / 3., 0.], 5.)
                .is_none()
        );
    }

    #[test]
    fn refuse_unresolved_or_unprintable_adjustments() {
        // A spurious conductance could otherwise make a formally
        // positive mesh when a step has almost deleted an edge.
        for edges in [
            vec![(0, 1, 1.), (0, 2, 1.), (1, 2, 1e14)],
            vec![(0, 1, 1.), (0, 2, 1e14), (1, 2, 1.)],
            vec![(0, 1, 2e100), (0, 2, 2e100), (1, 2, 2e100)],
        ] {
            let input = Wire { n: 3, edges };
            let z = input.impedance().unwrap();
            assert!(input.with_penalty(&z, &[0., 0.5, 0.5], 0.).is_none());
        }
    }

    #[test]
    fn stop_at_the_cap_or_back_off_before_a_mutual_goes_negative() {
        let pair = [(1, 1), (2, 2)];
        for mutual in [1., 100.] {
            let rail = Wire {
                n: 3,
                edges: vec![(0, 1, 1.), (0, 2, 3.), (1, 2, mutual)],
            };
            let mut original = Side {
                names: &["v", "a", "b"],
                edges: rail.edges.clone(),
                channels: vec![vec![(1, 1), (2, 1)]],
                index: 0,
            };
            let shared = Side {
                names: &["x", "c", "d"],
                edges: vec![(0, 1, 1.), (0, 2, 1.)],
                channels: vec![vec![(1, 1), (2, 1)]],
                index: 1,
            };
            let model = |resistors| Fit {
                terminals: pair.to_vec(),
                weights: (0..3).map(|i| vec![(i, 1.)]).collect(),
                resistors,
            };
            let models = [
                (original.names, model(rail.edges.clone())),
                (shared.names, model(shared.edges.clone())),
            ];
            assert!(tune(&original, &shared, &pair, &models).is_none());
            // Make the target unreachable. For equal tap fractions the
            // mutual impedance decreases by exactly t. At 100 ohms it
            // hits zero before the step ceiling.
            for (_, _, r) in &mut original.edges {
                *r *= 2.;
            }
            let result = Wire {
                n: 3,
                edges: tune(&original, &shared, &pair, &models).unwrap(),
            };
            let limit = 0.15 * rail.mean(&[1, 2]).unwrap();
            let z = rail.impedance().unwrap()[0][1];
            let step = z - result.impedance().unwrap()[0][1];
            if mutual == 1. {
                assert!(z > limit && (step - limit).abs() < 1e-12);
            } else {
                assert!(z < limit && step > 0. && step < z);
            }
        }
    }

    #[test]
    fn require_a_complete_pair_and_leave_the_other_channel_alone() {
        let a = ["v", "a", "b", "body"];
        let b = ["x", "c", "d", "e"];
        let shared = Wire {
            n: 4,
            edges: vec![(0, 1, 1.), (0, 2, 1.3), (0, 3, 1.), (1, 2, 3.), (2, 3, 2.)],
        };
        let build = |s: &str| {
            let cards = cards(s);
            let unchanged = |edges| Fit {
                terminals: vec![(1, 1), (2, 2), (3, 3)],
                weights: (0..4).map(|i| vec![(i, 1.)]).collect(),
                resistors: edges,
            };
            let mut models = vec![
                (&a[..], unchanged(rail().edges)),
                (&b[..], unchanged(shared.edges.clone())),
            ];
            let sides = [
                Side {
                    names: &a,
                    edges: reference().edges,
                    channels: vec![vec![(1, 1), (2, 2)]],
                    index: 0,
                },
                Side {
                    names: &b,
                    edges: shared.edges.clone(),
                    channels: vec![vec![(1, 1), (2, 2)], vec![(3, 1)]],
                    index: 1,
                },
            ];
            adjust(&cards, &sides, &mut models);
            assert_eq!(models[1].1.resistors, shared.edges);
            models.remove(0).1.resistors
        };
        let raw = "X1 a g c body fet\nX2 b g d body fet\nX3 d g b body fet";
        let adjusted = build(raw);
        assert_ne!(adjusted, rail().edges);
        assert_eq!(
            adjusted,
            build("X3 b g d body fet\nX2 d g b body fet\nX1 c g a body fet")
        );
        assert_eq!(build("X1 a g c body fet\nX2 b g d body fet"), rail().edges);
        assert_eq!(build(&format!("{raw}\nX4 v g x body fet")), rail().edges);
        assert_eq!(adjusted.len(), rail().edges.len());
        for ((i, j, x), (k, l, y)) in adjusted.into_iter().zip(reference().edges) {
            assert_eq!((i, j), (k, l));
            assert!((x / y - 1.).abs() < 1e-7, "{x} vs {y}");
        }
    }
}
