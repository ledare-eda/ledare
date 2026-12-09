// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Pure-proto graph and statement renaming for tests that check a lowering
//! draws the same geometry whatever its objects are called
//! (routing/renaming.py's `reversing` and `renamed_statements` in Rust).
//!
//! Ties in the metric solve's objective were once broken in the names' order,
//! which moved the StrongARM's outputs' steps when a column was renamed.
//! `reversed_names` assigns every routing name an `n<6 digits>` token whose
//! lexicographic order reverses the original; `reversing` and `reversing_with`
//! apply that map across a `Graph` and its placed `Object`s while preserving
//! graph order and pins' native sources; and `renamed_statements` renames the
//! routing names referenced by statements (`single_cuts`, `two_cuts`,
//! `no_end_pads`, `order`, `side`).
//!
//! Depends only on the routing, rows, cell, and statements proto crates, so
//! both `//ledare/layout/routing/lowering:lower_proxy` and
//! `//ledare/layout/draw/lowering_cases:renaming_cases` share one source of
//! truth without violating package layering.

use std::collections::{BTreeMap, BTreeSet};

use cell_rust_proto::ledare::RelaxationStatement;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as Node;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

/// The name of a node, or `None` if its `kind` oneof is unset.
fn opt_node_name(node: &graph::Node) -> Option<&str> {
    match &node.kind {
        Some(Node::Pin(p)) => Some(&p.name),
        Some(Node::Junction(j)) => Some(&j.name),
        Some(Node::Via(v)) => Some(&v.name),
        Some(Node::Boundary(b)) => Some(&b.name),
        None => None,
    }
}

/// The name of a node.
///
/// Panics if `node.kind` is unset.
pub fn node_name(node: &graph::Node) -> &str {
    opt_node_name(node).expect("a node of a kind")
}

fn routing_names(graph: &graph::Graph, objects: &[placed::Object]) -> BTreeSet<String> {
    let mut names: BTreeSet<String> = BTreeSet::new();
    names.extend(
        graph
            .nodes
            .iter()
            .filter_map(opt_node_name)
            .map(str::to_string),
    );
    names.extend(graph.segments.iter().map(|s| s.name.clone()));
    names.extend(objects.iter().map(|o| o.name.clone()));
    names.extend(graph.correspondences.iter().map(|c| c.name.clone()));
    names.extend(graph.accesses.iter().map(|a| a.name.clone()));
    names.extend(graph.spacings.iter().map(|s| s.name.clone()));
    names.extend(graph.widths.iter().map(|w| w.name.clone()));
    names.extend(graph.same_metals.iter().map(|m| m.name.clone()));
    names.extend(graph.copper_groups.iter().map(|g| g.name.clone()));
    for site in &graph.sites {
        names.insert(site.name.clone());
        names.extend(site.slots.iter().cloned());
        for alternative in &site.alternatives {
            names.extend(
                alternative
                    .nodes
                    .iter()
                    .filter_map(opt_node_name)
                    .map(str::to_string),
            );
            names.extend(alternative.segments.iter().map(|s| s.name.clone()));
            names.extend(alternative.accesses.iter().map(|a| a.name.clone()));
            names.extend(alternative.copper_groups.iter().map(|g| g.name.clone()));
        }
    }
    for w in &graph.withins {
        names.extend([w.name.clone(), w.item.clone(), w.object.clone()]);
    }
    for d in &graph.distances {
        names.extend([d.name.clone(), d.first.clone(), d.second.clone()]);
    }
    for o in &graph.orders {
        names.extend(o.items.iter().cloned());
    }
    names
}

/// The names that `reversing` gives `graph`'s objects and `objects`, by their
/// original names, sorting in reverse (`renaming.py`'s `_reversed`): every
/// name of a node, a segment, an object, a correspondence, an access, a
/// spacing, a width, a statement of the same metal, a copper group, a site
/// (and its slots, and its alternatives' nodes, segments, accesses and copper
/// groups, but not the alternatives' own names, which only the site's
/// alternatives share), a within (and its item and object), a distance (and
/// its two items), and an order's item, the last in order `n000001`.
pub fn reversed_names(
    graph: &graph::Graph,
    objects: &[placed::Object],
) -> BTreeMap<String, String> {
    let names = routing_names(graph, objects);
    let count = names.len();
    names
        .into_iter()
        .enumerate()
        .map(|(k, name)| (name, format!("n{:06}", count - k)))
        .collect()
}

