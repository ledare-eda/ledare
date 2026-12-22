// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The net of each node of the graph (`nets`), by the terminals and the
//! exports that its component reaches.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Alternative, Graph, Node, Segment};
use ledare_literals::quoted;
use shapes::Shape;

use super::Error;

/// A list of strs written as Python's `repr` writes it, as every
/// refusal's words are.
fn repr_list<'a>(items: impl IntoIterator<Item = &'a str>) -> String {
    let reprs: Vec<String> = items.into_iter().map(quoted).collect();
    format!("[{}]", reprs.join(", "))
}

/// Each node's net, the one of the terminals that its component of the
/// graph's links reaches, or, where it reaches none, the one of the
/// exports on it, as a column that a cell passes through from edge to
/// edge, its pin, which nothing joins, each component's nodes sorted; refused
/// for a component with neither, or more than one net, or one of no name.
/// An export is on the nodes of its segments, and on a pin that it names;
/// a component with terminals takes their net, which the exports' check
/// then holds each export on it to (`realization::check_exports`). During
/// partial materialization (`sites::materialized(..., false)`), unchosen
/// sites remain in `graph.sites`; a base component whose only terminals
/// arrive through those pending sites (such as a two-join `ON_TRACK` run
/// with free ends alone) takes the single net those sites consistently
/// connect it to.
pub(super) fn nets(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    links: &HashMap<String, BTreeSet<String>>,
    terminals: &Ordered<String, Shape>,
    pins: &Ordered<String, Shape>,
) -> Result<Ordered<String, String>, Error> {
    let exported = exported(graph, nodes);
    let mut components = Components::of(nodes, links, terminals, &exported);
    if !graph.sites.is_empty() && components.nets.iter().any(BTreeSet::is_empty) {
        components.take_sites_nets(graph, pins);
    }
    let mut nets: Ordered<String, String> = Ordered::new();
    for (component, found) in components.nodes.into_iter().zip(components.nets) {
        let net = match found.iter().next() {
            Some(net) if found.len() == 1 && !net.is_empty() => net.to_string(),
            _ => {
                return Err(Error::Layout(format!(
                    "{}: graph component needs terminals on exactly one named net, or none \
                     and exports on one, got {}",
                    repr_list(component.iter().copied()),
                    repr_list(found.iter().copied())
                )));
            }
        };
        for n in component {
            nets.insert(n.to_string(), net.clone());
        }
    }
    Ok(nets)
}

/// The nets of the exports on each node.
fn exported<'g>(
    graph: &'g Graph,
    nodes: &Ordered<String, Node>,
) -> HashMap<&'g str, BTreeSet<&'g str>> {
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let mut exported: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for export in &graph.exports {
        for item in std::iter::once(&export.segment).chain(&export.parts) {
            let on: Vec<&str> = match segments.get(item.as_str()) {
                Some(s) => vec![s.start.as_str(), s.end.as_str()],
                None if nodes.contains_key(item.as_str()) => vec![item.as_str()],
                None => vec![],
            };
            for node in on {
                exported
                    .entry(node)
                    .or_default()
                    .insert(export.net.as_str());
            }
        }
    }
    exported
}

/// The components of the graph's links, in the order of the first of each's
/// nodes by name.
struct Components<'a> {
    /// Each component's nodes, and the component of each node.
    nodes: Vec<BTreeSet<&'a str>>,
    of: HashMap<&'a str, usize>,
    /// The nets found for each component: one where it is as it should be.
    nets: Vec<BTreeSet<&'a str>>,
}

