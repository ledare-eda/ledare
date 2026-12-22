// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Move small loads through short paths. The original logic experiment
//! requires complementary devices and keeps channel terminals fixed.
//! The aggressive experiment also tries local movement of channels
//! on a general circuit. Both keep every root and placed pin.

use std::collections::{BTreeMap, BTreeSet};

use circuit_rust_proto::ledare::{Polarity, port};

use super::{
    Cards, Element, Plan, Preserve, Source, device, emit::Rewrite, fit::Fit, module, solve::Mesh,
};

// Proxy load in fF times resistance in ohms gives femtoseconds.
const LAG: f64 = 175.;
const MOVE: f64 = 1.;
// Separate budgets for moving terminal loads and for the final
// consolidation of coupling capacitors, both in femtoseconds.
const QUICK_LAG: f64 = 1000.;
const QUICK_MOVE: f64 = 10.;
const CHANNEL_OHMS: f64 = 50.;
const DEGREE: usize = 4;
const MIN: f64 = magic_netlist::LEAST_OHMS;

#[derive(Clone, Copy, Default)]
struct Load {
    fixed: bool,
    mass: f64,
    depth: f64,
}

type Index<'a> = BTreeMap<&'a str, usize>;
type Rows = Vec<BTreeMap<usize, f64>>;

// This is deliberately a small family. Decline mixed device types, ambiguous
// or multiple power domains, non-rail bodies, analog intents and gates with
// only one polarity of receiver. Require known dimensions on every finger.
fn complementary(source: &Source) -> Option<()> {
    let sch = source.schematic;
    let top = sch.modules.iter().find(|m| m.name == sch.top)?;
    for m in &sch.modules {
        if !matches!(&m.body, Some(module::Body::Netlist(b)) if b.intents.is_empty())
            || m.ports
                .iter()
                .any(|p| p.role.to_i32() == port::Role::BIAS as i32)
        {
            return None;
        }
    }
    let rail = |role: port::Role| {
        let mut matches = top.ports.iter().filter(|p| p.role.to_i32() == role as i32);
        let name = matches.next()?.name.as_str();
        matches.next().is_none().then_some(name)
    };
    let vdd = rail(port::Role::SUPPLY)?;
    let vss = rail(port::Role::GROUND)?;
    let devices = net_names::schematic_devices_with_paths(sch).ok()?;
    let mut gates = BTreeMap::new();

    for dev in &devices {
        let Some(device::Kind::Mosfet(f)) = &dev.message.kind else {
            return None;
        };
        let nets = &dev.device.nets;
        let [_, gate, _, bulk] = nets.as_slice() else {
            return None;
        };
        let pol = f.polarity.to_i32();
        let body = if pol == Polarity::NMOS as i32 {
            vss
        } else if pol == Polarity::PMOS as i32 {
            vdd
        } else {
            return None;
        };
        if bulk != body {
            return None;
        }
        if gate != vdd && gate != vss {
            *gates.entry(gate).or_insert(0) |= pol;
        }
    }
    if gates.is_empty()
        || gates
            .values()
            .any(|&v| v != (Polarity::NMOS as i32 | Polarity::PMOS as i32))
    {
        return None;
    }
    Some(())
}