/// Like `reversed_names`, assigning every routing name an `n<digits>` alias
/// whose lexicographical order reverses the original, while guaranteeing no
/// generated alias equals any name in `avoid` or appears as a substring of
/// any text in `kept_texts`.
///
/// Uses `n000001..=n{count:06}` whenever collision-free; otherwise shifts the
/// contiguous numeric range upward (with uniform zero-padded width so
/// lexicographical order still reverses the original names) until every
/// generated alias is disjoint from `avoid` and every string in `kept_texts`.
pub fn reversed_names_avoiding(
    graph: &graph::Graph,
    objects: &[placed::Object],
    avoid: &BTreeSet<String>,
    kept_texts: &[String],
) -> BTreeMap<String, String> {
    let names = routing_names(graph, objects);
    let count = names.len();
    if count == 0 {
        return BTreeMap::new();
    }
    let mut start: usize = 1;
    loop {
        let max_num = start + count - 1;
        let width = max_num.to_string().len().max(6);
        let collides = (0..count).any(|k| {
            let token = format!("n{:0width$}", start + count - 1 - k);
            avoid.contains(&token) || kept_texts.iter().any(|t| t.contains(&token))
        });
        if !collides {
            return names
                .into_iter()
                .enumerate()
                .map(|(k, name)| (name, format!("n{:0width$}", start + count - 1 - k)))
                .collect();
        }
        start += count;
    }
}

/// `node` with its name, and the nodes that a via stands at or lands
/// between, renamed by `name`.
fn rename_node(node: &mut graph::Node, name: &dyn Fn(&str) -> String) {
    match node.kind.as_mut() {
        Some(Node::Pin(p)) => p.name = name(&p.name),
        Some(Node::Junction(j)) => j.name = name(&j.name),
        Some(Node::Boundary(b)) => b.name = name(&b.name),
        Some(Node::Via(v)) => {
            v.name = name(&v.name);
            v.at = v.at.as_deref().map(name);
            if let Some(on) = v.on.as_option_mut() {
                on.first = name(&on.first);
                on.second = name(&on.second);
            }
        }
        None => {}
    }
}

/// `s` with its name and its ends renamed by `name`.
fn rename_segment(s: &mut graph::Segment, name: &dyn Fn(&str) -> String) {
    s.name = name(&s.name);
    s.start = name(&s.start);
    s.end = name(&s.end);
}

/// `a` with its name, its pin, its landing and its envelope renamed by
/// `name`.
fn rename_access(a: &mut graph::NativeAccess, name: &dyn Fn(&str) -> String) {
    a.name = name(&a.name);
    a.pin = name(&a.pin);
    a.landing = name(&a.landing);
    a.envelope = a.envelope.iter().map(|e| name(e)).collect();
}

/// `g` with its name, its members, its waived runs and its covers' owners
/// and edges' members renamed by `name`.
fn rename_copper_group(g: &mut graph::CopperGroup, name: &dyn Fn(&str) -> String) {
    g.name = name(&g.name);
    g.members = g.members.iter().map(|m| name(m)).collect();
    g.area_waived = g.area_waived.iter().map(|w| name(w)).collect();
    for c in &mut g.covers {
        c.owner = name(&c.owner);
        for edge in [&mut c.left, &mut c.bottom, &mut c.right, &mut c.top] {
            if let Some(edge) = edge.as_option_mut() {
                edge.member = name(&edge.member);
            }
        }
    }
}

/// `site` with its name, its slots, each alternative's nodes, segments,
/// accesses, copper groups and bindings, and its images' correspondences,
/// sites and nodes renamed by `name`; the alternatives' own names kept.
fn rename_site(site: &mut graph::Site, name: &dyn Fn(&str) -> String) {
    site.name = name(&site.name);
    site.slots = site.slots.iter().map(|s| name(s)).collect();
    for alternative in &mut site.alternatives {
        for node in &mut alternative.nodes {
            rename_node(node, name);
        }
        for s in &mut alternative.segments {
            rename_segment(s, name);
        }
        for a in &mut alternative.accesses {
            rename_access(a, name);
        }
        for g in &mut alternative.copper_groups {
            rename_copper_group(g, name);
        }
        for b in &mut alternative.bindings {
            b.slot = name(&b.slot);
            b.node = name(&b.node);
        }
    }
    for image in &mut site.images {
        image.correspondence = name(&image.correspondence);
        image.site = name(&image.site);
        for alternative in &mut image.alternatives {
            for pair in &mut alternative.nodes {
                pair.first = name(&pair.first);
                pair.second = name(&pair.second);
            }
        }
    }
}

