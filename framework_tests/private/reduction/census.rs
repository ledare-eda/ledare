// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A structural census of the experimental RC reduction
//! (//ledare/circuit/reduction) on a block's extracted cards: what each policy
//! leaves of the nodes, the device and port nodes and the parasitic resistors
//! and capacitors, and whether the reduction keeps the invariants that
//! `check` checks, independently of how the reduction finds its groups.
//! It simulates nothing, so it says nothing of electrical error.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use circuit_rust_proto::ledare::Cards;
use circuit_rust_proto::ledare::cards::card::Element;
use rc_reduction::{Policy, Reduced};

#[cfg(test)]
#[path = "census_tests.rs"]
mod tests;

/// The limit, in ohms, of the threshold and bounded policies.
pub const LIMIT_OHMS: f64 = 10.0;

/// The policies of the census, each with its label, in the table's order.
pub const POLICIES: [(&str, Policy); 3] = [
    ("identity", Policy::Identity),
    ("threshold", Policy::Threshold(LIMIT_OHMS)),
    ("bounded", Policy::Bounded(LIMIT_OHMS)),
];

/// Names of the checks reported by the census.
pub const INVARIANTS: [&str; 12] = [
    "keys",
    "fixed",
    "ports",
    "joined",
    "maximal",
    "bound",
    "cards",
    "devices",
    "resistors",
    "capacitance",
    "dc",
    "order",
];

/// The structure of a body of cards.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counts {
    /// The ports and every card's nets.
    pub nodes: usize,
    /// The ports and the nets on device terminals.
    pub terminals: usize,
    /// The resistor cards.
    pub resistors: usize,
    /// The capacitor cards.
    pub capacitors: usize,
}

/// One policy's reduction of a body of cards.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The policy's label.
    pub policy: &'static str,
    /// The structure of the reduced cards.
    pub counts: Counts,
    /// The input's device and port nodes less their distinct representatives:
    /// how many of them the reduction joined to another.
    pub merged_terminals: usize,
    /// The most nodes that one representative stands for.
    pub largest_group: usize,
    /// The most, of any group, of the least total resistance of a tree of
    /// the input's resistors within the policy's limit that joins the group.
    pub tree_ohms: f64,
}

/// The rows of every policy of `POLICIES` on `cards`, a block's whose ports
/// are `ports`, and the invariants that they break, each a line.
///
/// # Errors
///
/// The reduction's refusal, or a value that isn't a number.
pub fn census(cards: &Cards, ports: &[String]) -> Result<(Vec<Row>, Vec<String>), String> {
    let mut rows = Vec::new();
    let mut broken = Vec::new();
    let reversed = reversed(cards);
    for (label, policy) in POLICIES {
        let reduced =
            rc_reduction::reduce(cards, ports, policy).map_err(|e| format!("{label}: {e}"))?;
        let (row, found) = check(label, cards, ports, policy, &reduced)?;
        broken.extend(found.into_iter().map(|line| format!("{label}: {line}")));
        let again =
            rc_reduction::reduce(cards, ports, policy).map_err(|e| format!("{label}: {e}"))?;
        if again.cards != reduced.cards || again.representatives != reduced.representatives {
            broken.push(format!(
                "{label}: order: a second reduction differs from the first"
            ));
        }
        let turned =
            rc_reduction::reduce(&reversed, ports, policy).map_err(|e| format!("{label}: {e}"))?;
        if turned.representatives != reduced.representatives {
            let differs = (reduced.representatives.iter())
                .filter(|(node, group)| turned.representatives.get(*node) != Some(*group))
                .count();
            broken.push(format!(
                "{label}: order: the cards reversed, and each passive's nets, give {differs} \
                 nodes another representative"
            ));
        }
        rows.push(row);
    }
    Ok((rows, broken))
}

