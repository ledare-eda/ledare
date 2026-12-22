// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The cuts that a pin's contact refuses on its metal (`Contact::no_cuts`):
//! refused by the graph's joins before the solve (`no_cuts_checked`), and by
//! the drawing's metal after it (`no_cuts_drawn`).

use std::collections::{BTreeSet, HashMap};

use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Node};
use ledare_literals::quoted;
use request::Request;
use shapes::Shape;
use straight_runs::landing_layer;
use tech::Tech;

use super::Error;
use super::copper_groups::group_points;
use super::joints::pieces;

/// Refuse a via that draws a cut that a pin's contact refuses
/// (`Contact::no_cuts`, a cell's pin's, placed.proto's `Contact.no_cuts`)
/// where the via joins the pin's metal on the pin's layer: at the pin, or
/// on the routing's metal of that layer joined to it, through the segments
/// of that layer, the vias at their ends, at the pin and at junctions of
/// that layer, the landings on tracks of that layer, the accesses'
/// landings and the members of the copper groups of that layer, from node
/// to node, so that a via at the end of a wire that
/// runs on along the pin, within it, or of one that takes the pin's metal
/// on beside the cell, as a wire joined to a gf180mcuD MIM capacitor's
/// bottom plate on m4 is the plate to the decks (MIMTM.10), is refused as
/// a via at the pin is: in the words of the via, the cut, the pin and the
/// contact's why, at the route's source. A refused cut that is no cut of
/// the rules is refused first. Every node and segment is checked before
/// (`nodes_checked`, `check_segments`), so each end and each pin's
/// terminal is there.
pub(super) fn no_cuts_checked(
    request: &Request,
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    terminals: &Ordered<String, Shape>,
    tech: &Tech,
) -> Result<(), Error> {
    let refusing: HashMap<&str, &[(String, String)]> = request
        .placed
        .native_rows
        .iter()
        .flat_map(|native| native.rows.iter())
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .filter(|c| !c.no_cuts.is_empty())
        .map(|c| (c.name.as_str(), c.no_cuts.as_slice()))
        .collect();
    if refusing.is_empty() {
        return Ok(());
    }
    for (contact, cuts) in &refusing {
        if let Some((cut, _)) = cuts.iter().find(|(cut, _)| !tech.is_cut(cut)) {
            return Err(Error::Layout(format!(
                "contact {}: refuses {} at its pin, which is no cut of {}'s",
                quoted(contact),
                quoted(cut),
                tech.name()
            )));
        }
    }
    // The layer of a pin's terminal or a junction, what a via at it joins.
    let layer_of = |node: &str| -> Option<&str> {
        if let Some(t) = terminals.get(node) {
            return Some(t.layer.as_str());
        }
        match nodes.get(node).and_then(|n| n.kind.as_ref()) {
            Some(Kind::Junction(j)) => Some(j.layer.as_str()),
            _ => None,
        }
    };
    // What joins two nodes on a layer, both ways.
    let mut pairs: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .map(|s| (s.start.as_str(), s.end.as_str(), s.layer.as_str()))
        .collect();
    for n in &graph.nodes {
        let Some(Kind::Via(via)) = &n.kind else {
            continue;
        };
        if let Some(at) = &via.at
            && let Some(layer) = layer_of(at)
        {
            pairs.push((&via.name, at, layer));
        }
        if let (Some(on), Some(layer)) = (via.on.as_option(), landing_layer(via)) {
            pairs.push((&via.name, &on.first, layer));
            pairs.push((&via.name, &on.second, layer));
        }
    }
    // A copper group's members are one conductor on its layer, which its
    // covers may join where nothing else of the graph does.
    for group in &graph.copper_groups {
        let points = group_points(graph, group);
        for pair in points.windows(2) {
            pairs.push((pair[0], pair[1], &group.layer));
        }
    }
    for access in &graph.accesses {
        if let Some(t) = terminals.get(access.pin.as_str())
            && nodes.contains_key(access.landing.as_str())
        {
            pairs.push((&access.pin, &access.landing, &t.layer));
        }
    }
    let mut joins: HashMap<&str, Vec<(&str, &str)>> = HashMap::new();
    for (a, b, layer) in pairs {
        joins.entry(a).or_default().push((b, layer));
        joins.entry(b).or_default().push((a, layer));
    }
    for (name, n) in nodes.iter() {
        let Some(Kind::Pin(pin)) = &n.kind else {
            continue;
        };
        let (Some(cuts), Some(terminal)) = (refusing.get(pin.source.as_str()), terminals.get(name))
        else {
            continue;
        };
        let layer = terminal.layer.as_str();
        let mut seen: BTreeSet<&str> = [name.as_str()].into();
        let mut next: Vec<&str> = vec![name.as_str()];
        while let Some(at) = next.pop() {
            if let Some(Kind::Via(via)) = nodes.get(at).and_then(|n| n.kind.as_ref()) {
                let drawn = tech.stack(&via.bottom, &via.top)?;
                for index in drawn {
                    let cut = &tech.pdk().layout.cuts[index].name;
                    if let Some((_, why)) = cuts.iter().find(|(c, _)| c == cut) {
                        return Err(Error::Layout(format!(
                            "{}: draws {cut}, joined on {layer} to {name}, a pin of {}, on whose \
                             metal no via draws {cut}: {why}",
                            via.name, pin.source
                        )));
                    }
                }
            }
            for &(other, on) in joins.get(at).map_or(&[][..], Vec::as_slice) {
                if on == layer && seen.insert(other) {
                    next.push(other);
                }
            }
        }
    }
    Ok(())
}