fn apply_renaming(
    graph: &graph::Graph,
    objects: &[placed::Object],
    names: &BTreeMap<String, String>,
    clear_labels: bool,
) -> (graph::Graph, Vec<placed::Object>) {
    let name = |old: &str| -> String { names.get(old).cloned().unwrap_or_else(|| old.to_string()) };
    let mut renamed = graph.clone();
    for node in &mut renamed.nodes {
        rename_node(node, &name);
    }
    for s in &mut renamed.segments {
        rename_segment(s, &name);
    }
    for o in &mut renamed.orders {
        o.items = o.items.iter().map(|i| name(i)).collect();
    }
    for e in &mut renamed.exports {
        e.segment = name(&e.segment);
        e.parts = e.parts.iter().map(|p| name(p)).collect();
    }
    for c in &mut renamed.correspondences {
        c.name = name(&c.name);
        for pair in &mut c.pairs {
            pair.first = name(&pair.first);
            pair.second = name(&pair.second);
        }
        if let Some(about) = c.about.as_option_mut() {
            about.first = name(&about.first);
            about.second = name(&about.second);
        }
    }
    for a in &mut renamed.accesses {
        rename_access(a, &name);
    }
    for s in &mut renamed.spacings {
        s.name = name(&s.name);
        if clear_labels {
            s.label.clear();
        }
    }
    for w in &mut renamed.widths {
        w.name = name(&w.name);
        if clear_labels {
            w.label.clear();
        }
    }
    for m in &mut renamed.same_metals {
        m.name = name(&m.name);
    }
    for g in &mut renamed.copper_groups {
        rename_copper_group(g, &name);
    }
    for site in &mut renamed.sites {
        rename_site(site, &name);
    }
    for w in &mut renamed.withins {
        w.name = name(&w.name);
        w.item = name(&w.item);
        w.object = name(&w.object);
        if clear_labels {
            w.label.clear();
        }
    }
    for d in &mut renamed.distances {
        d.name = name(&d.name);
        d.first = name(&d.first);
        d.second = name(&d.second);
        if clear_labels {
            d.label.clear();
        }
    }
    let objects = objects
        .iter()
        .map(|o| placed::Object {
            name: name(&o.name),
            ..o.clone()
        })
        .collect();
    (renamed, objects)
}

/// `graph` and `objects` with every routing name mapped through `names`,
/// preserving graph order, objects' records, and pins' native sources; a
/// renamed spacing's, width's, within's, and distance's label is cleared, as
/// their reasons name them by their names. Any reference absent from `names`
/// (as in a malformed graph meant to be refused by `lower`) is left untouched.
pub fn reversing_with(
    graph: &graph::Graph,
    objects: &[placed::Object],
    names: &BTreeMap<String, String>,
) -> (graph::Graph, Vec<placed::Object>) {
    apply_renaming(graph, objects, names, true)
}

/// Like `reversing_with`, but preserves client diagnostic `label` fields on
/// spacings, widths, withins, and distances so a transparent renaming proxy
/// (`lower_proxy`) round-trips diagnostics without losing original labels.
pub fn reversing_keeping_labels(
    graph: &graph::Graph,
    objects: &[placed::Object],
    names: &BTreeMap<String, String>,
) -> (graph::Graph, Vec<placed::Object>) {
    apply_renaming(graph, objects, names, false)
}

/// `graph` and `objects` with every name renamed by `reversed_names` so that
/// the names sort in reverse, each object's record as it was, pins keeping
/// their native sources; a renamed spacing's, width's, within's, and
/// distance's label dropped (`renaming.py`'s `reversing`).
pub fn reversing(
    graph: &graph::Graph,
    objects: &[placed::Object],
) -> (graph::Graph, Vec<placed::Object>) {
    let new = reversed_names(graph, objects);
    reversing_with(graph, objects, &new)
}

/// `statements` with every routing object name renamed by `names`:
/// - `single_cuts.at`, `two_cuts.at`, and `no_end_pads.at` (each sorted, as
///   the statements write them),
/// - `ordered.first` and `ordered.second`,
/// - `sided.via` and `sided.other`.
///
/// Other statement kinds are returned unchanged.
pub fn renamed_statements(
    statements: &[Statement],
    names: impl Fn(&str) -> String,
) -> Vec<Statement> {
    let renamed = |at: &[String]| -> Vec<String> {
        let mut found: Vec<String> = at.iter().map(|v| names(v)).collect();
        found.sort();
        found
    };
    statements
        .iter()
        .map(|s| {
            let mut s = s.clone();
            match s.kind.as_mut() {
                Some(Stated::SingleCuts(single)) if !single.at.is_empty() => {
                    single.at = renamed(&single.at);
                }
                Some(Stated::TwoCuts(two)) if !two.at.is_empty() => {
                    two.at = renamed(&two.at);
                }
                Some(Stated::NoEndPads(relaxed)) if !relaxed.at.is_empty() => {
                    let RelaxationStatement { at, .. } = relaxed.as_mut();
                    *at = renamed(at);
                }
                Some(Stated::Ordered(order)) => {
                    order.first = names(&order.first);
                    order.second = names(&order.second);
                }
                Some(Stated::Sided(sided)) => {
                    sided.via = names(&sided.via);
                    sided.other = names(&sided.other);
                }
                _ => {}
            }
            s
        })
        .collect()
}

#[cfg(test)]
#[path = "renaming_tests.rs"]
mod tests;
