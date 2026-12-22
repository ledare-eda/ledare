// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Order contacts and wires by electrical neighborhoods. No name or input
//! order enters a key. Equal keys can mean an actual circuit symmetry or
//! too little information within the search radius. Treat both alike.

use super::{BTreeMap, BTreeSet, Cards, Element, Pins};

const ROUNDS: usize = 12;

/// The root is always distinguished on its own wire. A wire with two
/// indistinguishable interiors may still use the grouped interior pass.
/// A pair of indistinguishable wires can use independent per-wire fits,
/// but must not compete for a shared capacitor movement budget.
#[derive(Default)]
pub(super) struct Order<'a> {
    pub families: BTreeMap<&'a str, super::cells::Cells>,
    pub between: BTreeSet<&'a str>,
    pub wires: Vec<&'a str>,
    pub peers: Vec<Peers<'a>>,
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Link {
    Ohms(u64),
    Farads(u64),
    Terminal,
}

// Color refinement only splits classes. Equal keys receive the same
// new color, regardless of how the unstable sort orders them. If two
// neighborhoods still look alike at the depth limit, retain that tie.
fn refine<N: Ord, D: Ord>(links: &[Vec<(Link, usize)>], labels: &[(N, D)]) -> Vec<usize> {
    let vertices = links.len();
    let mut order: Vec<_> = (0..vertices).collect();
    let mut color = vec![0; vertices];
    let mut classes = 0;
    for _ in 0..ROUNDS {
        let keys: Vec<_> = links
            .iter()
            .enumerate()
            .map(|(i, list)| {
                let mut neighborhood: Vec<_> =
                    list.iter().map(|&(edge, j)| (edge, color[j])).collect();
                neighborhood.sort_unstable();
                let (node, cell) = &labels[i];
                (color[i], node, neighborhood, cell)
            })
            .collect();
        order.sort_unstable_by(|&i, &j| keys[i].cmp(&keys[j]));
        let Some(&first) = order.first() else {
            break;
        };
        color[first] = 0;
        for pair in order.windows(2) {
            let (i, j) = (pair[0], pair[1]);
            color[j] = color[i] + usize::from(keys[i] != keys[j]);
        }
        let count = color[order[vertices - 1]] + 1;
        if count == vertices || count == classes {
            break;
        }
        classes = count;
    }
    color
}

type Color = (usize, usize);

/// Matching neighborhoods can be either distinct wires or two sets of
/// contacts from different devices on one wire. With an unresolved tie
/// we can't compare the proposed transformations node by node.
#[derive(Clone)]
pub(super) struct Peers<'a> {
    pub tied: bool,
    pub wires: Vec<Vec<&'a str>>,
}

// Run refinement again with nearby edge labels equated. There is no
// rounding grid. Use the transitive closure of adjacent gaps in sorted
// order so that two close values can't straddle a bin boundary. A dense
// run can join distant values. This only proposes comparisons, never
// changes a component value in the mesh.
fn coarsen(links: &mut [Vec<(Link, usize)>]) -> bool {
    fn close(a: Link, b: Link) -> bool {
        match (a, b) {
            (Link::Ohms(x), Link::Ohms(y)) | (Link::Farads(x), Link::Farads(y)) => {
                f64::from_bits(y) <= (1. + 1e-4) * f64::from_bits(x)
            }
            _ => false,
        }
    }
    let edges: BTreeSet<_> = links.iter().flatten().map(|p| p.0).collect();
    let mut lower = BTreeMap::new();
    let mut first = Link::Terminal;
    let mut previous = Link::Terminal;
    for edge in edges {
        if close(previous, edge) {
            lower.insert(edge, first);
        } else {
            first = edge;
        }
        previous = edge;
    }
    if lower.is_empty() {
        return false;
    }
    for (edge, _) in links.iter_mut().flatten() {
        if let Some(&reduced) = lower.get(edge) {
            *edge = reduced;
        }
    }
    true
}