fn loads(source: &Source, plan: &Plan, ix: &Index, fast: bool) -> Option<Vec<Load>> {
    let sch = source.schematic;
    let devices = net_names::schematic_devices_with_paths(sch).ok()?;
    let mut dims = BTreeMap::new();
    for dev in &devices {
        let Some(device::Kind::Mosfet(f)) = &dev.message.kind else {
            continue;
        };
        if f.finger_width_nm <= 0 || f.length_nm <= 0 || f.fingers <= 0 || f.multiplier <= 0 {
            return None;
        }
        let w = f.finger_width_nm as f64 * 1e-3;
        let l = f.length_nm as f64 * 1e-3;
        let count = i64::from(f.fingers) * i64::from(f.multiplier);
        if dims.insert(&dev.path, (w, l, count)).is_some() {
            return None;
        }
    }
    let mut load = vec![Load::default(); ix.len()];
    let mut terms = vec![Vec::<f64>::new(); ix.len()];
    for &wire in plan.nets.keys() {
        load[ix[wire]].fixed = true;
    }
    for pin in plan.observed {
        load[ix[pin.as_str()]].fixed = true;
    }
    for card in &plan.cards.cards {
        match card.element.as_ref()? {
            Element::Device(d) => {
                let Some((w, l, count)) = source
                    .fingers
                    .get(&card.name)
                    .and_then(|owner| dims.get_mut(owner))
                else {
                    if !fast {
                        return None;
                    }
                    // Fix dummy devices and other device types. A missing
                    // schematic finger fails the count check below.
                    for node in &d.nets {
                        load[ix[node.as_str()]].fixed = true;
                    }
                    continue;
                };
                *count -= 1;
                let (w, l) = (*w, *l);
                let [a, g, b, body] = d.nets.as_slice() else {
                    return None;
                };
                for end in [a, b] {
                    let i = ix[end.as_str()];
                    if fast {
                        // This part of the fF budget also limits the sum
                        // of R times downstream W/L along a channel path.
                        terms[i].push(w * 2. + w / l * QUICK_LAG / CHANNEL_OHMS);
                    } else {
                        load[i].fixed = true;
                    }
                }
                // Scale by geometry, not estimated bias point. Neither
                // is a bound on the nonlinear terminal charge.
                terms[ix[g.as_str()]].push(w * l * 10.);
                terms[ix[body.as_str()]].push(w * 2.);
            }
            Element::Capacitor(c) if c.nets[0] != c.nets[1] => {
                let value = circuit_cards::number(&c.value, 0).ok()? * 1e15;
                for n in &c.nets {
                    terms[ix[n.as_str()]].push(value);
                }
            }
            _ => {}
        }
    }
    if dims.values().any(|&(_, _, count)| count != 0) {
        return None;
    }
    for (q, mut parts) in load.iter_mut().zip(terms) {
        parts.sort_unstable_by(f64::total_cmp);
        q.mass = parts.into_iter().sum();
        if !q.mass.is_finite() {
            return None;
        }
    }
    Some(load)
}

// A load moves once per edge up its tree. Each edge carries the total
// downstream proxy load. The largest sum of R times that load on any
// path to its representative cannot exceed the lag budget. Only original edges
// witness a move. Eliminating a pivot can add edges for the DC solve.
// Prefer low degree, then small lag, and break ties by electrical rank.
// Unresolved ties are allowed only for leaves sharing a fixed root.
// Their independent decisions cannot change another leaf’s eligibility.
type Choice = (usize, u64, usize, usize);
struct Forest {
    lag: f64,
    load: Vec<Load>,
    original: Rows,
    mesh: Mesh,
}

impl Forest {
    // A fill edge is exact at DC but cannot carry a second load in
    // the path bound. Use an edge of the original network throughout.
    fn choice(&self, i: usize) -> Option<Choice> {
        let q = &self.load[i];
        let d = self.mesh.rows[i].len();
        if q.fixed || !(1..=DEGREE).contains(&d) {
            return None;
        }
        self.original[i]
            .iter()
            .filter_map(|(&j, &g)| {
                if self.mesh.rows[j].is_empty() {
                    return None;
                }
                let step = q.depth + q.mass / g;
                // Delays are nonnegative, so bits have numerical order.
                (step <= self.lag).then_some((
                    step.to_bits(),
                    !self.load[j].fixed,
                    std::cmp::Reverse(g.to_bits()),
                    j,
                ))
            })
            .min()
            .map(|(step, _, _, j)| (d, step, i, j))
    }
    // Refuse a pivot if replacing its incident edges by the clique
    // of its neighbours adds resistors or creates a very small one.
    fn valid(&self, node: usize, r: f64) -> bool {
        let adjacent = &self.mesh.rows[node];
        let mut added = 0;
        for (&a, &g) in adjacent {
            for (&b, &h) in adjacent.range(..a) {
                let before = self.mesh.rows[a].get(&b).copied().unwrap_or_default();
                if before == 0. {
                    added += 1;
                }
                let updated = before + g * (h * r);
                if !updated.is_finite() || updated.recip() < MIN {
                    return false;
                }
            }
        }
        added <= adjacent.len()
    }
    fn solve(&mut self) -> Option<Vec<usize>> {
        let n = self.load.len();
        let mut todo: BTreeSet<_> = (0..n).filter_map(|i| self.choice(i)).collect();
        let mut moves = Vec::new();
        while let Some(step @ (_, lag, i, j)) = todo.pop_first() {
            if self.choice(i) != Some(step) {
                continue;
            }
            let r = self.mesh.resistance(i)?;
            if !self.valid(i, r) {
                continue;
            }
            let star = self.mesh.eliminate(i, r)?;
            moves.push((i, j));
            self.load[j].mass += self.load[i].mass;
            self.load[j].depth = self.load[j].depth.max(f64::from_bits(lag));
            for (h, _) in star.shares {
                if let Some(candidate) = self.choice(h) {
                    todo.insert(candidate);
                }
            }
        }
        let mut rep: Vec<_> = (0..n).collect();
        for (i, j) in moves.into_iter().rev() {
            rep[i] = rep[j];
        }
        Some(rep)
    }
}

