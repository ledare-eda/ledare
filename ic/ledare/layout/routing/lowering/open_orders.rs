//! An open choice, the orders that a picture leaves open, in Rust
//! (proposals/lowering_in_rust.md, steps 6 and 7): of open_orders.py, the
//! orders that the layout states (`stated_orders`), which the passes'
//! preamble reads, and those of them that a pass holds at their stated side
//! (`held_orders`), which the assembly reads; the candidates in the
//! discovery problem, the options that the completion takes and their rows
//! and terms in the solve come with step 7.

use std::collections::{BTreeSet, HashSet};

use buffa::EnumValue;
use exact::Ordered;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use lowered_rows::Object;
use request::Request;
use routing_ir::{axis, edges, same_order};
use statements::{Relation, Stated};

/// An order that the layout states (`order`) as the graph holds it
/// (`_spatial`), the inverse of `ordered`: left to right, or else bottom
/// to top, its two objects in that order, on the statement's layers.
pub fn spatial(s: &statements::Ordered) -> SpatialOrder {
    let across = matches!(s.relation, Relation::LeftOf | Relation::RightOf);
    let forward = matches!(s.relation, Relation::LeftOf | Relation::Below);
    let items = if forward {
        vec![s.first.clone(), s.second.clone()]
    } else {
        vec![s.second.clone(), s.first.clone()]
    };
    SpatialOrder {
        direction: EnumValue::from(if across {
            Direction::LEFT_TO_RIGHT
        } else {
            Direction::BOTTOM_TO_TOP
        }),
        items,
        layers: s.layers.clone(),
        ..Default::default()
    }
}

/// `graph` with the orders that the layout states (`order`) between two of
/// its objects, or its native objects, among its orders, after its own;
/// and those statements, which `Layout.finish` refuses where no lowering
/// held them (`stated_orders`).
pub fn stated_orders(
    request: &Request,
    graph: &Graph,
    objects: &Ordered<String, Object>,
) -> (Graph, Vec<statements::Ordered>) {
    let mut names: HashSet<&str> = HashSet::new();
    for n in &graph.nodes {
        names.insert(node_name(n));
    }
    names.extend(graph.segments.iter().map(|s| s.name.as_str()));
    names.extend(objects.iter().map(|(n, _)| n.as_str()));
    let used: Vec<statements::Ordered> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Ordered(o)
                if names.contains(o.first.as_str()) && names.contains(o.second.as_str()) =>
            {
                Some(o.clone())
            }
            _ => None,
        })
        .collect();
    let mut stated = graph.clone();
    stated.orders.extend(used.iter().map(spatial));
    (stated, used)
}

/// The orders of `graph` that the layout states (`order`), which a
/// picture's open orders hold at their stated side (`held_orders`): where
/// the lowering completes the orders (`completing`), all of them; where it
/// draws the orders that a pass completed, those that a completed order
/// holds, its side and its layers alike, as the pass held them. Each in the
/// graph's order, an order matched to a statement's as orders.py's
/// `SpatialOrder` compares them, by each field but the label.
pub fn held_orders(request: &Request, graph: &Graph, completing: bool) -> Vec<SpatialOrder> {
    let stated: Vec<SpatialOrder> = request
        .stated
        .iter()
        .filter_map(|s| match s {
            Stated::Ordered(o) => Some(spatial(o)),
            _ => None,
        })
        .collect();
    let found = graph
        .orders
        .iter()
        .filter(|o| stated.iter().any(|s| same_order(s, o)))
        .cloned();
    if completing {
        return found.collect();
    }
    let completed: Vec<Side> = graph.orders.iter().filter(|o| o.own).map(side).collect();
    found.filter(|o| completed.contains(&side(o))).collect()
}

/// An order's pair, axis and side, however its direction is spelt, and the
/// layers that it keeps the two apart on, none every layer.
type Side = (
    BTreeSet<String>,
    &'static str,
    Vec<(String, String)>,
    BTreeSet<String>,
);

/// `order`'s pair, axis, side and layers (`_side`), each set as the
/// Python's frozensets compare.
fn side(order: &SpatialOrder) -> Side {
    (
        order.items.iter().cloned().collect(),
        axis(order),
        edges(order),
        order.layers.iter().cloned().collect(),
    )
}

/// A node's name; "" where its kind is unset, which the request's decoding
/// refuses.
fn node_name(node: &graph_rust_proto::ledare::routing::Node) -> &str {
    use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
    match &node.kind {
        Some(Kind::Pin(pin)) => &pin.name,
        Some(Kind::Junction(junction)) => &junction.name,
        Some(Kind::Via(via)) => &via.name,
        Some(Kind::Boundary(boundary)) => &boundary.name,
        None => "",
    }
}

#[cfg(test)]
#[path = "open_orders_tests.rs"]
mod tests;
