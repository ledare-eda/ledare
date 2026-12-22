// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The net of each node of the graph (`nets`), by the terminals and the
//! exports that its component reaches.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node, Segment};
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
    // The nets of the exports on each node.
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
    let mut components: Vec<BTreeSet<&str>> = Vec::new();
    let mut comp_of: HashMap<&str, usize> = HashMap::new();
    let mut comp_nets: Vec<BTreeSet<&str>> = Vec::new();
    let sorted: BTreeSet<&str> = nodes.iter().map(|(n, _)| n.as_str()).collect();
    for name in sorted {
        if comp_of.contains_key(name) {
            continue;
        }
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
        let mut found: BTreeSet<&str> = component
            .iter()
            .filter_map(|n| terminals.get(*n).map(|t| t.net.as_str()))
            .collect();
        if found.is_empty() {
            found = component
                .iter()
                .filter_map(|n| exported.get(n))
                .flatten()
                .copied()
                .collect();
        }
        let id = components.len();
        for &n in &component {
            comp_of.insert(n, id);
        }
        components.push(component);
        comp_nets.push(found);
    }
    if !graph.sites.is_empty() && comp_nets.iter().any(BTreeSet::is_empty) {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        enum AltNode<'a> {
            Comp(usize),
            Own(&'a str),
        }
        fn add_edge<'a>(
            adj: &mut BTreeMap<AltNode<'a>, BTreeSet<AltNode<'a>>>,
            comp_of: &HashMap<&str, usize>,
            a: &'a str,
            b: &'a str,
        ) {
            let u = comp_of
                .get(a)
                .map_or(AltNode::Own(a), |&c| AltNode::Comp(c));
            let v = comp_of
                .get(b)
                .map_or(AltNode::Own(b), |&c| AltNode::Comp(c));
            adj.entry(u).or_default().insert(v);
            adj.entry(v).or_default().insert(u);
        }
        loop {
            let mut inferred: Vec<BTreeSet<&str>> = vec![BTreeSet::new(); components.len()];
            for alt in graph.sites.iter().flat_map(|s| &s.alternatives) {
                let mut adj: BTreeMap<AltNode<'_>, BTreeSet<AltNode<'_>>> = BTreeMap::new();
                let mut own_pins: HashMap<&str, &str> = HashMap::new();
                for s in &alt.segments {
                    add_edge(&mut adj, &comp_of, &s.start, &s.end);
                }
                for a in &alt.accesses {
                    add_edge(&mut adj, &comp_of, &a.pin, &a.landing);
                }
                for n in &alt.nodes {
                    match &n.kind {
                        Some(Kind::Via(v)) => {
                            if let Some(at) = &v.at {
                                add_edge(&mut adj, &comp_of, &v.name, at);
                            }
                            if let Some(on) = v.on.as_option() {
                                add_edge(&mut adj, &comp_of, &v.name, &on.first);
                                add_edge(&mut adj, &comp_of, &v.name, &on.second);
                            }
                        }
                        Some(Kind::Pin(p)) => {
                            if let Some(t) = pins.get(p.source.as_str()) {
                                own_pins.insert(&p.name, t.net.as_str());
                            }
                        }
                        _ => {}
                    }
                }
                let mut seen: BTreeSet<AltNode<'_>> = BTreeSet::new();
                let keys: Vec<AltNode<'_>> = adj.keys().copied().collect();
                for start in keys {
                    if !seen.insert(start) {
                        continue;
                    }
                    let mut stack = vec![start];
                    let mut group = vec![start];
                    while let Some(cur) = stack.pop() {
                        for &nxt in adj.get(&cur).into_iter().flatten() {
                            if seen.insert(nxt) {
                                stack.push(nxt);
                                group.push(nxt);
                            }
                        }
                    }
                    let mut netless: Vec<usize> = Vec::new();
                    let mut group_nets: BTreeSet<&str> = BTreeSet::new();
                    for item in group {
                        match item {
                            AltNode::Comp(c) => {
                                if comp_nets[c].is_empty() {
                                    netless.push(c);
                                } else {
                                    group_nets.extend(comp_nets[c].iter().copied());
                                }
                            }
                            AltNode::Own(name) => {
                                if let Some(&net) = own_pins.get(name) {
                                    group_nets.insert(net);
                                }
                            }
                        }
                    }
                    if !netless.is_empty() && group_nets.len() == 1 {
                        for c in netless {
                            inferred[c].extend(group_nets.iter().copied());
                        }
                    }
                }
            }
            let mut changed = false;
            for (c, found) in inferred.iter().enumerate() {
                if comp_nets[c].is_empty() && found.len() == 1 {
                    comp_nets[c] = found.clone();
                    changed = true;
                }
            }
            if !changed {
                for (c, found) in inferred.into_iter().enumerate() {
                    if comp_nets[c].is_empty() && !found.is_empty() {
                        comp_nets[c] = found;
                    }
                }
                break;
            }
        }
    }
    let mut nets: Ordered<String, String> = Ordered::new();
    for (component, found) in components.into_iter().zip(comp_nets) {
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

#[cfg(test)]
#[path = "nets_tests.rs"]
mod tests;