// Combine capacitors only between the same two wires. Each end can move
// at most one resistor to an existing larger coupling. For a move using
// one or two edges, charge C times the sum of their resistances to each.
// Cauchy-Schwarz then bounds the sum of C times the squared change of
// the capacitor voltage by the movement limit times total resistive dissipation.
type Key = (usize, usize);
fn edge(i: usize, j: usize) -> Key {
    (i.min(j), i.max(j))
}

fn nearby(i: usize, g: &Rows) -> impl Iterator<Item = (usize, f64)> + '_ {
    std::iter::once((i, 0.)).chain(g[i].iter().map(|(&j, &y)| (j, y.recip())))
}

fn pack<'a>(
    limit: f64,
    names: &[&'a str],
    ix: &Index,
    wires: &[usize],
    g: &Rows,
    skipped: &BTreeSet<usize>,
    terms: &mut BTreeMap<(&'a str, &'a str), Vec<f64>>,
) {
    let mut groups = BTreeMap::<Key, Vec<(f64, usize, usize)>>::new();
    for ((a, b), mut parts) in std::mem::take(terms) {
        parts.sort_unstable_by(f64::total_cmp);
        let (mut i, mut j) = (ix[a], ix[b]);
        if wires[i] > wires[j] {
            std::mem::swap(&mut i, &mut j);
        }
        groups
            .entry((wires[i], wires[j]))
            .or_default()
            .push((parts.into_iter().sum(), i, j));
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by_key(|(k, parts)| (std::cmp::Reverse(parts.len()), *k));
    let mut used = BTreeMap::<Key, f64>::new();
    for ((left, right), mut items) in groups {
        items.sort_unstable_by(|(x, a, b), (y, c, d)| y.total_cmp(x).then((a, b).cmp(&(c, d))));
        let mut keep = BTreeSet::<Key>::new();
        for (c, i, j) in items {
            let mut best = None;
            if left != right
                && !skipped.contains(&left)
                && !skipped.contains(&right)
                && (g[i].len() + 1).saturating_mul(g[j].len() + 1) <= 256
            {
                // Search only the one-hop product neighbourhood. Leave
                // the coupling intact when the hubs make this expensive.
                for (u, r) in nearby(i, g) {
                    for (v, s) in nearby(j, g) {
                        if !keep.contains(&(u, v)) {
                            continue;
                        }
                        let w = (r + s) * c * 1e15;
                        if [edge(i, u), edge(j, v)]
                            .into_iter()
                            .any(|e| used.get(&e).copied().unwrap_or_default() + w > limit)
                        {
                            continue;
                        }
                        let trial = ((r + s).to_bits(), u, v);
                        if best.is_none_or(|x| trial < x) {
                            best = Some(trial);
                        }
                    }
                }
            }
            let (a, b) = if let Some((dist, u, v)) = best {
                let w = f64::from_bits(dist) * c * 1e15;
                for (p, q) in [(i, u), (j, v)] {
                    if p != q {
                        *used.entry(edge(p, q)).or_default() += w;
                    }
                }
                edge(u, v)
            } else {
                keep.insert((i, j));
                edge(i, j)
            };
            terms.entry((names[a], names[b])).or_default().push(c);
        }
    }
}

pub(super) fn trial(source: &Source, plan: &Plan) -> Option<Cards> {
    complementary(source)?;
    simplify(source, plan, false, Preserve::Taps)
}

pub(super) fn quick(source: &Source, plan: &Plan, preserve: Preserve) -> Option<Cards> {
    simplify(source, plan, true, preserve)
}

fn simplify(source: &Source, plan: &Plan, fast: bool, preserve: Preserve) -> Option<Cards> {
    let names: Vec<_> = plan
        .order
        .wires
        .iter()
        .flat_map(|&root| plan.nets[root].iter().copied())
        .collect();
    let ix: Index = names.iter().enumerate().map(|(i, &s)| (s, i)).collect();
    let mut load = loads(source, plan, &ix, fast)?;
    let (lag, limit) = if fast {
        (QUICK_LAG, QUICK_MOVE)
    } else {
        (LAG, MOVE)
    };
    if fast {
        for (root, nodes) in &plan.nets {
            if plan.protected.contains(*root) {
                for n in nodes {
                    load[ix[n]].fixed = true;
                }
            }
        }
    }
    let n = load.len();
    let mut wires = vec![0; n];
    let mut held = BTreeSet::new();
    for (&root, nodes) in &plan.nets {
        if (plan.order.families.contains_key(root)
            && !nodes[1..]
                .iter()
                .all(|n| plan.graph[n].iter().all(|e| e.0 == root)))
            || (fast && plan.sources.contains(root))
            || (preserve == Preserve::Wires
                && nodes.iter().all(|&name| plan.observed.contains(name)))
        {
            for n in nodes {
                load[ix[n]].fixed = true;
            }
            held.extend(nodes.iter().copied());
        }
        for &name in nodes {
            wires[ix[name]] = ix[root];
        }
    }
    let mut edges = Vec::new();
    for (&s, links) in &plan.graph {
        for &(t, r) in links {
            if ix[s] < ix[t] {
                edges.push((ix[s], ix[t], r));
            }
        }
    }
    edges.sort_unstable_by(|(i, j, x), (u, v, y)| (i, j).cmp(&(u, v)).then(x.total_cmp(y)));
    let mesh = Mesh::new(n, &edges, |_| false);
    let mut forest = Forest {
        lag,
        load,
        original: mesh.rows.clone(),
        mesh,
    };
    let targets = forest.solve()?;
    let moved: Vec<_> = targets
        .iter()
        .copied()
        .enumerate()
        .filter(|(i, j)| i != j)
        .collect();
    if moved.is_empty() || (!fast && (moved.len() < 100 || 5 * moved.len() < n)) {
        return None;
    }
    let mut resistors = Vec::new();
    for (i, row) in forest.mesh.rows.iter_mut().enumerate() {
        // Also disallow a second move of the held end during packing.
        if held.contains(names[i]) {
            row.clear();
            continue;
        }
        for (&j, &g) in row.range(..i) {
            let r = g.recip();
            if !r.is_finite() || r < MIN {
                return None;
            }
            resistors.push((j, i, r));
        }
    }
    let mut rewrite = Rewrite::default();
    rewrite.insert(
        &names,
        Fit {
            terminals: moved,
            resistors,
            weights: targets.into_iter().map(|i| vec![(i, 1.)]).collect(),
        },
    );
    rewrite.retain_wires(&held);
    rewrite.reconcile(plan);
    let cards = rewrite
        .finish_with(plan.cards, |terms| {
            let skipped = plan
                .order
                .families
                .keys()
                .chain(&plan.order.between)
                .map(|s| ix[*s])
                .collect();
            pack(
                limit,
                &names,
                &ix,
                &wires,
                &forest.mesh.rows,
                &skipped,
                terms,
            )
        })
        .ok()?;
    plan.keeps_nodes(&cards).then_some(cards)
}

#[cfg(test)]
mod tests {
    use super::super::solve::Resistor;
    use super::*;

    fn forest(mass: &[f64], fixed: &[usize], edges: &[Resistor]) -> Forest {
        let mesh = Mesh::new(mass.len(), edges, |_| false);
        let load = mass
            .iter()
            .enumerate()
            .map(|(i, &mass)| Load {
                mass,
                fixed: fixed.contains(&i),
                depth: 0.,
            })
            .collect();
        Forest {
            lag: LAG,
            load,
            original: mesh.rows.clone(),
            mesh,
        }
    }

    #[test]
    fn charge_the_whole_subtree_and_the_longest_path() {
        // The small limbs contribute 10 and 25 fs. A 20 ohm trunk
        // carrying the 7.5 fF of both limbs and the junction adds
        // 150 fs. Including either limb alone would admit 21 ohms.
        for r in [20., 21.] {
            let mut f = forest(
                &[0., 4., 1., 2.5],
                &[0],
                &[(0, 1, r), (1, 2, 10.), (1, 3, 10.)],
            );
            if r == 20. {
                assert_eq!(f.solve().unwrap(), [0, 0, 0, 0]);
                assert_eq!(f.load[0].mass, 7.5);
                assert_eq!(f.load[0].depth, LAG);
            } else {
                assert_eq!(f.solve().unwrap(), [0, 1, 1, 1]);
                assert_eq!(f.load[1].mass, 7.5);
                assert_eq!(f.load[1].depth, 25.);
            }
        }
    }

    #[test]
    fn leave_fill_edges_out_of_the_movement_forest() {
        // The only original neighbour of 2 goes away. The DC
        // connection to 0 remains, but cannot justify a move.
        let mut f = forest(
            &[0., 1., 1., 0.],
            &[0, 3],
            &[(0, 1, 1.), (1, 2, 2.), (2, 3, 300.)],
        );
        assert_eq!(f.solve().unwrap(), [0, 0, 2, 3]);
        assert!((f.mesh.rows[0][&2].recip() - 3.).abs() < 1e-12);
        assert!(f.mesh.rows[1].is_empty());
        assert_eq!(f.mesh.rows[2][&3].recip(), 300.);
        // Eliminating a 4-star would add two net edges. An existing
        // low resistance in parallel with a new one could fall below
        // the simulator floor. Keep the centre in either case.
        let mut star = forest(
            &[0.; 5],
            &[1, 2, 3, 4],
            &[(0, 1, 2.), (0, 2, 3.), (0, 3, 4.), (0, 4, 5.)],
        );
        assert_eq!(star.solve().unwrap(), [0, 1, 2, 3, 4]);
        let mut mesh = forest(&[0.; 3], &[1, 2], &[(0, 1, 1.), (0, 2, 1.), (1, 2, MIN)]);
        assert_eq!(mesh.solve().unwrap(), [0, 1, 2]);
    }

    #[test]
    fn charge_a_two_sided_move_to_each_edge_across_wire_pairs() {
        let names = ["a", "b", "c", "d", "e", "f", "g"];
        let ix = names.iter().enumerate().map(|(i, &s)| (s, i)).collect();
        let mesh = Mesh::new(7, &[(0, 1, 4.), (2, 3, 2.), (4, 5, 1.)], |_| false);
        let mut caps = BTreeMap::from([
            (("a", "c"), vec![2e-15]),
            (("b", "d"), vec![0.125e-15]),
            (("a", "e"), vec![3e-15]),
            (("b", "e"), vec![0.1e-15]),
            (("c", "g"), vec![4e-15]),
            (("d", "g"), vec![0.15e-15]),
            (("a", "b"), vec![0.2e-15]),
        ]);
        pack(
            MOVE,
            &names,
            &ix,
            &[0, 0, 2, 2, 4, 4, 6],
            &mesh.rows,
            &BTreeSet::new(),
            &mut caps,
        );
        // Taking 0.75 fs on both a-b and c-d leaves too little
        // for either of the subsequent 0.4 and 0.3 fs moves.
        assert_eq!(caps[&("a", "c")], [2e-15, 0.125e-15]);
        assert_eq!(caps.len(), 6);
        for pair in [("b", "e"), ("d", "g"), ("a", "b")] {
            assert!(caps.contains_key(&pair));
        }
    }
}