// The caller sorts nodes after the root by coarse and then exact rank.
// Compare the whole multiset of ranks per owner within one coarse
// class. Two devices may have exactly the same spread among fingers.
// Separate contacts have no unambiguous owner in this mapping.
fn shared(
    nodes: &[&str],
    pins: &Pins,
    exact: &impl Fn(&str) -> Color,
    soft: &impl Fn(&str) -> Color,
) -> bool {
    nodes[1..].chunk_by(|a, b| soft(a) == soft(b)).any(|group| {
        if group.len() < 2 || exact(group[0]) == exact(group[group.len() - 1]) {
            return false;
        }
        let mut owners = BTreeMap::<_, Vec<_>>::new();
        for &node in group {
            if let Some((owner, role, _)) = pins.get(node)
                && *role != super::Role::Separate
            {
                owners.entry(owner).or_default().push(exact(node));
            }
        }
        let mut ranks = owners.values();
        ranks
            .next()
            .is_some_and(|first| ranks.any(|other| other != first))
    })
}

fn peers<'a>(
    nets: &BTreeMap<&'a str, Vec<&'a str>>,
    pins: &Pins,
    exact: impl Fn(&str) -> Color,
    soft: impl Fn(&str) -> Color,
) -> (Vec<Peers<'a>>, BTreeMap<&'a str, Color>) {
    let mut families = BTreeMap::<_, Vec<_>>::new();
    for nodes in nets.values() {
        if nodes.len() < 2 {
            continue;
        }
        let mut wire = nodes.clone();
        wire[1..].sort_unstable_by_key(|s| (soft(s), exact(s)));
        let colors: Vec<_> = wire.iter().map(|s| soft(s)).collect();
        families.entry(colors).or_default().push(wire);
    }
    let mut checks = Vec::new();
    let mut priority = BTreeMap::new();
    for (colors, wires) in families {
        let first = &wires[0];
        let tied = colors[1..].windows(2).any(|p| p[0] == p[1]);
        let equal = wires[1..]
            .iter()
            .all(|other| first.iter().zip(other).all(|(a, b)| exact(a) == exact(b)));
        if equal && !(tied && wires.iter().any(|a| shared(a, pins, &exact, &soft))) {
            continue;
        }
        for wire in &wires {
            priority.extend(wire.iter().copied().zip(colors.iter().copied()));
        }
        checks.push(Peers { tied, wires });
    }
    (checks, priority)
}

