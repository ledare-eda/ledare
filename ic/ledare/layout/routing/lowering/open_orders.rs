//! An open choice, the orders that a picture leaves open, in Rust
//! (proposals/lowering_in_rust.md, steps 6 and 7): of open_orders.py, the
//! orders that the layout states (`stated_orders`), which the passes'
//! preamble reads; the candidates in the discovery problem, the options
//! that the completion takes and their rows and terms in the solve come
//! with step 7.

use std::collections::HashSet;

use buffa::EnumValue;
use exact::Ordered;
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use graph_rust_proto::ledare::routing::{Graph, SpatialOrder};
use lowered_rows::Object;
use request::Request;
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
