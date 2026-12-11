// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The graph's refusals as graph_messages.py's `graph_of_message` makes them,
//! which the lowering, reading graph.proto's messages as they are, makes at
//! decoding: a node's kind unset, an enum UNSPECIFIED or of a value that
//! graph.proto doesn't know, a correspondence's `about` unset, and a name
//! that repeats where the lowering asks for unique ones, each in its words
//! and order, so that the lowering refuses what the graph's conversion
//! refuses (decisions/routing.md, "The routing graph's message
//! (graph.proto, ..."); and an access's bound decoded as its
//! `access_bound_of_message` decodes it.

use std::collections::HashSet;

use buffa::{EnumValue, Enumeration};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder, access_bound};
use ledare_literals::quoted;
use results::{AccessBound, BoundSide};
use shapes::Shape;

/// Refuse `message` where graph_messages.py's `graph_of_message` refuses
/// it, in its words, the first that it meets: its nodes, its segments, the
/// names of both, its correspondences, accesses, statements of the same
/// metal and withins, the names of each kind of item, the distances' last,
/// and its orders.
pub fn check_graph(message: &Graph) -> Result<(), String> {
    for (i, n) in message.nodes.iter().enumerate() {
        check_node(&n.kind, &format!("graph.nodes[{i}]"))?;
    }
    for (i, s) in message.segments.iter().enumerate() {
        word(&s.direction, &format!("graph.segments[{i}].direction"))?;
    }
    let names = message
        .nodes
        .iter()
        .map(|n| node_name(&n.kind))
        .chain(message.segments.iter().map(|s| s.name.as_str()));
    unique(names, "nodes and segments")?;
    for (i, c) in message.correspondences.iter().enumerate() {
        let field = format!("graph.correspondences[{i}]");
        if c.about.as_option().is_none() {
            return Err(format!("{field}.about: unset"));
        }
        word(&c.transform, &format!("{field}.transform"))?;
        for (k, axis) in c.free.iter().enumerate() {
            word(axis, &format!("{field}.free[{k}]"))?;
        }
    }
    for (i, a) in message.accesses.iter().enumerate() {
        word(&a.side, &format!("graph.accesses[{i}].side"))?;
    }
    for (i, m) in message.same_metals.iter().enumerate() {
        word(&m.coverage, &format!("graph.same_metals[{i}].coverage"))?;
    }
    for (i, w) in message.withins.iter().enumerate() {
        word(&w.end, &format!("graph.withins[{i}].end"))?;
    }
    unique(
        message.correspondences.iter().map(|c| c.name.as_str()),
        "correspondences",
    )?;
    unique(message.accesses.iter().map(|a| a.name.as_str()), "accesses")?;
    unique(message.spacings.iter().map(|s| s.name.as_str()), "spacings")?;
    unique(message.widths.iter().map(|w| w.name.as_str()), "widths")?;
    unique(
        message.same_metals.iter().map(|m| m.name.as_str()),
        "same_metals",
    )?;
    unique(message.withins.iter().map(|w| w.name.as_str()), "withins")?;
    unique(
        message.distances.iter().map(|d| d.name.as_str()),
        "distances",
    )?;
    for (i, o) in message.orders.iter().enumerate() {
        check_order(o, &format!("graph.orders[{i}]"))?;
    }
    // A site's alternatives' items are the graph's where the lowering
    // chooses them, refused as the graph's are; the sites' names and what
    // they name the crate `sites` checks.
    for (i, site) in message.sites.iter().enumerate() {
        for (k, alternative) in site.alternatives.iter().enumerate() {
            let field = format!("graph.sites[{i}].alternatives[{k}]");
            for (j, n) in alternative.nodes.iter().enumerate() {
                check_node(&n.kind, &format!("{field}.nodes[{j}]"))?;
            }
            for (j, s) in alternative.segments.iter().enumerate() {
                word(&s.direction, &format!("{field}.segments[{j}].direction"))?;
            }
            for (j, a) in alternative.accesses.iter().enumerate() {
                word(&a.side, &format!("{field}.accesses[{j}].side"))?;
            }
        }
    }
    Ok(())
}

/// Refuse `order`, `field`, where its direction is UNSPECIFIED or unknown,
/// as graph_messages.py's `order_of_message` does.
pub fn check_order(order: &SpatialOrder, field: &str) -> Result<(), String> {
    word(&order.direction, &format!("{field}.direction")).map(|_| ())
}

/// The bound that `message` holds (`access_bound_of_message`): refused
/// where its obstacle or the obstacle's rectangle is unset, the rectangle
/// empty, the obstacle's source of a value that cell.proto doesn't know, or
/// its side UNSPECIFIED or unknown, in that order.
pub fn access_bound_of_message(
    message: &graph_rust_proto::ledare::routing::AccessBound,
) -> Result<AccessBound, String> {
    let shape = message
        .obstacle
        .as_option()
        .ok_or("access bound obstacle: unset")?;
    let rect = shape
        .rect
        .as_option()
        .ok_or("access bound obstacle.rect: unset")?;
    let rect = crate::rows_messages::rect_of(rect, "access bound obstacle.rect")?;
    if let EnumValue::Unknown(source) = shape.source {
        return Err(format!(
            "access bound obstacle.source: unknown value {source}"
        ));
    }
    word(&message.side, "access bound side")?;
    let side = match message.side.as_known() {
        Some(access_bound::Side::ABOVE) => BoundSide::Above,
        Some(access_bound::Side::LEFT) => BoundSide::Left,
        Some(access_bound::Side::RIGHT) => BoundSide::Right,
        _ => BoundSide::Below,
    };
    Ok(AccessBound {
        access: message.access.clone(),
        obstacle: Shape {
            layer: shape.layer.clone(),
            rect,
            net: shape.net.clone(),
            source: shape.source.to_i32(),
            relaxed_strip: shape.relaxed_strip,
        },
        side,
        limit: message.limit,
    })
}

/// A node's refusal (graph_messages.py's `_node_of`): its kind unset, a
/// pin's native area or a boundary's side UNSPECIFIED or unknown.
fn check_node(kind: &Option<Kind>, field: &str) -> Result<(), String> {
    match kind {
        Some(Kind::Pin(pin)) => word(&pin.native_area, &format!("{field}.pin.native_area")),
        Some(Kind::Junction(_)) | Some(Kind::Via(_)) => Ok(()),
        Some(Kind::Boundary(boundary)) => word(&boundary.side, &format!("{field}.boundary.side")),
        None => Err(format!(
            "{field}: its kind (pin, junction, via or boundary) is unset"
        )),
    }
}

/// A node's name; "" where its kind is unset, which `check_node` refuses
/// before any name is read.
fn node_name(kind: &Option<Kind>) -> &str {
    match kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => "",
    }
}

/// Refuse an enum UNSPECIFIED (0) or of a value that graph.proto doesn't
/// know, as graph_messages.py's `_back` does: every value that it knows but
/// 0 is a word of the graph's records.
fn word<E: Enumeration>(value: &EnumValue<E>, field: &str) -> Result<(), String> {
    match value {
        _ if value.to_i32() == 0 => Err(format!("{field}: unspecified")),
        EnumValue::Known(_) => Ok(()),
        EnumValue::Unknown(number) => Err(format!("{field}: unknown value {number}")),
    }
}

/// Refuse a name that `names` repeats, of the graph's `fields`
/// (graph_messages.py's `_unique`).
fn unique<'a>(names: impl Iterator<Item = &'a str>, fields: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!(
                "graph.{fields}: the name {} repeats, where the lowering asks for unique names",
                quoted(name)
            ));
        }
    }
    Ok(())
}
