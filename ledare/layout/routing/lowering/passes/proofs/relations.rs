// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checks of the relations that a graph states between its items: an
//! item held within an object (`withins_checked`), and two items held at
//! most a distance apart (`distances_checked`).

use exact::Ordered;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::within::End as WithinEnd;
use graph_rust_proto::ledare::routing::{Graph, Node};
use ledare_literals::quoted;
use lowered_rows::Object;
use routing_ir::horizontal;

use super::Error;

/// Refuse a within of `graph`'s, the first in its order: one whose name,
/// which its rows name as their source, is empty, as a correspondence's
/// empty name is refused (a `$` is no matter, as the name is no variable of
/// the solve's); one that holds its item's points at an end, `LEFT` or
/// `RIGHT`, which no client asks, as a point flush with an edge would put
/// half the item past it, or on layers, as a point has none; one whose
/// item is a junction and that holds its shapes; one whose item is no via
/// or segment of the graph, or by its points no via, junction or segment;
/// and one whose object is none of `objects`; the last five named by its
/// label (`within_labelled`), as graph_messages.py's way there refuses the
/// points' two in the same words. A within holds an item's own shapes, a
/// via's pads and cuts and a segment's wire, or by its points, a via's or
/// a junction's point or a segment's two ends' points. A junction's shapes
/// are those of the vias and the wires' ends that stand at it, so only a
/// within by its points holds it, as Stick's expansion holds a column's
/// join to a strap on the column's own layer (decisions/routing.md, "A column written within a
/// band's ends is held there by the IR's own relation, ..."). A pin's
/// shapes are what lands on it, and a boundary has none, and no client
/// holds either by its point, which stands on its terminal, which the rows
/// place, or at the cell's edge: either is refused both ways. The object
/// is one of the placement's, whose edges the rows place.
pub(super) fn withins_checked(
    graph: &Graph,
    nodes: &Ordered<String, Node>,
    objects: &Ordered<String, Object>,
) -> Result<(), Error> {
    for w in &graph.withins {
        if w.name.is_empty() {
            return Err(Error::Layout(format!(
                "within {}: withins need nonempty names, which their rows name as their source",
                quoted(&w.name)
            )));
        }
        let label = routing_ir::within_labelled(w);
        if w.points {
            let side = match w.end.as_known() {
                Some(WithinEnd::LEFT) => Some("left"),
                Some(WithinEnd::RIGHT) => Some("right"),
                _ => None,
            };
            if let Some(side) = side {
                return Err(Error::Layout(format!(
                    "{label}: a within by its points takes no end, {side}, as a point flush \
                     with {}'s {side} edge would put half of {} past it",
                    w.object, w.item
                )));
            }
            if !w.layers.is_empty() {
                return Err(Error::Layout(format!(
                    "{label}: a within by its points names no layers, {}, as it holds no \
                     shape whose layer they would choose",
                    w.layers.join(", ")
                )));
            }
        }
        let kind = nodes.get(w.item.as_str()).and_then(|n| n.kind.as_ref());
        let segment = graph.segments.iter().any(|s| s.name == w.item);
        match kind {
            Some(Kind::Via(_)) => {}
            Some(Kind::Junction(_)) if w.points => {}
            Some(Kind::Junction(_)) => {
                return Err(Error::Layout(format!(
                    "{label}: {} is a junction, which only a within by its points holds, as its \
                     shapes are those of the vias and the wires' ends that stand at it",
                    w.item
                )));
            }
            _ if segment => {}
            _ if w.points => {
                return Err(Error::Layout(format!(
                    "{label}: {} is no via, junction or segment of the graph, which a within \
                     by its points holds",
                    w.item
                )));
            }
            _ => {
                return Err(Error::Layout(format!(
                    "{label}: {} is no via or segment of the graph, which a within holds",
                    w.item
                )));
            }
        }
        if objects.get(w.object.as_str()).is_none() {
            return Err(Error::Layout(format!(
                "{label}: {} is no object of the placement",
                w.object
            )));
        }
    }
    Ok(())
}

/// Refuse a distance of `graph`'s, the first in its order: one whose
/// name, its rows' source, is empty; one under 0 nm, which no two points
/// meet; one whose two items are one, which would state nothing; and one
/// of an item that is no via, junction, pin or segment along its axis of
/// the graph, of its first item before its second; the last three named by
/// its label (`distance_labelled`). A distance holds its items by their
/// points: a via's, a junction's or a pin's point, a pin's where the graph's
/// segments meet it, within its terminal's window, which holds its x and its
/// y alike, and a segment's whose two ends share the coordinate that it
/// holds, across x a vertical one's, across y (`across_y`) a horizontal
/// one's. A segment the other way spans that coordinate, so that no one
/// value stands for it, and a boundary's point stands at the cell's edge,
/// which no client holds by its point (decisions/routing.md, "Two items of
/// the graph are held at most a distance apart, across x or across y, by
/// the IR's own relation, ...").
pub(super) fn distances_checked(graph: &Graph, nodes: &Ordered<String, Node>) -> Result<(), Error> {
    for d in &graph.distances {
        if d.name.is_empty() {
            return Err(Error::Layout(format!(
                "distance {}: distances need nonempty names, which their rows name as their \
                 source",
                quoted(&d.name)
            )));
        }
        let label = routing_ir::distance_labelled(d);
        if d.most < 0 {
            return Err(Error::Layout(format!(
                "{label}: at most {} nm apart, under 0, which no two points meet",
                d.most
            )));
        }
        if d.first == d.second {
            return Err(Error::Layout(format!(
                "{label}: holds {} at a distance from itself, which states nothing",
                d.first
            )));
        }
        // The segment that a distance holds along its axis, and the one
        // that spans it, as its words say them.
        let (along, spanning, axis, across) = if d.across_y {
            ("horizontal", "vertical", "y", " across y")
        } else {
            ("vertical", "horizontal", "x", "")
        };
        for item in [&d.first, &d.second] {
            let kind = nodes.get(item.as_str()).and_then(|n| n.kind.as_ref());
            let segment = graph.segments.iter().find(|s| s.name == *item);
            match (kind, segment) {
                (Some(Kind::Via(_) | Kind::Junction(_) | Kind::Pin(_)), _) => {}
                (_, Some(s)) if horizontal(s) == d.across_y => {}
                (_, Some(_)) => {
                    return Err(Error::Layout(format!(
                        "{label}: {item} is a {spanning} segment, whose two points span \
                         {axis}, where a distance{across} holds a {along} one by its {axis}"
                    )));
                }
                _ => {
                    return Err(Error::Layout(format!(
                        "{label}: {item} is no via, junction, pin or {along} segment of the \
                         graph, which a distance{across} holds by its point"
                    )));
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "relations_tests.rs"]
mod tests;