pub(super) fn sort<'a>(
    nets: &mut BTreeMap<&'a str, Vec<&'a str>>,
    pins: &Pins,
    observed: &BTreeSet<String>,
    cards: &Cards,
    anchors: &std::collections::HashSet<String>,
) -> Order<'a> {
    let names: Vec<_> = nets.values().flatten().copied().collect();
    let ids: BTreeMap<_, _> = names
        .iter()
        .copied()
        .enumerate()
        .map(|(i, name)| (name, i))
        .collect();
    let mut links = vec![Vec::new(); names.len()];
    let mut cell = vec![None; names.len()];
    for c in &cards.cards {
        match c.element.as_ref().expect("checked element") {
            Element::Resistor(rc) | Element::Capacitor(rc) => {
                let (i, j) = (ids[rc.nets[0].as_str()], ids[rc.nets[1].as_str()]);
                let bits = circuit_cards::number(&rc.value, 0)
                    .expect("checked number")
                    .to_bits();
                let edge = if matches!(c.element, Some(Element::Resistor(_))) {
                    Link::Ohms(bits)
                } else {
                    Link::Farads(bits)
                };
                links[i].push((edge, j));
                links[j].push((edge, i));
            }
            Element::Device(d) => {
                // Add one vertex per extracted device. The node color
                // already carries its contact role and multiplicity.
                let i = links.len();
                links.push(Vec::new());
                // Exchanging source and drain also exchanges parameters
                // such as ad/as. Ignoring names can introduce extra ties
                // but won't choose a side by the terminal orientation.
                let mut labels: Vec<_> = d.parameters.iter().map(|p| p.value.as_str()).collect();
                labels.sort_unstable();
                cell.push(Some((d.cell.as_str(), labels)));
                for name in &d.nets {
                    let j = ids[name.as_str()];
                    links[i].push((Link::Terminal, j));
                    links[j].push((Link::Terminal, i));
                }
            }
        }
    }
    let labels: Vec<_> = cell
        .into_iter()
        .enumerate()
        .map(|(i, device)| {
            let node = names.get(i).map(|&name| {
                (
                    nets.contains_key(name),
                    observed.contains(name),
                    pins.get(name).map(|p| (p.1, p.2)),
                )
            });
            (node, device)
        })
        .collect();
    let color = refine(&links, &labels);
    // Length along a long uniform line can be the only remaining
    // distinction. A linear pass suffices even for very long ladders.
    let mut distance = vec![usize::MAX; names.len()];
    let mut todo = Vec::new();
    for &root in nets.keys() {
        let i = ids[root];
        distance[i] = 0;
        todo.push(i);
    }
    for k in 0..names.len() {
        let i = todo[k];
        for &(edge, j) in &links[i] {
            if matches!(edge, Link::Ohms(_)) && distance[j] == usize::MAX {
                distance[j] = distance[i] + 1;
                todo.push(j);
            }
        }
    }
    let rank = |name: &str| {
        let n = ids[name];
        (color[n], distance[n])
    };
    let (peers, priority) = if coarsen(&mut links) {
        let classes = refine(&links, &labels);
        peers(nets, pins, rank, |s| {
            let i = ids[s];
            (classes[i], distance[i])
        })
    } else {
        (Vec::new(), BTreeMap::new())
    };
    // Within a candidate family prefer the common ordering. The original
    // order still breaks ties. Never pack capacitors on these wires.
    let rank = |s: &str| (priority.get(s).copied(), rank(s));
    let mut between: BTreeSet<_> = peers
        .iter()
        .flat_map(|group| group.wires.iter().map(|nodes| nodes[0]))
        .collect();
    let mut keys = Vec::new();
    let mut families = BTreeMap::new();
    let taken = std::cell::OnceCell::new();
    for (&root, nodes) in nets {
        nodes[1..].sort_unstable_by_key(|s| rank(s));
        let key: Vec<_> = nodes.iter().map(|s| rank(s)).collect();
        if key[1..].windows(2).any(|p| p[0] == p[1]) {
            let mut labels = vec![0usize; key.len()];
            for i in 1..key.len() {
                labels[i] = labels[i - 1] + usize::from(i == 1 || key[i] != key[i - 1]);
            }
            let taken = taken.get_or_init(|| {
                names
                    .iter()
                    .copied()
                    .chain(anchors.iter().map(String::as_str))
                    .map(str::to_ascii_lowercase)
                    .collect()
            });
            families.insert(
                root,
                super::cells::Cells::group(nodes, &labels, pins, taken),
            );
        }
        keys.push((key, root));
    }
    keys.sort_unstable_by(|a, b| a.0.cmp(&b.0));
    for pair in keys.windows(2) {
        if pair[0].0 == pair[1].0 {
            between.extend([pair[0].1, pair[1].1]);
        }
    }
    Order {
        peers,
        families,
        between,
        wires: keys.into_iter().map(|(_, root)| root).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wiring::Role;

    #[test]
    fn require_spread_and_distinct_owners_in_the_same_class() {
        let wire = ["rail", "a", "b", "c", "d"];
        let soft = |n: &str| (usize::from(matches!(n, "c" | "d")), 0);
        let mut pins = Pins::new();
        for (n, owner) in [("a", "M1"), ("b", "M2"), ("c", "M3"), ("d", "M3")] {
            pins.insert(n, (owner, Role::Gate, 1));
        }
        let exact = |n: &str| (usize::from(n == "d"), 0);
        assert!(!shared(&wire, &pins, &exact, &soft));
        pins.insert("d", ("M4", Role::Gate, 1));
        assert!(shared(&wire, &pins, &exact, &soft));
        pins.insert("d", ("d", Role::Separate, 1));
        assert!(!shared(&wire, &pins, &exact, &soft));
    }

    #[test]
    fn two_devices_can_share_the_same_spread_among_fingers() {
        let wire = ["rail", "a", "b", "c", "d"];
        let soft = |_: &str| (0, 0);
        let exact = |n: &str| (usize::from(matches!(n, "c" | "d")), 0);
        let mut pins = Pins::new();
        for (n, owner) in [("a", "M1"), ("b", "M2"), ("c", "M1"), ("d", "M2")] {
            pins.insert(n, (owner, Role::Channel, 1));
        }
        assert!(!shared(&wire, &pins, &exact, &soft));
        // A different multiplicity or a different rank must still count.
        assert!(shared(&wire[..4], &pins, &exact, &soft));
        let offset = |n: &str| {
            (
                match n {
                    "c" => 1,
                    "d" => 2,
                    _ => 0,
                },
                0,
            )
        };
        assert!(shared(&wire, &pins, &offset, &soft));
    }
}