/// The row of `reduced`, `policy`'s reduction of `input`, whose ports are
/// `ports`, and the invariants that it breaks, each a line.
///
/// # Errors
///
/// A value of `input` that isn't a number.
fn check(
    label: &'static str,
    input: &Cards,
    ports: &[String],
    policy: Policy,
    reduced: &Reduced,
) -> Result<(Row, Vec<String>), String> {
    let representatives = &reduced.representatives;
    let nodes = nodes(input, ports);
    let mut broken = Vec::new();
    let keys: BTreeSet<&str> = representatives.keys().map(String::as_str).collect();
    if keys != nodes {
        let missing = nodes.difference(&keys).count();
        let extra = keys.difference(&nodes).count();
        broken.push(format!(
            "keys: the representatives miss {missing} of the input's nodes and name {extra} \
             others"
        ));
        let row = Row {
            policy: label,
            counts: counts(&reduced.cards, ports),
            merged_terminals: 0,
            largest_group: 0,
            tree_ohms: 0.0,
        };
        return Ok((row, broken));
    }
    let group = |node: &str| representatives[node].as_str();
    broken.extend(first(
        "fixed",
        (representatives.iter())
            .filter(|(_, group)| representatives.get(*group) != Some(*group))
            .map(|(node, group)| format!("{node}'s representative {group} isn't its own")),
    ));
    broken.extend(first(
        "ports",
        (ports.iter())
            .filter(|port| group(port) != port.as_str())
            .map(|port| format!("port {port} is represented by {}", group(port))),
    ));
    let limit = match policy {
        Policy::Identity => 0.0,
        Policy::Threshold(ohms) | Policy::Bounded(ohms) => ohms,
    };
    let resistors = passives(input, true)?;
    let trees = trees(&nodes, &resistors, limit, &group);
    broken.extend(first(
        "joined",
        trees.unjoined.iter().map(|node| {
            format!(
                "{node} is joined to {} by no resistors of at most {limit} ohms",
                group(node)
            )
        }),
    ));
    if let Policy::Threshold(_) = policy {
        let ported: BTreeSet<&str> = ports.iter().map(|port| group(port)).collect();
        broken.extend(first(
            "maximal",
            (resistors.iter())
                .filter(|r| r.value <= limit && group(r.a) != group(r.b))
                .filter(|r| !(ported.contains(group(r.a)) && ported.contains(group(r.b))))
                .map(|r| {
                    format!(
                        "{} of {} ohms joins two groups not both of a port",
                        r.name, r.value
                    )
                }),
        ));
    }
    if let Policy::Bounded(bound) = policy {
        broken.extend(first(
            "bound",
            (trees.ohms.iter())
                .filter(|(_, ohms)| **ohms > bound * (1.0 + 1e-12))
                .map(|(group, ohms)| format!("{group}'s least tree is {ohms} ohms")),
        ));
    }
    if policy == Policy::Identity && reduced.cards != *input {
        broken.push("cards: the identity changes the cards".to_string());
    }
    broken.extend(cards_kept(input, &reduced.cards, &group));
    broken.extend(capacitance(input, &reduced.cards, &group)?);
    broken.extend(dc(input, ports, &reduced.cards, &group)?);
    let terminals = terminals(input, ports);
    let joined: BTreeSet<&str> = terminals.iter().map(|node| group(node)).collect();
    let row = Row {
        policy: label,
        counts: counts(&reduced.cards, ports),
        merged_terminals: terminals.len() - joined.len(),
        largest_group: trees.members.values().copied().max().unwrap_or(0),
        tree_ohms: trees.ohms.values().copied().fold(0.0, f64::max),
    };
    Ok((row, broken))
}

/// The structure of `cards`, whose ports are `ports`.
#[must_use]
fn counts(cards: &Cards, ports: &[String]) -> Counts {
    let of = |resistor: bool| {
        (cards.cards.iter())
            .filter(|card| match &card.element {
                Some(Element::Resistor(_)) => resistor,
                Some(Element::Capacitor(_)) => !resistor,
                _ => false,
            })
            .count()
    };
    Counts {
        nodes: nodes(cards, ports).len(),
        terminals: terminals(cards, ports).len(),
        resistors: of(true),
        capacitors: of(false),
    }
}

