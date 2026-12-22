// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the graph's copper groups: each as it states itself
//! (`copper_groups_checked`), and its members' nets once those are known
//! (`copper_group_nets_checked`).

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{CopperGroup, Graph, Node, Segment};
use ledare_literals::quoted;
use tech::Tech;

use super::Error;
use super::checked::is_metal;

/// The points at which `group`'s members stand on its layer, in its order
/// (`group_points`): a segment's start, which the segment joins to its
/// end, and a via itself; none of a name that names neither, which
/// `copper_groups_checked` refuses.
pub(super) fn group_points<'g>(graph: &'g Graph, group: &'g CopperGroup) -> Vec<&'g str> {
    group
        .members
        .iter()
        .filter_map(|m| {
            if let Some(s) = graph.segments.iter().find(|s| s.name == *m) {
                return Some(s.start.as_str());
            }
            graph
                .nodes
                .iter()
                .any(|n| matches!(&n.kind, Some(Kind::Via(v)) if v.name == *m))
                .then_some(m.as_str())
        })
        .collect()
}

/// A node's kind as a refusal names it.
fn kind_word(kind: &Kind) -> &'static str {
    match kind {
        Kind::Pin(_) => "a pin",
        Kind::Junction(_) => "a junction",
        Kind::Via(_) => "a via",
        Kind::Boundary(_) => "a boundary",
    }
}

/// Refuse a copper group of `graph`'s (graph.proto's `CopperGroup`), the
/// first in its order, as it states itself, before the lowering joins its
/// members' shapes by a name of its own, which the separation proof would
/// take as one conductor whatever their nets and layers
/// (`one_conductor`): one of an empty name, one with a `$`, or one that
/// another group has; one whose layer is no metal, or that names no net;
/// one of no members; a member named twice, one that is no segment or via
/// of the graph, a segment of another layer, or a via that doesn't reach
/// the layer; a waived run that names none of its member segments, or one
/// twice; and a cover whose owner is no node that reaches the layer, or one
/// of whose edges is unset, names no member, or takes a member's edge
/// across the other axis. Its members' nets and the owners' are checked
/// once the nets are known (`copper_group_nets_checked`), and the shapes'
/// union in the solve (graph_footprints/copper_groups.rs, `copper_groups`).
pub(super) fn copper_groups_checked(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    layers: &HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    use graph_rust_proto::ledare::routing::cover_edge::Side as EdgeSide;
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    let mut named: HashSet<&str> = HashSet::new();
    for group in &graph.copper_groups {
        let name = group.name.as_str();
        if name.is_empty() || name.starts_with('$') || !named.insert(name) {
            return Err(Error::Layout(format!(
                "copper group {}: copper groups need unique, nonempty names without a $ prefix",
                quoted(name)
            )));
        }
        let layer = group.layer.as_str();
        let refused = |why: String| Err(Error::Layout(format!("copper group {name}: {why}")));
        if !is_metal(tech, layer) {
            return refused(format!("its layer, {}, is no metal", quoted(layer)));
        }
        if group.net.is_empty() {
            return refused("names no net".into());
        }
        if group.members.is_empty() {
            return refused("has no members".into());
        }
        let mut members: HashSet<&str> = HashSet::new();
        for member in &group.members {
            let m = member.as_str();
            if !members.insert(m) {
                return refused(format!("names {m} among its members twice"));
            }
            if let Some(s) = segments.get(m) {
                if s.layer != layer {
                    return refused(format!(
                        "its member {m} is a segment of {}, not of {layer}",
                        s.layer
                    ));
                }
                continue;
            }
            match nodes.get(m).and_then(|n| n.kind.as_ref()) {
                Some(Kind::Via(_)) if layers[m].contains(layer) => {}
                Some(Kind::Via(_)) => {
                    return refused(format!(
                        "its member {m} is a via that doesn't reach {layer}"
                    ));
                }
                Some(kind) => {
                    return refused(format!(
                        "its member {m} is {}, where a member is a segment or a via",
                        kind_word(kind)
                    ));
                }
                None => {
                    return refused(format!(
                        "its member {} is no segment or via of the graph",
                        quoted(m)
                    ));
                }
            }
        }
        let mut waived: HashSet<&str> = HashSet::new();
        for w in &group.area_waived {
            if !segments.contains_key(w.as_str()) || !members.contains(w.as_str()) {
                return refused(format!(
                    "waives the area of {}, which is none of its member segments",
                    quoted(w)
                ));
            }
            if !waived.insert(w.as_str()) {
                return refused(format!("waives the area of {w} twice"));
            }
        }
        for (k, cover) in group.covers.iter().enumerate() {
            let owner = cover.owner.as_str();
            if !nodes.contains_key(owner) {
                return refused(format!(
                    "its cover {k} is owned by {}, which is no node of the graph",
                    quoted(owner)
                ));
            }
            if !layers[owner].contains(layer) {
                return refused(format!(
                    "its cover {k} is owned by {owner}, which doesn't reach {layer}"
                ));
            }
            for (edge, field, across) in [
                ("left", &cover.left, false),
                ("bottom", &cover.bottom, true),
                ("right", &cover.right, false),
                ("top", &cover.top, true),
            ] {
                let Some(edge_of) = field.as_option() else {
                    return refused(format!("its cover {k} has no {edge} edge"));
                };
                if !members.contains(edge_of.member.as_str()) {
                    return refused(format!(
                        "its cover {k}'s {edge} edge is of {}, which is none of its members",
                        quoted(&edge_of.member)
                    ));
                }
                let fits = match edge_of.side.as_known() {
                    Some(EdgeSide::LEFT | EdgeSide::RIGHT) => !across,
                    Some(EdgeSide::BOTTOM | EdgeSide::TOP) => across,
                    _ => false,
                };
                if !fits {
                    return refused(format!(
                        "its cover {k}'s {edge} edge takes {}'s edge across the other axis, \
                         where a left or right edge takes a left or right one and a bottom or \
                         top edge a bottom or top one",
                        edge_of.member
                    ));
                }
            }
        }
    }
    Ok(())
}

/// Refuse a copper group whose member or cover's owner is on another net
/// than the group names (`copper_group_nets_checked`), a segment by its
/// start's net, the first in the groups' order, as a member of another net
/// would short it to the group's by the lowering's join. The groups are
/// checked as stated before (`copper_groups_checked`), so each member is a
/// segment or a node of the graph, each with its net.
pub(super) fn copper_group_nets_checked(
    graph: &Graph,
    nets: &Ordered<String, String>,
) -> Result<(), Error> {
    let segments: HashMap<&str, &Segment> = graph
        .segments
        .iter()
        .map(|s| (s.name.as_str(), s))
        .collect();
    for group in &graph.copper_groups {
        let owners = group.covers.iter().map(|c| c.owner.as_str());
        for name in group.members.iter().map(String::as_str).chain(owners) {
            let node = segments.get(name).map_or(name, |s| s.start.as_str());
            let net = nets.get(node).expect("a node's net");
            if *net != group.net {
                return Err(Error::Layout(format!(
                    "copper group {}: {name} is on {net}, not on the group's net, {}",
                    group.name, group.net
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "copper_groups_tests.rs"]
mod tests;