impl<'a> Components<'a> {
    /// The components of `links`, each with its terminals' nets, or, where it
    /// has no terminal, its exports' (`exported`).
    fn of(
        nodes: &'a Ordered<String, Node>,
        links: &'a HashMap<String, BTreeSet<String>>,
        terminals: &'a Ordered<String, Shape>,
        exported: &HashMap<&'a str, BTreeSet<&'a str>>,
    ) -> Components<'a> {
        let mut found = Components {
            nodes: Vec::new(),
            of: HashMap::new(),
            nets: Vec::new(),
        };
        let sorted: BTreeSet<&str> = nodes.iter().map(|(n, _)| n.as_str()).collect();
        for name in sorted {
            if found.of.contains_key(name) {
                continue;
            }
            let component = linked(links, name);
            let mut nets: BTreeSet<&str> = component
                .iter()
                .filter_map(|n| terminals.get(*n).map(|t| t.net.as_str()))
                .collect();
            if nets.is_empty() {
                nets = component
                    .iter()
                    .filter_map(|n| exported.get(n))
                    .flatten()
                    .copied()
                    .collect();
            }
            let id = found.nodes.len();
            for &n in &component {
                found.of.insert(n, id);
            }
            found.nodes.push(component);
            found.nets.push(nets);
        }
        found
    }

    /// Gives each component of no net the net to which the alternatives of the
    /// graph's pending sites join it, where they agree on one, again and again
    /// as each net found may give another; once none more is found so, a
    /// component on whose net they don't agree takes all that they give,
    /// which its refusal names.
    fn take_sites_nets(&mut self, graph: &'a Graph, pins: &'a Ordered<String, Shape>) {
        loop {
            let mut inferred: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); self.nodes.len()];
            for alternative in graph.sites.iter().flat_map(|s| &s.alternatives) {
                self.infer(alternative, pins, &mut inferred);
            }
            let mut changed = false;
            for (c, found) in inferred.iter().enumerate() {
                if self.nets[c].is_empty() && found.len() == 1 {
                    self.nets[c] = found.clone();
                    changed = true;
                }
            }
            if !changed {
                for (c, found) in inferred.into_iter().enumerate() {
                    if self.nets[c].is_empty() && !found.is_empty() {
                        self.nets[c] = found;
                    }
                }
                break;
            }
        }
    }

    /// Adds to `inferred`, by component, the net that `alternative` would give
    /// each component of no net: the one net of what it joins it to.
    fn infer(
        &self,
        alternative: &'a Alternative,
        pins: &'a Ordered<String, Shape>,
        inferred: &mut [BTreeSet<&'a str>],
    ) {
        // The nets of the alternative's own pins.
        let mut own_pins: HashMap<&str, &str> = HashMap::new();
        for n in &alternative.nodes {
            if let Some(Kind::Pin(p)) = &n.kind
                && let Some(t) = pins.get(p.source.as_str())
            {
                own_pins.insert(&p.name, t.net.as_str());
            }
        }
        for group in joined(&self.joins(alternative)) {
            let mut netless: Vec<usize> = Vec::new();
            let mut nets: BTreeSet<&str> = BTreeSet::new();
            for item in group {
                match item {
                    AltNode::Comp(c) if self.nets[c].is_empty() => netless.push(c),
                    AltNode::Comp(c) => nets.extend(self.nets[c].iter().copied()),
                    AltNode::Own(name) => nets.extend(own_pins.get(name)),
                }
            }
            if nets.len() == 1 {
                for c in netless {
                    inferred[c].extend(nets.iter().copied());
                }
            }
        }
    }

    /// What `alternative` joins, both ways: by its segments, its accesses and
    /// where its vias stand.
    fn joins(&self, alternative: &'a Alternative) -> Joins<'a> {
        let node = |name: &'a str| {
            self.of
                .get(name)
                .map_or(AltNode::Own(name), |&c| AltNode::Comp(c))
        };
        let mut joins = Joins::new();
        let mut join = |a: &'a str, b: &'a str| {
            let (u, v) = (node(a), node(b));
            joins.entry(u).or_default().insert(v);
            joins.entry(v).or_default().insert(u);
        };
        for s in &alternative.segments {
            join(&s.start, &s.end);
        }
        for a in &alternative.accesses {
            join(&a.pin, &a.landing);
        }
        for n in &alternative.nodes {
            if let Some(Kind::Via(v)) = &n.kind {
                if let Some(at) = &v.at {
                    join(&v.name, at);
                }
                if let Some(on) = v.on.as_option() {
                    join(&v.name, &on.first);
                    join(&v.name, &on.second);
                }
            }
        }
        joins
    }
}

/// The nodes that `links` reach from `name`, itself among them.
fn linked<'a>(links: &'a HashMap<String, BTreeSet<String>>, name: &'a str) -> BTreeSet<&'a str> {
    let mut pending = vec![name];
    let mut component: BTreeSet<&str> = BTreeSet::new();
    while let Some(current) = pending.pop() {
        if component.insert(current) {
            pending.extend(
                links[current]
                    .iter()
                    .map(String::as_str)
                    .filter(|n| !component.contains(n)),
            );
        }
    }
    component
}

/// What an alternative of a site joins: a component of the graph's own nodes,
/// or a node of the alternative's own.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum AltNode<'a> {
    Comp(usize),
    Own(&'a str),
}

/// What each is joined to.
type Joins<'a> = BTreeMap<AltNode<'a>, BTreeSet<AltNode<'a>>>;

/// The groups that `joins` join, each once.
fn joined<'a>(joins: &Joins<'a>) -> Vec<Vec<AltNode<'a>>> {
    let mut groups = Vec::new();
    let mut seen: BTreeSet<AltNode<'_>> = BTreeSet::new();
    for &start in joins.keys() {
        if !seen.insert(start) {
            continue;
        }
        let mut stack = vec![start];
        let mut group = vec![start];
        while let Some(cur) = stack.pop() {
            for &nxt in joins.get(&cur).into_iter().flatten() {
                if seen.insert(nxt) {
                    stack.push(nxt);
                    group.push(nxt);
                }
            }
        }
        groups.push(group);
    }
    groups
}

#[cfg(test)]
#[path = "nets_tests.rs"]
mod tests;
