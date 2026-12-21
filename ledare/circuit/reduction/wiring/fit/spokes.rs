// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A second current distribution on a many-finger channel. In addition
//! to uniform current, try drawing more at fingers near diffusion ends.
//! No simulation results or process-specific model coefficients enter
//! the fit. Each MOS still has its own geometry in the simulation.

use std::collections::BTreeMap;

use circuit_rust_proto::ledare::{Cards, cards::card::Element};

use super::{Factor, Fit, Group, MAX_TAPS, Resistor, average, bands, normalize, smaller};

const MIN: f64 = magic_netlist::LEAST_OHMS;

pub(in crate::wiring) type Geometry<'a> = BTreeMap<&'a str, Vec<f64>>;

// The inverse distances from the middle of a channel to the two
// diffusion edges also enter the simulator's stress calculation. Sort
// the values at a shared contact for card-order independent summation.
pub(in crate::wiring) fn geometry(cards: &Cards) -> Geometry<'_> {
    let mut result = BTreeMap::<_, Vec<_>>::new();
    for card in &cards.cards {
        let Some(Element::Device(d)) = &card.element else {
            continue;
        };
        if d.nets.len() != 4 {
            continue;
        }
        let value = |name: &str| {
            d.parameters
                .iter()
                .find(|p| p.name == name)
                .and_then(|p| circuit_cards::number(&p.value, 0).ok())
                .filter(|v| *v > 0.)
        };
        let (Some(sa), Some(sb), Some(l)) = (value("sa"), value("sb"), value("l")) else {
            continue;
        };
        let inverse = 1. / (sa + 0.5 * l) + 1. / (sb + 0.5 * l);
        for i in [0, 2] {
            result.entry(d.nets[i].as_str()).or_default().push(inverse);
        }
    }
    for values in result.values_mut() {
        values.sort_unstable_by(f64::total_cmp);
    }
    result
}