/// The table of each specimen's rows, by its name, with what its columns
/// count, in plain text.
#[must_use]
pub fn table(specimens: &[(String, Vec<Row>)]) -> String {
    let mut text = String::new();
    let width = specimens
        .iter()
        .map(|(name, _)| name.len())
        .max()
        .unwrap_or(0)
        .max(8);
    let _ = writeln!(
        text,
        "{:width$}  {:9}  {:>6}  {:>8}  {:>6}  {:>6}  {:>6}  {:>7}  {:>9}",
        "specimen", "policy", "nodes", "dev+port", "R", "C", "merged", "largest", "tree ohms"
    );
    for (name, rows) in specimens {
        for row in rows {
            let c = row.counts;
            let _ = writeln!(
                text,
                "{name:width$}  {:9}  {:>6}  {:>8}  {:>6}  {:>6}  {:>6}  {:>7}  {:>9.3}",
                row.policy,
                c.nodes,
                c.terminals,
                c.resistors,
                c.capacitors,
                row.merged_terminals,
                row.largest_group,
                row.tree_ohms,
            );
        }
    }
    text
}

/// What `table`'s columns count, a line each.
pub const LEGEND: &str = "\
nodes: the ports and every card's nets, after the reduction.
dev+port: the ports and the nets on device terminals, after the reduction.
R, C: the resistor and capacitor cards, after the reduction.
merged: the input's device and port nodes less their distinct representatives.
largest: the most input nodes that one representative stands for.
tree ohms: the most, of any group, of the least total resistance of a tree of
  the input's resistors within the limit that joins the group; a threshold's
  chains can exceed its limit, a bound's cannot.
";

/// The ports and every card's nets of `cards`.
fn nodes<'a>(cards: &'a Cards, ports: &'a [String]) -> BTreeSet<&'a str> {
    let mut found: BTreeSet<&str> = ports.iter().map(String::as_str).collect();
    for card in &cards.cards {
        found.extend(circuit_cards::nets(card).iter().map(String::as_str));
    }
    found
}

/// The ports and the nets on device terminals of `cards`.
fn terminals<'a>(cards: &'a Cards, ports: &'a [String]) -> BTreeSet<&'a str> {
    let mut found: BTreeSet<&str> = ports.iter().map(String::as_str).collect();
    for card in &cards.cards {
        if let Some(Element::Device(device)) = &card.element {
            found.extend(device.nets.iter().map(String::as_str));
        }
    }
    found
}

/// A resistor or a capacitor of a body of cards.
struct Passive<'a> {
    name: &'a str,
    a: &'a str,
    b: &'a str,
    /// In ohms or farads.
    value: f64,
}

/// The resistors of `cards`, or its capacitors, in order.
fn passives(cards: &Cards, resistors: bool) -> Result<Vec<Passive<'_>>, String> {
    let mut found = Vec::new();
    for card in &cards.cards {
        let ideal = match &card.element {
            Some(Element::Resistor(ideal)) if resistors => ideal,
            Some(Element::Capacitor(ideal)) if !resistors => ideal,
            _ => continue,
        };
        let [a, b] = ideal.nets.as_slice() else {
            return Err(format!("{}: not two nets", card.name));
        };
        let value =
            circuit_cards::number(&ideal.value, 0).map_err(|e| format!("{}: {e}", card.name))?;
        found.push(Passive {
            name: &card.name,
            a,
            b,
            value,
        });
    }
    Ok(found)
}

/// `name`'s first case of `cases` and how many there are, or None where
/// there is none.
fn first(name: &str, mut cases: impl Iterator<Item = String>) -> Option<String> {
    let found = cases.next()?;
    let more = cases.count();
    Some(if more == 0 {
        format!("{name}: {found}")
    } else {
        format!("{name}: {found}, and {more} more")
    })
}

/// A union of disjoint sets of indices.
struct Forest {
    parent: Vec<usize>,
}

