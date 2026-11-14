//! The graph's refusals as graph_messages.py's `graph_of_message` makes them,
//! which the Rust lowering, reading graph.proto's messages as they are,
//! makes at decoding: a node's kind unset, an enum UNSPECIFIED or of a value
//! that graph.proto doesn't know, a correspondence's `about` unset, and a
//! name that repeats where the lowering asks for unique ones, each in the
//! Python's words and order.

use std::collections::HashSet;

use buffa::{EnumValue, Enumeration};
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use python_format::repr;

/// Refuse `message` where graph_messages.py's `graph_of_message` refuses
/// it, in its words, the first that it meets: its nodes, its segments, the
/// names of both, its correspondences, accesses and statements of the same
/// metal, the names of each kind of item, and its orders.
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
    for (i, o) in message.orders.iter().enumerate() {
        check_order(o, &format!("graph.orders[{i}]"))?;
    }
    Ok(())
}

/// Refuse `order`, `field`, where its direction is UNSPECIFIED or unknown,
/// as graph_messages.py's `order_of_message` does.
pub fn check_order(order: &SpatialOrder, field: &str) -> Result<(), String> {
    word(&order.direction, &format!("{field}.direction")).map(|_| ())
}

/// A node's refusal (`_node_of`): its kind unset, a pin's native area or a
/// boundary's side UNSPECIFIED or unknown.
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
/// know (`_back`): every value that it knows but 0 is a word of the Python's
/// mappings.
fn word<E: Enumeration>(value: &EnumValue<E>, field: &str) -> Result<(), String> {
    match value {
        _ if value.to_i32() == 0 => Err(format!("{field}: unspecified")),
        EnumValue::Known(_) => Ok(()),
        EnumValue::Unknown(number) => Err(format!("{field}: unknown value {number}")),
    }
}

/// Refuse a name that `names` repeats, of the graph's `fields` (`_unique`).
fn unique<'a>(names: impl Iterator<Item = &'a str>, fields: &str) -> Result<(), String> {
    let mut seen = HashSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(format!(
                "graph.{fields}: the name {} repeats, where the lowering asks for unique names",
                repr(name)
            ));
        }
    }
    Ok(())
}
