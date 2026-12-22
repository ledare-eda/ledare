// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A smaller, more approximate model for design exploration.

use super::{
    BTreeMap, BTreeSet, Cards, Element, Plan, Source,
    emit::Rewrite,
    fit::Fit,
    solve::{Factor, Group, Resistor},
};
mod positive;

const MAX_NODES: usize = 3000;
const MAX_GROUPS: usize = 160;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Electrode<'a> {
    Body(&'a str),
    Channel(&'a str),
    Gate(&'a str),
    Fixed(&'a str),
}

type Ends<'a> = BTreeMap<&'a str, Vec<Electrode<'a>>>;

// Contacts shared by several devices are their own group. All physical
// contacts on a node move together. Keep the owner of a body
// contact even when many devices share one supply wire. Give an
// unidentified terminal its own tap.
fn ends<'a>(s: &'a Source, plan: &Plan<'a>) -> Ends<'a> {
    let mut ends = Ends::new();
    for c in &plan.cards.cards {
        let Some(Element::Device(device)) = &c.element else {
            continue;
        };
        let owner = s.fingers.get(&c.name).map(String::as_str);
        for (i, node) in device.nets.iter().enumerate() {
            let group = ends.entry(node).or_default();
            group.push(match (owner, i) {
                (Some(name), 3) => Electrode::Body(name),
                (Some(name), 1) => Electrode::Gate(name),
                (Some(name), _) => Electrode::Channel(name),
                _ => Electrode::Fixed(node),
            });
        }
    }
    for v in ends.values_mut() {
        v.sort_unstable();
    }
    ends
}

fn column(g: &Group, x: &[f64]) -> f64 {
    g.iter().map(|&(i, w)| x[i] * w as f64).sum::<f64>()
        / g.iter().map(|&(_, w)| w).sum::<usize>() as f64
}

fn divide(group: &Group, x: &[f64], count: usize) -> Vec<Group> {
    let hi = group.iter().map(|&(j, _)| x[j]).fold(0., f64::max);
    let lo = group.iter().map(|&(j, _)| x[j]).fold(hi, f64::min);
    if count < 2 || hi - lo <= 1e-10 * hi {
        return vec![group.clone()];
    }
    let mut bins = vec![vec![]; count];
    for &(i, w) in group {
        let j = (((x[i] - lo) * count as f64 / (hi - lo)) as usize).min(count - 1);
        bins[j].push((i, w));
    }
    bins.retain(|v| !v.is_empty());
    bins
}

fn trial(
    nodes: &[&str],
    edges: &[Resistor],
    ends: &Ends,
    observed: &BTreeSet<String>,
) -> Option<Fit> {
    let n = nodes.len();
    if !(3..=MAX_NODES).contains(&n) {
        return None;
    }
    let mut by = BTreeMap::<Vec<Electrode>, Group>::new();
    for (i, &node) in nodes.iter().enumerate().skip(1) {
        let sig = if observed.contains(node) {
            &[Electrode::Fixed(node)][..]
        } else if let Some(sig) = ends.get(node) {
            sig
        } else {
            continue;
        };
        if sig.is_empty() {
            continue;
        }
        // A body tied directly to a signal follows that contact. On
        // a node with just one electrode, use its multiplicity only
        // as a weight. Preserve the whole list for shared contacts.
        let omit: Vec<_> = sig
            .iter()
            .filter(|x| !matches!(x, Electrode::Body(_)))
            .copied()
            .collect();
        let sig = if !omit.is_empty() { &omit[..] } else { sig };
        let key = if sig.first() == sig.last() {
            &sig[..1]
        } else {
            sig
        };
        by.entry(key.to_vec()).or_default().push((i, sig.len()));
        if by.len() > MAX_GROUPS {
            return None;
        }
    }
    if by.is_empty() || by.len() + 1 >= n {
        return None;
    }
    let factor = Factor::new(n, edges)?;
    let solve = |groups: &[Group]| {
        groups
            .iter()
            .map(|g| factor.solve(g))
            .collect::<Option<Vec<_>>>()
    };
    let mut all: Vec<_> = by.into_iter().collect();
    all.sort_unstable_by_key(|(_, g)| g[0].0);
    let (keys, mut groups): (Vec<_>, Vec<_>) = all.into_iter().unzip();
    // A unit injection weighted by the number of contacts at each node
    // gives the voltage along the wire. Split widely separated drops on
    // the same electrode, then re-solve one column per retained group.
    let mut drops = solve(&groups)?;
    {
        let mut more = vec![];
        for ((key, g), u) in keys.iter().zip(&groups).zip(&drops) {
            let count = match key.as_slice() {
                [Electrode::Body(_)] => 4,
                [Electrode::Channel(_)] if g.len() > 8 => 3,
                _ => 1,
            };
            more.extend(divide(g, u, count.min(g.len() / 3)));
        }
        if more.len() > groups.len() && more.len() <= MAX_GROUPS && more.len() + 1 < n {
            groups = more;
            drops = solve(&groups)?;
        }
    }
    // The (i,j) entry is the weighted mean in group i under drive j.
    let z: Vec<Vec<_>> = groups
        .iter()
        .map(|g| drops.iter().map(|u| column(g, u)).collect())
        .collect();

    let (network, y) = positive::fit(&z, edges.len())?;
    let taps: Vec<_> = std::iter::once(0)
        .chain(groups.iter().map(|g| g[0].0))
        .collect();
    let resistors = network
        .into_iter()
        .map(|(i, j, r)| (taps[i], taps[j], r))
        .collect();

    // U maps injection currents to all original voltages. U Y estimates
    // interpolation from tap voltages. Pick one endpoint per load, including
    // body contacts. Include the reference and prefer it on an exact tie.
    let mut weights = Vec::with_capacity(n);
    let mut to = Vec::with_capacity(n);
    for i in 0..n {
        let mut root = 1.;
        let mut best = (0., 0);
        for (row, &tap) in y.iter().zip(&taps[1..]) {
            let w = row
                .iter()
                .zip(&drops)
                .map(|(g, col)| g * col[i])
                .sum::<f64>();
            if !w.is_finite() {
                return None;
            }
            root -= w;
            if w > best.0 {
                best = (w, tap);
            }
        }
        if !root.is_finite() {
            return None;
        }
        let tap = if root >= best.0 { 0 } else { best.1 };
        to.push(tap);
        weights.push(vec![(tap, 1.)]);
    }
    // The weight above locates the wire capacitance, which can move
    // independently. Each device terminal uses its own group contact.
    for (g, &tap) in groups.iter().zip(&taps[1..]) {
        for &(i, _) in g {
            to[i] = tap;
        }
    }
    let terminals = to
        .into_iter()
        .enumerate()
        .filter(|(i, t)| i != t && ends.contains_key(nodes[*i]))
        .collect();
    Some(Fit {
        terminals,
        resistors,
        weights,
    })
}

// Use the original contacts and resistors only on wires left intact
// by the distributed fit. Transport all couplings from that fit.
pub(super) fn extend(source: &Source, plan: &Plan, input: &Cards) -> Result<Cards, String> {
    let pins = ends(source, plan);
    let mut writer = Rewrite::default();
    let present = circuit_cards::nodes(plan.module, input);
    for (&root, nodes) in &plan.nets {
        if plan.sources.contains(root)
            || !(3..=MAX_NODES).contains(&nodes.len())
            || !nodes.iter().all(|&n| present.contains(n))
        {
            continue;
        }
        if let Some(family) = plan.order.families.get(root) {
            family.project(plan, nodes, &mut writer, true);
            continue;
        }
        if let Some(fit) = trial(nodes, &plan.edges(nodes), &pins, source.observed) {
            writer.insert(nodes, fit);
        }
    }
    writer.reconcile(plan);
    plan.finish(writer, input)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn average_contacts_and_keep_unclassified_and_observed_nodes() {
        // Distinct wires would not share a capacitance projection. Use
        // independent arms of one star rooted at the schematic name.
        let nodes = ["n", "a", "b", "c", "d", "e", "f", "g", "x", "y"];
        let mut edges = (1..=7).map(|i| (0, i, 9.)).collect::<Vec<_>>();
        edges.extend([(0, 8, 1.), (8, 9, 8.)]);
        let b1 = Electrode::Body("M1");
        let b2 = Electrode::Body("M2");
        let ends = BTreeMap::from([
            ("a", vec![b1]),
            ("b", vec![b1, b1]),
            ("c", vec![b1]),
            ("d", vec![b2]),
            ("e", vec![b2]),
            ("f", vec![Electrode::Fixed("f")]),
            ("g", vec![Electrode::Fixed("g")]),
            ("y", vec![Electrode::Gate("M1")]),
        ]);
        let protected = BTreeSet::from(["c".into()]);
        let fit = trial(&nodes, &edges, &ends, &protected).unwrap();
        assert_eq!(fit.terminals, [(2, 1), (5, 4)]);
        assert_eq!(fit.resistors.len(), 6);
        for (i, j, r) in fit.resistors {
            assert_eq!(i, 0);
            let want = match j {
                // Both contacts of b go to the tap with a. The mean
                // drop is (1/3)^2 * 9 + (2/3)^2 * 9 ohms.
                1 => 5.,
                4 => 4.5,
                3 | 6 | 7 | 9 => 9.,
                _ => panic!(),
            };
            assert!((r - want).abs() < 1e-8);
        }
        assert_eq!(fit.weights.len(), nodes.len());
        // Wire x is 1/9 of the way from root to the gate.
        assert_eq!(fit.weights[8], [(0, 1.)]);
        assert_eq!(fit.weights[9], [(9, 1.)]);
        edges.reverse();
        assert_eq!(
            trial(&nodes, &edges, &ends, &protected).unwrap().weights,
            fit.weights
        );
    }

    #[test]
    fn preserve_body_and_channel_voltage_bands() {
        let n = 12;
        let s: Vec<_> = (0..=n).map(|i| format!("n{i}")).collect();
        let nodes = s.iter().map(String::as_str).collect::<Vec<_>>();
        let mut edges = (1..=n).map(|i| (0, i, i as f64)).collect::<Vec<_>>();
        for (e, k) in [
            (Electrode::Body("M"), 4),
            (Electrode::Channel("M"), 3),
            (Electrode::Gate("M"), 1),
        ] {
            let ends = nodes[1..].iter().map(|&name| (name, vec![e])).collect();
            let fit = trial(&nodes, &edges, &ends, &BTreeSet::new()).unwrap();
            assert_eq!(fit.resistors.len(), k);
            assert_eq!(fit.terminals.len(), n - k);
            for w in &fit.weights {
                assert_eq!(w.len(), 1);
                assert_eq!(w[0].1, 1.);
                assert!(w[0].0 == 0 || fit.resistors.iter().any(|r| r.1 == w[0].0));
            }
            edges.reverse();
            let reversed = trial(&nodes, &edges, &ends, &BTreeSet::new()).unwrap();
            assert_eq!(fit.resistors, reversed.resistors);
            assert_eq!(fit.terminals, reversed.terminals);
        }
    }
}
