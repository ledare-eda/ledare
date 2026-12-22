// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's checks against its request (`checked`), in the order that
//! decides which refusal an author sees: here those of its objects, its
//! nodes, its segments and its ends, and the call of each other's.

use std::collections::{BTreeSet, HashMap, HashSet};

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::{Boundary, Graph, Junction, Node, Segment, Via};
use lowered_rows::Object;
use placing::um;
use request::Request;
use shapes::Shape;
use straight_runs::landing_layer;
use tech::Tech;

use super::continuing::{ContinuationAnchor, Continued, continuing};
use super::copper_groups::{copper_group_nets_checked, copper_groups_checked};
use super::nets::nets;
use super::no_cuts::no_cuts_checked;
use super::relations::{distances_checked, withins_checked};
use super::{Error, direction, name};

/// A graph as `checked` checks it against its request: the graph with
/// each segment that continues a rail or checked strip as wide as the strip;
/// the names of its nodes, its segments and the objects; each node by name;
/// the pins' terminals; the metals that each node reaches; each point's alias,
/// a via at a pin or a junction being at it; the landings on tracks; the
/// segments that continue strips/rails, each with all contributing sources;
/// the resolved continuation anchors; the boundaries and the reaching
/// junctions, by name; and each node's net. Its graph's copper groups are those
/// that `copper_groups_checked` holds together as the graph states them.
#[derive(Clone, Debug)]
pub struct Checked {
    pub graph: Graph,
    pub names: Vec<String>,
    pub nodes: Ordered<String, Node>,
    pub terminals: Ordered<String, Shape>,
    pub layers: HashMap<String, BTreeSet<String>>,
    pub alias: Ordered<String, String>,
    pub landings: Ordered<String, Via>,
    pub continued: Continued,
    pub continuation_anchors: Vec<ContinuationAnchor>,
    pub boundaries: Ordered<String, Boundary>,
    pub reaching: Ordered<String, Junction>,
    pub nets: Ordered<String, String>,
}

/// `graph` checked against `request`, `pins` and `objects`, with their
/// layers and spaces of their own (`checked`); refused where it doesn't
/// hold together, by the first of its checks that fails, in this order:
/// the objects' own spaces, the names, the nodes, what the vias reach, the
/// segments that continue a rail, the segments, the copper groups as the
/// graph states them, the cuts that the pins' contacts refuse, the
/// boundaries and the reaching junctions, the withins, the distances, the
/// nets, and the copper groups' nets.
pub fn checked(
    request: &Request,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    objects: &Ordered<String, Object>,
    tech: &Tech,
) -> Result<Checked, Error> {
    check_objects(tech, objects)?;
    let names: Vec<String> = graph
        .nodes
        .iter()
        .map(|n| name(n).to_string())
        .chain(graph.segments.iter().map(|s| s.name.clone()))
        .chain(objects.iter().map(|(n, _)| n.clone()))
        .collect();
    let unique: HashSet<&str> = names.iter().map(String::as_str).collect();
    if unique.len() != names.len() || names.iter().any(|n| n.is_empty() || n.starts_with('$')) {
        return Err(Error::Layout(
            "graph objects need unique, nonempty names without a $ prefix".into(),
        ));
    }
    let mut nodes = Ordered::new();
    for n in &graph.nodes {
        nodes.insert(name(n).to_string(), n.clone());
    }
    let (mut terminals, layers, mut links, alias) = nodes_checked(tech, graph, pins, &nodes)?;
    // The landings on tracks (Via.on), by name.
    let mut landings = Ordered::new();
    for n in &graph.nodes {
        if let Some(Kind::Via(via)) = &n.kind
            && via.on.as_option().is_some()
        {
            landings.insert(via.name.clone(), (**via).clone());
        }
    }
    check_reaches(tech, graph, &layers)?;
    let (graph, continued, continuation_anchors) =
        continuing(request, graph, &nodes, &mut terminals, &alias, tech)?;
    check_segments(tech, &graph, &nodes, &layers, &mut links)?;
    copper_groups_checked(tech, &graph, &nodes, &layers)?;
    no_cuts_checked(request, &graph, &nodes, &terminals, tech)?;
    let (boundaries, reaching) = ends_checked(&graph)?;
    withins_checked(&graph, &nodes, objects)?;
    distances_checked(&graph, &nodes)?;
    let nets = nets(&graph, &nodes, &links, &terminals, pins)?;
    copper_group_nets_checked(&graph, &nets)?;
    Ok(Checked {
        graph,
        names,
        nodes,
        terminals,
        layers,
        alias,
        landings,
        continued,
        continuation_anchors,
        boundaries,
        reaching,
        nets,
    })
}