impl Forest {
    fn new(size: usize) -> Self {
        Self {
            parent: (0..size).collect(),
        }
    }

    fn root(&mut self, mut i: usize) -> usize {
        while self.parent[i] != i {
            self.parent[i] = self.parent[self.parent[i]];
            i = self.parent[i];
        }
        i
    }

    /// Whether `i` and `j` were apart, joining them.
    fn join(&mut self, i: usize, j: usize) -> bool {
        let (i, j) = (self.root(i), self.root(j));
        self.parent[i.max(j)] = i.min(j);
        i != j
    }
}

/// Each group's least tree of resistors within a limit.
struct Trees<'a> {
    /// The input nodes that each representative stands for.
    members: BTreeMap<&'a str, usize>,
    /// The least total resistance of a tree of resistors within the limit
    /// that joins each group, of groups of more than one node.
    ohms: BTreeMap<&'a str, f64>,
    /// The nodes that no such resistors join to their representative.
    unjoined: Vec<&'a str>,
}

/// The least trees of `resistors` of at most `limit` ohms that join each
/// group of `nodes` that `group` gives: a minimum spanning forest of the
/// group's resistors within the limit, Kruskal's, ties broken by name.
fn trees<'a>(
    nodes: &BTreeSet<&'a str>,
    resistors: &[Passive<'a>],
    limit: f64,
    group: &impl Fn(&str) -> &'a str,
) -> Trees<'a> {
    let ids: BTreeMap<&str, usize> = nodes.iter().copied().zip(0..).collect();
    let mut within: Vec<&Passive> = (resistors.iter())
        .filter(|r| r.value <= limit && group(r.a) == group(r.b))
        .collect();
    within.sort_by(|r, s| r.value.total_cmp(&s.value).then_with(|| r.name.cmp(s.name)));
    let mut forest = Forest::new(nodes.len());
    let mut ohms: BTreeMap<&str, f64> = BTreeMap::new();
    for r in within {
        if forest.join(ids[r.a], ids[r.b]) {
            *ohms.entry(group(r.a)).or_default() += r.value;
        }
    }
    let mut members: BTreeMap<&str, usize> = BTreeMap::new();
    let mut unjoined = Vec::new();
    for node in nodes {
        *members.entry(group(node)).or_default() += 1;
        let at = forest.root(ids[node]);
        if ids.get(group(node)).is_none_or(|&id| forest.root(id) != at) {
            unjoined.push(*node);
        }
    }
    Trees {
        members,
        ohms,
        unjoined,
    }
}

// Walk both lists once. The result is a subsequence of the original
// cards. Capacitance is checked separately by unordered pair since it
// may move between cards. All other surviving values must be identical.
fn cards_kept<'a>(input: &Cards, output: &Cards, group: &impl Fn(&str) -> &'a str) -> Vec<String> {
    let mut broken = Vec::new();
    let mut kept = output.cards.iter().peekable();
    for original in &input.cards {
        let name = &original.name;
        let mapped: Vec<_> = circuit_cards::nets(original)
            .iter()
            .map(|n| group(n))
            .collect();
        let same = mapped.first() == mapped.last();
        let Some(card) = kept.next_if(|next| next.name == *name) else {
            match &original.element {
                Some(Element::Device(_)) => broken.push(format!("devices: dropped {name}")),
                Some(Element::Resistor(_)) if !same => {
                    broken.push(format!("resistors: dropped {name} between groups"));
                }
                _ => {}
            }
            continue;
        };
        if circuit_cards::nets(card) != mapped {
            broken.push(format!("cards: wrong terminals on {name}"));
        }
        match (&original.element, &card.element) {
            (Some(Element::Device(was)), Some(Element::Device(is))) => {
                if was.cell != is.cell || was.parameters != is.parameters {
                    broken.push(format!("devices: changed {name}"));
                }
            }
            (Some(Element::Resistor(was)), Some(Element::Resistor(is))) => {
                if same || was.value != is.value {
                    broken.push(format!("resistors: shorted or changed {name}"));
                }
            }
            (Some(Element::Capacitor(_)), Some(Element::Capacitor(_))) => {
                if same {
                    broken.push(format!("capacitance: shorted {name}"));
                }
            }
            _ => broken.push(format!("cards: changed the kind of {name}")),
        }
    }
    if let Some(extra) = kept.next() {
        broken.push(format!("cards: unexpected or out of order {}", extra.name));
    }
    broken
}