// Cluster in the plane of uniform-current drop and diffusion geometry,
// both standardized. Start at the most distant contact from the mean,
// then choose the farthest from the centers already taken. A fixed
// number of weighted Lloyd iterations bounds the cost.
fn partition(group: &Group, x: &[f64], y: &[f64], count: usize) -> Vec<Group> {
    let mut centers = vec![(0., 0.)];
    let distance = |&(a, b): &(f64, f64), i: usize| (a - x[i]).powi(2) + (b - y[i]).powi(2);
    for step in 0..count {
        let (score, i) = group
            .iter()
            .map(|&(i, _)| {
                (
                    centers
                        .iter()
                        .map(|c| distance(c, i))
                        .fold(f64::INFINITY, f64::min),
                    i,
                )
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .unwrap();
        if score < 1e-12 {
            break;
        }
        if step == 0 {
            centers.clear();
        }
        centers.push((x[i], y[i]));
    }
    let mut parts = Vec::new();
    for _ in 0..5 {
        parts = vec![vec![]; centers.len()];
        for &(i, w) in group {
            let j = (0..centers.len())
                .min_by(|&a, &b| distance(&centers[a], i).total_cmp(&distance(&centers[b], i)))
                .unwrap();
            parts[j].push((i, w));
        }
        parts.retain(|p| !p.is_empty());
        centers = parts
            .iter()
            .map(|p| (average(p, x), average(p, y)))
            .collect();
    }
    parts
}

struct Response {
    // Voltage under uniform unit current across channel contacts.
    channel: Vec<f64>,
    // Under unit current modulated by standardized geometry (net zero).
    difference: Vec<f64>,
    // Under uniform unit current across body contacts.
    body: Vec<f64>,
    // Contact-wise standardized drop and geometry for clustering.
    drop: Vec<f64>,
    geometry: Vec<f64>,
    // Mean impedance for the two contact groups and their shared path.
    channel_r: f64,
    body_r: f64,
    shared: f64,
    // Dissipation under the zero-sum excitation.
    loss: f64,
}

impl Response {
    fn new(
        nodes: &[&str],
        edges: &[Resistor],
        groups: &[Group],
        geometry: &Geometry<'_>,
    ) -> Option<Self> {
        let n = nodes.len();
        let g = &groups[0];
        let mut d = vec![0.; n];
        for &(i, w) in g {
            let a = geometry.get(nodes[i])?;
            if a.len() != w {
                return None;
            }
            d[i] = a.iter().sum::<f64>() / w as f64;
        }
        let factor = Factor::new(n, edges)?;
        let channel = factor.solve(g)?;
        let center = average(g, &d);
        let channel_r = average(g, &channel);
        let count = g.iter().map(|p| p.1).sum::<usize>() as f64;
        let mean =
            |f: &dyn Fn(usize) -> f64| g.iter().map(|&(i, w)| f(i) * w as f64 / count).sum::<f64>();
        let spread = mean(&|i| (d[i] / center - 1.).powi(2)).sqrt();
        let sigma = mean(&|i| (channel[i] - channel_r).powi(2)).sqrt();
        if center <= 0.
            || !center.is_finite()
            || spread < 1e-6
            || sigma < 1e-9 * channel_r
            || !spread.is_finite()
            || !sigma.is_finite()
            || sigma <= 0.
        {
            return None;
        }

        // Factor::unit accepts nonnegative currents. Obtain the response
        // to the signed pattern by linearity after the second solve.
        let mut load = vec![0.; n];
        let mut geometry = vec![0.; n];
        for &(i, w) in g {
            load[i] = d[i] / center * w as f64 / count;
            geometry[i] = (d[i] / center - 1.) / spread;
        }
        let u = factor.unit(load)?;
        let difference: Vec<_> = u
            .iter()
            .zip(&channel)
            .map(|(&a, &b)| (a - b) / spread)
            .collect();
        let loss = mean(&|i| geometry[i] * difference[i]);
        if !loss.is_finite() || loss <= 0. {
            return None;
        }
        let drop = channel.iter().map(|a| (a - channel_r) / sigma).collect();
        let (body, body_r, shared) = if let Some(b) = groups.get(1) {
            let body = factor.solve(b)?;
            let body_r = average(b, &body);
            let shared = (average(b, &channel) + average(g, &body)) * 0.5;
            // The common stem must precede every channel contact in a
            // spoke model. A tapped return can join even beyond the
            // channel mean. Check those limits in the respective fits.
            if shared < MIN || body_r - shared < MIN {
                return None;
            }
            (body, body_r, shared)
        } else {
            (vec![0.; n], 0., 0.)
        };
        Some(Self {
            channel,
            difference,
            body,
            drop,
            geometry,
            channel_r,
            body_r,
            shared,
            loss,
        })
    }
}

// One point per tap in the space of the three excitations. A wire
// capacitor connects to a convex combination along its nearest segment.
type Point = [f64; 3];
struct Segment {
    ends: (usize, usize),
    start: Point,
    end: Point,
}

impl Response {
    fn weights(&self, i: usize, segments: &[Segment]) -> Option<Vec<(usize, f64)>> {
        let scale = [
            self.channel_r,
            self.channel_r,
            if self.body_r > 0. { self.body_r } else { 1. },
        ];
        let point = [self.channel[i], self.difference[i], self.body[i]];
        let mut best = f64::INFINITY;
        let mut record = None;
        for &Segment {
            ends: (l, m),
            start: p,
            end: q,
        } in segments
        {
            let x = [0, 1, 2].map(|j| (point[j] - p[j]) / scale[j]);
            let y = [0, 1, 2].map(|j| (q[j] - p[j]) / scale[j]);
            let dot = |a: Point, b: Point| a.iter().zip(b).map(|(s, t)| s * t).sum::<f64>();
            let lambda = (dot(x, y) / dot(y, y)).clamp(0., 1.);
            let e = (0..3).map(|j| (x[j] - lambda * y[j]).powi(2)).sum::<f64>();
            if e < best {
                best = e;
                record = normalize([(l, 1. - lambda), (m, lambda)]);
            }
        }
        record
    }

    // On the body arm the current flows through successive taps.
    // The part of the mean impedance common with the channel is in
    // series with both arms. Taper as for the single-group ladder.
    fn ladder(&self, group: &Group) -> Option<Vec<(Group, f64, f64)>> {
        (1..=MAX_TAPS).rev().find_map(|count| {
            let mut left = group.iter().map(|p| p.1).sum::<usize>();
            let total = left as f64;
            let mut head = self.shared;
            let mut arm = Vec::new();
            for p in bands(group, &self.body, count) {
                let tap = average(&p, &self.body);
                let r = (tap - head) * (total / left as f64);
                if r < MIN || !r.is_finite() {
                    return None;
                }
                head = tap;
                left -= p.iter().map(|x| x.1).sum::<usize>();
                arm.push((p, tap, r));
            }
            Some(arm)
        })
    }
}

struct Spoke {
    contacts: Group,
    fraction: f64,
    drop: f64,
    pattern: f64,
}

impl Response {
    // A group with current fraction f and mean drop v needs a
    // (v - stem)/f branch to keep that drop. Under the signed pattern
    // t the common stem carries no current and the branches dissipate
    // sum(f (v - stem) t²). Match the original loss when a passive
    // stem permits it. Otherwise retain the uniform response exactly.
    fn stem(&self, spokes: &[Spoke]) -> Option<f64> {
        let spread = spokes
            .iter()
            .map(|s| s.fraction * s.pattern * s.pattern)
            .sum::<f64>();
        let end = spokes.iter().map(|s| s.drop).fold(f64::INFINITY, f64::min) - MIN * 1.001;
        if spread < 1e-8 || end < self.shared {
            return None;
        }
        let loss = spokes
            .iter()
            .map(|s| s.fraction * s.drop * s.pattern * s.pattern)
            .sum::<f64>();
        let stem = ((loss - self.loss) / spread).clamp(self.shared, end);
        if !stem.is_finite() {
            return None;
        }
        Some(if stem - self.shared < MIN {
            self.shared
        } else {
            stem
        })
    }

    fn network(
        &self,
        groups: &[Group],
        edges: usize,
        taps: usize,
        body: &[(Group, f64, f64)],
    ) -> Option<Fit> {
        let g = &groups[0];
        let n = self.channel.len();
        let count = g.iter().map(|p| p.1).sum::<usize>() as f64;
        let spokes: Vec<_> = partition(g, &self.drop, &self.geometry, taps)
            .into_iter()
            .map(|p| {
                let fraction = p.iter().map(|m| m.1).sum::<usize>() as f64 / count;
                Spoke {
                    fraction,
                    drop: average(&p, &self.channel),
                    pattern: average(&p, &self.geometry),
                    contacts: p,
                }
            })
            .collect();
        let k = spokes.len() + body.len() + usize::from(!body.is_empty());
        if !smaller(k + 1, n) || k + 1 > edges {
            return None;
        }
        let stem = self.stem(&spokes)?;
        let mut pool = (1..n).filter(|&j| {
            !spokes.iter().any(|a| a.contacts[0].0 == j) && !body.iter().any(|a| a.0[0].0 == j)
        });
        let mut terminals = Vec::new();
        let mut resistors = Vec::new();
        let mut segments = Vec::new();
        let mut base = 0;
        if !body.is_empty() {
            base = pool.next()?;
            resistors.push((0, base, self.shared));
            segments.push(Segment {
                ends: (0, base),
                start: [0.; 3],
                end: [self.shared, 0., self.shared],
            });
            let mut last = base;
            let mut y = self.shared;
            for (p, tap, r) in body {
                let name = p[0].0;
                resistors.push((last, name, *r));
                segments.push(Segment {
                    ends: (last, name),
                    start: [self.shared, 0., y],
                    end: [self.shared, 0., *tap],
                });
                for &(i, _) in p {
                    terminals.push((i, name));
                }
                last = name;
                y = *tap;
            }
        }
        let head = [stem, 0., self.shared];
        if stem > self.shared {
            let j = pool.next()?;
            resistors.push((base, j, stem - self.shared));
            segments.push(Segment {
                ends: (base, j),
                start: [self.shared, 0., self.shared],
                end: head,
            });
            base = j;
        }
        for s in spokes {
            let name = s.contacts[0].0;
            let resistance = (s.drop - stem) / s.fraction;
            if resistance < MIN || !resistance.is_finite() {
                return None;
            }
            resistors.push((base, name, resistance));
            let end = [s.drop, s.pattern * (s.drop - stem), self.shared];
            segments.push(Segment {
                ends: (base, name),
                start: head,
                end,
            });
            for (i, _) in s.contacts {
                terminals.push((i, name));
            }
        }
        let weights = (0..n)
            .map(|i| self.weights(i, &segments))
            .collect::<Option<_>>()?;
        Some(Fit {
            terminals,
            resistors,
            weights,
        })
    }
}

// The body does not always branch off before the first channel tap.
// A uniform channel current develops the cross impedance at some
// point *along* the channel ladder. Insert the junction there. Below
// the junction a unit body current takes the same route as the channel
// current but carries a full ampere through every segment. Thus the
// start of the body ladder is the resistance of that route, which can
// exceed the cross impedance. Refuse an arm we cannot make passively.
impl Response {
    fn tapped(&self, groups: &[Group], k: usize, original: usize) -> Option<Fit> {
        let [channel, body] = groups else { return None };
        let count = |g: &Group| g.iter().map(|p| p.1).sum::<usize>() as f64;
        let n = self.channel.len();
        let taps = bands(channel, &self.channel, k);
        let mut prefix = 0.;
        let mut head = 0.;
        let mut left = 1.;
        for g in &taps {
            let v = average(g, &self.channel);
            prefix += (v.min(self.shared) - head) / left;
            head = v;
            if v >= self.shared {
                break;
            }
            left -= count(g) / count(channel);
        }
        if head < self.shared {
            return None;
        }
        let split = head != self.shared;
        // A body band may fit at the junction but put the next tap
        // too close. Check every segment before committing to a split.
        // On this tree both ladders use the same normalized current
        // arithmetic. Leave the existing Spokes fit bit-for-bit intact.
        let arm = (1..=MAX_TAPS).rev().find_map(|size| {
            let parts = bands(body, &self.body, size);
            let kept = taps.len() + parts.len() + usize::from(split);
            if !smaller(kept, n) || kept > original {
                return None;
            }
            let mut arm = Vec::new();
            let mut head = prefix;
            let mut left = 1.;
            for g in parts {
                let y = average(&g, &self.body);
                let r = (y - head) / left;
                if !r.is_finite() || r < MIN {
                    return None;
                }
                head = y;
                left -= count(&g) / count(body);
                arm.push((g, y, r));
            }
            Some(arm)
        })?;
        let junction = if split {
            Some((1..n).find(|j| {
                !taps.iter().any(|p| p[0].0 == *j) && !arm.iter().any(|(p, _, _)| p[0].0 == *j)
            })?)
        } else {
            None
        };
        let mut segments = vec![];
        let mut terminals = vec![];
        let mut resistors = vec![];
        let mut v = [0.; 3];
        let mut prev = 0;
        let mut left = 1.;
        let mut pattern = 0.;
        let mut join = None;
        for g in taps {
            let u = average(&g, &self.channel);
            let name = g[0].0;
            let split = junction
                .filter(|_| v[0] < self.shared && self.shared < u)
                .map(|j| (j, self.shared));
            for (endpoint, y) in split.into_iter().chain([(name, u)]) {
                let r = (y - v[0]) / left;
                if !r.is_finite() || r < MIN {
                    return None;
                }
                let new = [
                    y,
                    v[1] + r * pattern,
                    v[2] + if y <= self.shared { r } else { 0. },
                ];
                segments.push(Segment {
                    ends: (prev, endpoint),
                    start: v,
                    end: new,
                });
                resistors.push((prev, endpoint, r));
                v = new;
                prev = endpoint;
                if y == self.shared {
                    join = Some((prev, v));
                }
            }
            let fraction = count(&g) / count(channel);
            left -= fraction;
            pattern -= fraction * average(&g, &self.geometry);
            for (i, _) in g {
                terminals.push((i, name));
            }
        }
        let (mut prev, mut v) = join?;
        for (g, y, r) in arm {
            let name = g[0].0;
            let new = [v[0], v[1], y];
            segments.push(Segment {
                ends: (prev, name),
                start: v,
                end: new,
            });
            resistors.push((prev, name, r));
            prev = name;
            v = new;
            for (i, _) in g {
                terminals.push((i, name));
            }
        }
        let weights = (0..n)
            .map(|i| self.weights(i, &segments))
            .collect::<Option<_>>()?;
        Some(Fit {
            terminals,
            resistors,
            weights,
        })
    }
}

pub(super) fn fit(
    nodes: &[&str],
    edges: &[Resistor],
    groups: &[Group],
    geometry: &Geometry<'_>,
    paired: bool,
) -> Option<Fit> {
    let response = Response::new(nodes, edges, groups, geometry)?;
    let body = match groups.get(1) {
        Some(b) => response.ladder(b)?,
        None => Vec::new(),
    };
    (3..=MAX_TAPS.min(groups[0].len()))
        .rev()
        .find_map(|k| response.network(groups, edges.len(), k, &body))
        .or_else(|| {
            if paired && groups.len() == 2 {
                (3..=MAX_TAPS.min(groups[0].len()))
                    .rev()
                    .find_map(|k| response.tapped(groups, k, edges.len()))
            } else {
                None
            }
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use circuit_cards_testing::cards;

    #[test]
    fn stress_geometry_of_two_fingers_sharing_a_contact() {
        let c = cards(
            "X1 a g b b fet l=2u sa=1u sb=3u\nX2 c g a b fet sb=4u sa=4u l=2u\nX3 x g y b fet l=1u\nX4 s g d b fet sa=1u sb=0 l=1u",
        );
        let d = geometry(&c);
        assert_eq!(d.len(), 3);
        assert_eq!(d["a"], [d["c"][0], d["b"][0]]);
        assert!((d["a"][0] - 4e5).abs() < 1e-8);
        assert!((d["a"][1] - 7.5e5).abs() < 1e-8);
    }

    #[test]
    fn recover_the_common_stem_and_the_body_ladder() {
        // The channel and the body share 2 ohms. The channel alone
        // has 3 more in common. Its eight branches have 8 to 64 ohms
        // each. All contacts carry two fingers. The last four nodes
        // are unterminated stubs.
        let mut edges = vec![(0, 1, 2.), (1, 2, 3.), (1, 11, 4.), (11, 12, 8.)];
        for i in 3..=10 {
            edges.push((2, i, 8. * (i - 2) as f64));
        }
        for i in 13..=16 {
            edges.push((1, i, 4.));
        }
        let names = [
            "port", "a", "b", "f0", "f1", "f2", "f3", "f4", "f5", "f6", "f7", "tap1", "tap2", "i",
            "j", "k", "l",
        ];
        let groups = [(3..=10).map(|i| (i, 2)).collect(), vec![(11, 8), (12, 8)]];
        let mut d: Geometry<'_> = (3..=10).map(|i| (names[i], vec![i as f64; 2])).collect();
        let recovered = fit(&names, &edges, &groups, &d, false).unwrap();
        let mut expected = BTreeMap::new();
        for &(i, j, r) in &edges[..12] {
            expected.insert((i, j), r);
        }
        for (i, j, r) in recovered.resistors {
            let v = expected.remove(&(i, j)).unwrap();
            assert!((r - v).abs() < 1e-10, "{i} {j} {r} != {v}");
        }
        assert!(expected.is_empty());
        assert_eq!(recovered.terminals.len(), 10);
        assert!(recovered.terminals.iter().all(|(i, j)| i == j));
        for (i, weights) in recovered.weights.iter().enumerate() {
            assert_eq!(weights.len(), 1);
            assert_eq!(weights[0], (if i < 13 { i } else { 1 }, 1.));
        }
        d.remove("f2");
        assert!(fit(&names, &edges, &groups, &d, false).is_none());
        d.insert("f2", vec![5.]);
        assert!(fit(&names, &edges, &groups, &d, false).is_none());
        for v in d.values_mut() {
            *v = vec![7.; 2];
        }
        assert!(fit(&names, &edges, &groups, &d, false).is_none());
    }
    #[test]
    fn tap_the_body_partway_along_the_channel() {
        // Two branches of unequal impedance feed a single channel.
        // The long body return attaches to the farther branch.
        let mut edges = vec![(0, 1, 1.), (1, 2, 0.25)];
        let mut groups = vec![vec![], vec![]];
        for i in 0..28 {
            let k = 3 + i;
            edges.push((1 + i % 2, k, (i % 7 + 1) as f64));
            groups[0].push((k, 1));
            let m = k + 28;
            edges.push((if i == 0 { 2 } else { m - 1 }, m, 6.));
            groups[1].push((m, 1));
        }
        let names: Vec<_> = (0..59).map(|i| format!("k{i}")).collect();
        let nodes: Vec<_> = names.iter().map(String::as_str).collect();
        let geometry: Geometry<'_> = groups[0]
            .iter()
            .map(|&(i, _)| (nodes[i], vec![1. + (i % 5) as f64]))
            .collect();
        // Both the mesh and the common stem before the first channel
        // tap fail. The new junction still admits a passive fit.
        assert!(super::super::balanced::fit(59, &edges, &groups, 1).is_none());
        assert!(fit(&nodes, &edges, &groups, &geometry, false).is_none());
        let fit = fit(&nodes, &edges, &groups, &geometry, true).unwrap();
        let taps: BTreeMap<_, _> = fit.terminals.iter().copied().collect();
        assert_eq!(taps.len(), 56);
        assert_eq!(fit.weights.len(), nodes.len());
        assert!(fit.resistors.len() <= edges.len());
        let mut mapping = BTreeMap::from([(0, 0)]);
        let mut reduced = Vec::new();
        for (i, j, r) in fit.resistors {
            assert!(r >= MIN);
            let k = mapping.len();
            assert!(mapping.insert(j, k).is_none());
            reduced.push((mapping[&i], k, r));
        }
        for weights in &fit.weights {
            assert!(
                weights
                    .iter()
                    .all(|&(i, w)| mapping.contains_key(&i) && w > 0.)
            );
            assert!((weights.iter().map(|p| p.1).sum::<f64>() - 1.).abs() < 1e-12);
        }
        // Independently solve the emitted cards. Both driving-point
        // impedances and the cross term must agree with the original.
        let small = Factor::new(mapping.len(), &reduced).unwrap();
        let full = Factor::new(nodes.len(), &edges).unwrap();
        for g in &groups {
            let mut weights = BTreeMap::new();
            for &(i, w) in g {
                *weights.entry(mapping[&taps[&i]]).or_default() += w;
            }
            assert!(weights.len() >= 4);
            let v = small.solve(&weights.into_iter().collect()).unwrap();
            let u = full.solve(g).unwrap();
            let mut w = vec![0.; nodes.len()];
            for (&i, j) in &taps {
                w[i] = v[mapping[j]];
            }
            for group in &groups {
                assert!((average(group, &w) - average(group, &u)).abs() < 1e-10);
            }
        }
    }

    #[test]
    fn taper_a_body_beyond_the_mean_at_an_existing_tap() {
        // Four equal channel loads give voltages 1, 2, 3 and 4.
        // The body joins at the third tap. Its two clusters have a
        // valid first segment but the next would be below one milliohm.
        let mut edges = vec![(0, 1, 1.), (1, 2, 4. / 3.), (2, 3, 2.), (3, 4, 4.)];
        for i in 5..=12 {
            edges.push((3, i, if i <= 8 { 1. } else { 1. + 1. / 512. }));
        }
        let groups: [Group; 2] = [
            (1..=4).map(|i| (i, 1)).collect(),
            (5..=12).map(|i| (i, 1)).collect(),
        ];
        let names: Vec<_> = (0..13).map(|i| format!("k{i}")).collect();
        let nodes: Vec<_> = names.iter().map(String::as_str).collect();
        let geometry = (1..=4).map(|i| (nodes[i], vec![i as f64])).collect();
        let response = Response::new(&nodes, &edges, &groups, &geometry).unwrap();
        assert!(response.shared > response.channel_r);
        assert_eq!(response.shared, response.channel[3]);
        assert_eq!(bands(&groups[1], &response.body, MAX_TAPS).len(), 2);
        let reduced = fit(&nodes, &edges, &groups, &geometry, true).unwrap();
        // One body tap, eight body contacts and no extra junction.
        assert_eq!(reduced.resistors.len(), 5);
        let &(i, j, r) = reduced.resistors.last().unwrap();
        assert_eq!((i, j), (3, 5));
        assert!((r - (1. + 1. / 1024.) / 8.).abs() < 1e-12);
        assert!(
            reduced
                .terminals
                .iter()
                .all(|&(i, j)| if i < 5 { i == j } else { j == 5 })
        );
    }
}