/// Whether `layer` is one of the rules' metals.
pub(super) fn is_metal(tech: &Tech, layer: &str) -> bool {
    tech.pdk().layout.metals.iter().any(|m| m == layer)
}

/// Refuse a space of its own of an object on a layer that the object
/// doesn't stand for, or not in nonnegative nm, positive only on a metal
/// or a cut, the routing's layers, as a row of cells' bound keeps a via's
/// cut the space that a cell's shape on another layer asks of it.
fn check_objects(tech: &Tech, objects: &Ordered<String, Object>) -> Result<(), Error> {
    for (name, o) in objects.iter() {
        for (layer, &nm) in o.spaces.iter().chain(o.net_spaces.iter()) {
            let routed = is_metal(tech, layer) || tech.is_cut(layer);
            if (!routed && (nm != 0 || !tech.has(layer)))
                || o.no_layers
                || (!o.layers.is_empty() && !o.layers.contains(layer))
                || nm < 0
            {
                return Err(Error::Layout(format!(
                    "{name}: a space of its own is on a layer that it stands for, in \
                     nonnegative nm (positive only on metals and cuts), not {nm} on {layer}"
                )));
            }
        }
    }
    Ok(())
}

/// The pins' terminals, the metals that each node reaches, each node's
/// links, and each point's alias.
type NodesChecked = (
    Ordered<String, Shape>,
    HashMap<String, BTreeSet<String>>,
    HashMap<String, BTreeSet<String>>,
    Ordered<String, String>,
);

