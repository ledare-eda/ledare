// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing IR's own small methods that the lowering reads: a segment's
//! direction (`horizontal`); orders.py's `SpatialOrder.axis`, `edges`
//! and its equality, and its `labelled` and transforms.py's `transformed_side` as they were,
//! copied as Decided 03 of proposals/done/lowering_in_rust.md allows a
//! trivial helper from outside the lowering's package, on graph.proto's
//! messages, each computing what its original does; and how the lowering
//! names a within and a distance (`within_labelled`, `distance_labelled`),
//! as graph.py's `Within.label` and `Distance.label` say. A crate of its
//! own, which reads nothing of the lowering's, so that each of the
//! lowering's crates that reads one of them may, whichever reads which (the
//! crate `graph_rows` reads `proofs::separated`, and the crate `proofs`
//! checks a segment's direction and names a within and a distance).

use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use graph_rust_proto::ledare::routing::{Distance, Segment, SpatialOrder, Within};

/// Whether `segment` runs left or right, by its direction.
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

/// Whether two orders are the same, as orders.py's `SpatialOrder` compares
/// them: by each field but the label, which it leaves out (how the client
/// writes the order, not what it states), whatever else their messages carry.
pub fn same_order(a: &SpatialOrder, b: &SpatialOrder) -> bool {
    a.direction == b.direction
        && a.items == b.items
        && a.name == b.name
        && a.layers == b.layers
        && a.own == b.own
        && a.meets == b.meets
}

/// How the lowering names `order`, at `index` among the graph's, in its
/// constraints' reasons (as orders.py's `labelled` did): by its label where its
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

/// How the lowering names `within` in its refusals and its rows' reasons
/// (graph.py's `Within.label`): by its label where its client gives one,
/// else `within <name>`.
pub fn within_labelled(within: &Within) -> String {
    if within.label.is_empty() {
        format!("within {}", within.name)
    } else {
        within.label.clone()
    }
}

/// How the lowering names `distance` in its refusals and its rows' reasons
/// (graph.py's `Distance.label`): by its label where its client gives one,
/// else `distance <name>`.
pub fn distance_labelled(distance: &Distance) -> String {
    if distance.label.is_empty() {
        format!("distance {}", distance.name)
    } else {
        distance.label.clone()
    }
}

/// The cell's edge that `side` becomes under `transform`
/// (as transforms.py's `transformed_side` did): mirror_x swaps left and right,
/// mirror_y top and bottom, and half_turn both. None for a transform that
/// graph.proto doesn't name, which the graph's decoding refuses first.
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
