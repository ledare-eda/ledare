//! The routing IR's own small methods that the Rust lowering reads, copied
//! as Decided 03 of proposals/lowering_in_rust.md allows a trivial helper
//! from outside the lowering's package: graph.py's `Segment.horizontal`,
//! orders.py's `SpatialOrder.axis`, `edges`, `labelled` and its equality, and
//! transforms.py's `transformed_side`, on graph.proto's messages, each as
//! the Python computes it. A crate of its own, which reads nothing of the
//! lowering's, so that each of the lowering's crates that reads one of them
//! may, whichever reads which (graph_rows.py reads proofs.py's
//! `separated`, and proofs.py's checks a segment's direction).

use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use graph_rust_proto::ledare::routing::{Segment, SpatialOrder};

/// Whether `segment` runs left or right (graph.py's `horizontal`).
pub fn horizontal(segment: &Segment) -> bool {
    matches!(
        segment.direction.as_known(),
        Some(Direction::RIGHT | Direction::LEFT)
    )
}

/// The axis along which `order` runs (orders.py's `axis`): "x" left to
/// right, else "y".
pub fn axis(order: &SpatialOrder) -> &'static str {
    if order.direction.as_known() == Some(Order::LEFT_TO_RIGHT) {
        "x"
    } else {
        "y"
    }
}

/// Each two neighbours of `order`'s items, the lower or the left one first
/// (orders.py's `edges`): its items in their order, reversed where it runs
/// top to bottom.
pub fn edges(order: &SpatialOrder) -> Vec<(String, String)> {
    let mut items: Vec<&String> = order.items.iter().collect();
    if order.direction.as_known() == Some(Order::TOP_TO_BOTTOM) {
        items.reverse();
    }
    items
        .windows(2)
        .map(|w| (w[0].clone(), w[1].clone()))
        .collect()
}

/// Whether two orders are the same, as the Python's records compare
/// (orders.py's `SpatialOrder`'s equality): by each field but the label,
/// which it leaves out (how the client writes the order, not what it
/// states), whatever else their messages carry.
pub fn same_order(a: &SpatialOrder, b: &SpatialOrder) -> bool {
    a.direction == b.direction
        && a.items == b.items
        && a.name == b.name
        && a.layers == b.layers
        && a.own == b.own
}

/// How the lowering names `order`, at `index` among the graph's, in its
/// constraints' reasons (orders.py's `labelled`): by its label where its
/// client gives one, else `order <name>`, and one without a name by its
/// index.
pub fn labelled(order: &SpatialOrder, index: usize) -> String {
    if !order.label.is_empty() {
        return order.label.clone();
    }
    if order.name.is_empty() {
        format!("orders[{index}]")
    } else {
        format!("order {}", order.name)
    }
}

/// The cell's edge that `side` becomes under `transform`
/// (transforms.py's `transformed_side`): mirror_x swaps left and right,
/// mirror_y top and bottom, and half_turn both. None for a transform that
/// graph.proto doesn't name, where the Python's `transformed` raises
/// LayoutError, which the graph's decoding refuses first.
pub fn transformed_side(side: Side, transform: Transform) -> Option<Side> {
    let across = matches!(transform, Transform::MIRROR_X | Transform::HALF_TURN);
    let along = matches!(transform, Transform::MIRROR_Y | Transform::HALF_TURN);
    if !across && !along {
        return None;
    }
    Some(match side {
        Side::LEFT if across => Side::RIGHT,
        Side::RIGHT if across => Side::LEFT,
        Side::TOP if along => Side::BOTTOM,
        Side::BOTTOM if along => Side::TOP,
        other => other,
    })
}

#[cfg(test)]
#[path = "routing_ir_tests.rs"]
mod tests;