/// The pins' terminals, the metals that each node reaches, each node's
/// links to the nodes that it stands at or on, and each point's alias, a
/// via at a pin or a junction being at it; refused for a pin of no
/// terminal, a via's layers out of order, a via at what is no pin or
/// junction, a landing at a node or on ends that are no vias, junctions or
/// boundaries, or one via alone that is another, and a landing on a layer
/// that is neither its via's bottom nor its top.
fn nodes_checked(
    tech: &Tech,
    graph: &Graph,
    pins: &Ordered<String, Shape>,
    nodes: &Ordered<String, Node>,
) -> Result<NodesChecked, Error> {
    let metals = &tech.pdk().layout.metals;
    let index = |layer: &str| metals.iter().position(|m| m == layer);
    let mut terminals = Ordered::new();
    let mut layers: HashMap<String, BTreeSet<String>> = HashMap::new();
    let mut links: HashMap<String, BTreeSet<String>> = nodes
        .iter()
        .map(|(n, _)| (n.clone(), BTreeSet::new()))
        .collect();
    // Coordinate co-location also identifies the intended physical joint.
    let mut alias: Ordered<String, String> = Ordered::new();
    for (n, _) in nodes.iter() {
        alias.insert(n.clone(), n.clone());
    }
    let link = |links: &mut HashMap<String, BTreeSet<String>>, a: &str, b: &str| {
        links.get_mut(a).expect("a node").insert(b.to_string());
        links.get_mut(b).expect("a node").insert(a.to_string());
    };
    for n in &graph.nodes {
        match n.kind.as_ref().expect("a node's kind") {
            Kind::Pin(pin) => {
                let Some(terminal) = pins.get(&pin.source) else {
                    return Err(Error::Layout(format!(
                        "{}: unknown terminal {}",
                        pin.name, pin.source
                    )));
                };
                terminals.insert(pin.name.clone(), terminal.clone());
                layers.insert(pin.name.clone(), [terminal.layer.clone()].into());
            }
            Kind::Junction(junction) => {
                layers.insert(junction.name.clone(), [junction.layer.clone()].into());
            }
            Kind::Boundary(boundary) => {
                layers.insert(boundary.name.clone(), [boundary.layer.clone()].into());
            }
            Kind::Via(via) => {
                let (Some(bottom), Some(top)) = (index(&via.bottom), index(&via.top)) else {
                    return Err(ordered_layers(via));
                };
                if bottom >= top {
                    return Err(ordered_layers(via));
                }
                layers.insert(
                    via.name.clone(),
                    metals[bottom..=top].iter().cloned().collect(),
                );
                if let Some(at) = &via.at {
                    let at_point = matches!(
                        nodes.get(at).and_then(|n| n.kind.as_ref()),
                        Some(Kind::Pin(_) | Kind::Junction(_))
                    );
                    if !at_point {
                        return Err(Error::Layout(format!(
                            "{}: at must name a pin or junction",
                            via.name
                        )));
                    }
                    link(&mut links, &via.name, at);
                    alias.insert(via.name.clone(), at.clone());
                }
                if let Some(on) = via.on.as_option() {
                    // A track's ends are the ends of its run on its layer, a
                    // via's, a junction's or a boundary's; a track of no
                    // run is one via's.
                    let kind = |end: &str| nodes.get(end).and_then(|n| n.kind.as_ref());
                    let on_ends = if on.first == on.second {
                        matches!(kind(&on.first), Some(Kind::Via(_)))
                    } else {
                        [&on.first, &on.second].into_iter().all(|end| {
                            matches!(
                                kind(end),
                                Some(Kind::Via(_) | Kind::Junction(_) | Kind::Boundary(_))
                            )
                        })
                    };
                    if via.at.is_some() || !on_ends {
                        return Err(Error::Layout(format!(
                            "{}: a landing stands on a track between two of its vias, at no \
                             pin or junction",
                            via.name
                        )));
                    }
                    if !on.layer.is_empty() && on.layer != via.bottom && on.layer != via.top {
                        return Err(Error::Layout(format!(
                            "{}: lands on a track of {}, which is neither its bottom, {}, nor \
                             its top, {}",
                            via.name, on.layer, via.bottom, via.top
                        )));
                    }
                    link(&mut links, &via.name, &on.first);
                }
            }
        }
    }
    Ok((terminals, layers, links, alias))
}

fn ordered_layers(via: &Via) -> Error {
    Error::Layout(format!(
        "{}: via needs ordered, distinct metal layers",
        via.name
    ))
}

/// Refuse a via that doesn't reach the layer of what it stands at, a
/// landing on a track of a layer that the track's ends don't reach, its
/// bottom's or the one that it names (`landing_layer`), and a node off the
/// metals.
fn check_reaches(
    tech: &Tech,
    graph: &Graph,
    layers: &HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    let metals: BTreeSet<&str> = tech
        .pdk()
        .layout
        .metals
        .iter()
        .map(String::as_str)
        .collect();
    for n in &graph.nodes {
        let named = name(n);
        if let Some(Kind::Via(via)) = &n.kind {
            if let Some(at) = &via.at
                && !layers[at].is_subset(&layers[named])
            {
                return Err(Error::Layout(format!(
                    "{named}: via does not reach the layer of {at}"
                )));
            }
            if let (Some(on), Some(layer)) = (via.on.as_option(), landing_layer(via)) {
                for end in [&on.first, &on.second] {
                    if !layers[end.as_str()].contains(layer) {
                        return Err(Error::Layout(format!(
                            "{named}: lands on a track of {layer}, which {end} doesn't reach"
                        )));
                    }
                }
            }
        }
        if !layers[named].iter().all(|l| metals.contains(l.as_str())) {
            return Err(Error::Layout(format!(
                "{named}: routing endpoints must be on metal"
            )));
        }
    }
    Ok(())
}