/// Refuse a drawn cut that a contact refuses (`Contact::no_cuts`) where it
/// stands on metal of the contact's layer that the drawing joins to the
/// contact's metal, as drawn (`no_cuts_drawn`): the drawn shapes, `drawn`,
/// with the metal drawn before the routing, `base_shapes`, where the rows
/// stand, the rows' shapes and the cells' among them, every pin's metal,
/// `terminals`, by node, and every contact's metal of the rows, each piece
/// of one net on one layer, the shapes that touch joined in turn
/// ([`pieces`]); and a cut of the drawing that overlaps a shape of a
/// refusing contact's piece, under the pad by which it stands on it. A
/// contact's metal is its pin's terminal where the graph has a pin of it,
/// else its shape where the rows stand. What [`no_cuts_checked`] refuses by
/// the graph's joins, this refuses by the drawing's, where the routing's
/// metal of a net meets the contact's with no join of the graph's: through
/// metal drawn before it, another pin's or a contact's that the graph
/// leaves out, a fill's, or two wires' that touch, as the decks merge it, a
/// cut on a gf180mcuD MIM capacitor's bottom plate metal being on the plate
/// by whatever metal joins it (MIMTM.10). In the words of the cut's owner,
/// the cut, the contact and its why.
pub fn no_cuts_drawn(
    request: &Request,
    graph: &Graph,
    terminals: &Ordered<String, Shape>,
    drawn: &[(String, Shape)],
    base_shapes: &[Shape],
) -> Result<(), Error> {
    let Some(native) = request.placed.native_rows.as_ref() else {
        return Ok(());
    };
    let contacts: Vec<&lowered_rows::Contact> = native
        .rows
        .iter()
        .flat_map(|r| r.contacts.iter().chain(r.rail.iter()))
        .collect();
    if contacts.iter().all(|c| c.no_cuts.is_empty()) {
        return Ok(());
    }
    // Each pin node's terminal by its source.
    let mut pinned: HashMap<&str, &Shape> = HashMap::new();
    let mut pins: Vec<&Shape> = Vec::new();
    for n in &graph.nodes {
        if let Some(Kind::Pin(pin)) = &n.kind
            && let Some(terminal) = terminals.get(pin.name.as_str())
        {
            pinned.entry(pin.source.as_str()).or_insert(terminal);
            pins.push(terminal);
        }
    }
    let mut shapes: Vec<Shape> = drawn.iter().map(|(_, s)| s.clone()).collect();
    shapes.extend(base_shapes.iter().cloned());
    shapes.extend(pins.iter().map(|t| (*t).clone()));
    // Each contact's metal, its pin's terminal where the graph has one.
    let start = shapes.len();
    for c in &contacts {
        let metal = pinned.get(c.name.as_str()).copied().unwrap_or(&c.shape);
        shapes.push(metal.clone());
    }
    let piece = pieces(&shapes);
    for (k, c) in contacts.iter().enumerate() {
        if c.no_cuts.is_empty() {
            continue;
        }
        let layer = &shapes[start + k].layer;
        let own = piece[start + k];
        let metal: Vec<&Rect> = shapes
            .iter()
            .zip(&piece)
            .filter(|(s, p)| **p == own && &s.layer == layer)
            .map(|(s, _)| &s.rect)
            .collect();
        for (cut, why) in &c.no_cuts {
            let on = drawn
                .iter()
                .find(|(_, s)| s.layer == *cut && metal.iter().any(|m| m.overlaps(&s.rect)));
            if let Some((owner, _)) = on {
                return Err(Error::Layout(format!(
                    "{owner}: draws {cut} on {layer} joined as drawn to the metal of {}, on \
                     which no via draws {cut}: {why}",
                    c.name
                )));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "no_cuts_tests.rs"]
mod tests;