/// What breaks the keeping of capacitance between groups: of each pair of
/// distinct groups, the input's capacitors' sum, theirs in `output`.
fn capacitance<'a>(
    input: &'a Cards,
    output: &'a Cards,
    group: &impl Fn(&str) -> &'a str,
) -> Result<Vec<String>, String> {
    let sums = |pairs: Vec<(&'a str, &'a str, f64)>| {
        let mut sums: BTreeMap<(&str, &str), f64> = BTreeMap::new();
        for (a, b, farads) in pairs {
            if a != b {
                *sums.entry((a.min(b), a.max(b))).or_default() += farads;
            }
        }
        sums
    };
    let was = sums(
        (passives(input, false)?.into_iter())
            .map(|c| (group(c.a), group(c.b), c.value))
            .collect(),
    );
    let is = sums(
        (passives(output, false)?.into_iter())
            .map(|c| (c.a, c.b, c.value))
            .collect(),
    );
    let pairs: BTreeSet<&(&str, &str)> = was.keys().chain(is.keys()).collect();
    Ok(first(
        "capacitance",
        pairs.into_iter().filter_map(|pair| {
            let (a, b) = (
                was.get(pair).copied().unwrap_or(0.0),
                is.get(pair).copied().unwrap_or(0.0),
            );
            ((a - b).abs() > 1e-9 * a.abs().max(b.abs()))
                .then(|| format!("{} to {}: {a:e} F became {b:e} F", pair.0, pair.1))
        }),
    )
    .into_iter()
    .collect())
}

/// What breaks the keeping of the nodes' connection by resistors: two
/// nodes that `input`'s resistors connect are of groups that `output`'s
/// connect, and the converse.
fn dc<'a>(
    input: &'a Cards,
    ports: &'a [String],
    output: &'a Cards,
    group: &impl Fn(&str) -> &'a str,
) -> Result<Vec<String>, String> {
    let components = |cards: &'a Cards| -> Result<BTreeMap<&'a str, usize>, String> {
        let nodes = nodes(cards, ports);
        let ids: BTreeMap<&str, usize> = nodes.iter().copied().zip(0..).collect();
        let mut forest = Forest::new(nodes.len());
        for r in passives(cards, true)? {
            forest.join(ids[r.a], ids[r.b]);
        }
        Ok(ids
            .into_iter()
            .map(|(node, id)| (node, forest.root(id)))
            .collect())
    };
    let (was, is) = (components(input)?, components(output)?);
    let mut forward: BTreeMap<usize, Option<usize>> = BTreeMap::new();
    let mut backward: BTreeMap<usize, usize> = BTreeMap::new();
    let mut broken = Vec::new();
    for (node, component) in &was {
        let found = is.get(group(node)).copied();
        if *forward.entry(*component).or_insert(found) != found {
            broken.push(format!(
                "{node}'s group isn't connected as its input's net is"
            ));
        } else if let Some(found) = found
            && *backward.entry(found).or_insert(*component) != *component
        {
            broken.push(format!("{node}'s group is connected to another input net"));
        }
    }
    Ok(first("dc", broken.into_iter()).into_iter().collect())
}

/// `cards` in reverse order, each resistor's and capacitor's nets reversed.
fn reversed(cards: &Cards) -> Cards {
    let mut turned = cards.clone();
    turned.cards.reverse();
    for card in &mut turned.cards {
        if let Some(Element::Resistor(ideal) | Element::Capacitor(ideal)) = &mut card.element {
            ideal.nets.reverse();
        }
    }
    turned
}