/// Refuse a segment under its layer's least width, or whose ends don't
/// reach its layer; and link each segment's ends. A segment of no
/// direction that graph.proto knows, the request's decoding refuses
/// first.
fn check_segments(
    tech: &Tech,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    layers: &HashMap<String, BTreeSet<String>>,
    links: &mut HashMap<String, BTreeSet<String>>,
) -> Result<(), Error> {
    for s in &graph.segments {
        if s.width != 0 && is_metal(tech, &s.layer) {
            let least = tech.width(&s.layer)?;
            if s.width < least {
                return Err(Error::Layout(format!(
                    "{}: {} um wide, under {}'s least width, {} um",
                    s.name,
                    um(i128::from(s.width)),
                    s.layer,
                    um(i128::from(least))
                )));
            }
        }
        for endpoint in [&s.start, &s.end] {
            let reached = nodes.contains_key(endpoint.as_str())
                && layers[endpoint.as_str()].contains(&s.layer);
            if !reached {
                return Err(Error::Layout(format!(
                    "{}: {endpoint} is not an endpoint on {}; declare a Via for a layer change",
                    s.name, s.layer
                )));
            }
        }
        links
            .get_mut(&s.start)
            .expect("a node")
            .insert(s.end.clone());
        links
            .get_mut(&s.end)
            .expect("a node")
            .insert(s.start.clone());
    }
    Ok(())
}

/// The way a segment runs into a boundary on `side`. Panics on a side
/// that graph.proto doesn't know, which the request's decoding refuses.
fn outward(side: Side) -> &'static str {
    match side {
        Side::TOP => "up",
        Side::BOTTOM => "down",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// A boundary's side as a word, as the refusal of a boundary writes it.
fn side_word(side: Side) -> &'static str {
    match side {
        Side::TOP => "top",
        Side::BOTTOM => "bottom",
        Side::LEFT => "left",
        Side::RIGHT => "right",
        _ => panic!("a boundary of no side"),
    }
}

/// The direction in which `segment` runs to its end `node`.
fn towards(segment: &Segment, node: &str) -> &'static str {
    let along = direction(segment);
    if node == segment.end {
        return along;
    }
    match along {
        "up" => "down",
        "down" => "up",
        "left" => "right",
        _ => "left",
    }
}

/// The boundaries and the reaching junctions, by name.
type Ends = (Ordered<String, Boundary>, Ordered<String, Junction>);

/// `graph`'s boundaries and its reaching junctions, the ends of segments
/// at nothing, by name; refused for a boundary that doesn't end one
/// segment running out to its edge, and a reaching junction that ends more
/// than one segment or has no counterpart. A boundary of no side that
/// graph.proto knows, the request's decoding refuses first.
fn ends_checked(graph: &Graph) -> Result<Ends, Error> {
    let mut boundaries = Ordered::new();
    let mut reaching = Ordered::new();
    for n in &graph.nodes {
        match &n.kind {
            Some(Kind::Boundary(b)) => boundaries.insert(b.name.clone(), (**b).clone()),
            Some(Kind::Junction(j)) if j.reaching => reaching.insert(j.name.clone(), (**j).clone()),
            _ => {}
        }
    }
    let incident = |name: &str| -> Vec<&Segment> {
        graph
            .segments
            .iter()
            .filter(|s| s.start == name || s.end == name)
            .collect()
    };
    for (_, b) in boundaries.iter() {
        let side = b.side.as_known().expect("a boundary's side");
        let ending = incident(&b.name);
        if ending.len() != 1 || towards(ending[0], &b.name) != outward(side) {
            return Err(Error::Layout(format!(
                "{}: a boundary ends one segment, which runs {} to it, at the cell's {} edge",
                b.name,
                outward(side),
                side_word(side)
            )));
        }
    }
    // The ends of segments at nothing, which only their counterparts hold.
    for (_, r) in reaching.iter() {
        if incident(&r.name).len() != 1 {
            return Err(Error::Layout(format!(
                "{}: a reaching junction ends one segment",
                r.name
            )));
        }
        let held = graph
            .correspondences
            .iter()
            .flat_map(|c| &c.pairs)
            .any(|p| p.first == r.name || p.second == r.name);
        if !held {
            return Err(Error::Layout(format!(
                "{}: a reaching junction needs a counterpart in a correspondence, which holds it",
                r.name
            )));
        }
    }
    Ok((boundaries, reaching))
}

#[cfg(test)]
#[path = "checked_tests.rs"]
mod tests;
