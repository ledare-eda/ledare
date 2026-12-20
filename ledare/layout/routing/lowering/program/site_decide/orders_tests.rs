// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `site_decide::orders` (`order_label`, `layers_overlap`,
//! `layers_cover`, `orders_overlap`, and `same_direction_side`).

use super::*;
use graph_rust_proto::ledare::routing::spatial_order::Direction;

fn order(dir: Direction, items: &[&str], layers: &[&str]) -> SpatialOrder {
    SpatialOrder {
        direction: dir.into(),
        items: items.iter().map(|s| (*s).to_string()).collect(),
        layers: layers.iter().map(|s| (*s).to_string()).collect(),
        own: true,
        ..Default::default()
    }
}

#[test]
fn order_label_prefers_explicit_label_then_name_then_default() {
    let mut o = SpatialOrder::default();
    assert_eq!(order_label(&o), "orders[0]");
    o.name = "sep_v1_v2".into();
    assert_eq!(order_label(&o), "order sep_v1_v2");
    o.label = "explicit label".into();
    assert_eq!(order_label(&o), "explicit label");
}

#[test]
fn layers_overlap_cover_and_orders_overlap_handle_empty_superset_and_disjoint() {
    let m45 = ["m4".to_string(), "m5".to_string()];
    let m45_vias = [
        "m4".to_string(),
        "m5".to_string(),
        "via3".to_string(),
        "via4".to_string(),
    ];
    let m3 = ["m3".to_string()];
    let all: [String; 0] = [];

    assert!(layers_overlap(&m45, &m45_vias));
    assert!(!layers_overlap(&m45, &m3));
    assert!(layers_overlap(&all, &m3));
    assert!(layers_overlap(&m3, &all));

    assert!(layers_cover(&all, &m45));
    assert!(layers_cover(&m45_vias, &m45));
    assert!(!layers_cover(&m45, &m45_vias));
    assert!(!layers_cover(&m45, &all));

    let base = order(Direction::LEFT_TO_RIGHT, &["v1", "v2"], &["m4", "m5"]);
    let widened = order(
        Direction::BOTTOM_TO_TOP,
        &["v2", "v1"],
        &["m4", "m5", "via3", "via4"],
    );
    let disjoint = order(Direction::LEFT_TO_RIGHT, &["v1", "v2"], &["m3"]);
    let other_pair = order(Direction::LEFT_TO_RIGHT, &["v0", "v1"], &["m4", "m5"]);

    assert!(orders_overlap(&base, &widened));
    assert!(!orders_overlap(&base, &disjoint));
    assert!(!orders_overlap(&base, &other_pair));
}

#[test]
fn same_direction_side_matches_across_different_layer_sets() {
    let base_left = order(Direction::LEFT_TO_RIGHT, &["v1", "v2"], &["m4", "m5"]);
    let local_left = order(
        Direction::LEFT_TO_RIGHT,
        &["v1", "v2"],
        &["m4", "m5", "via3", "via4"],
    );
    let local_opposite = order(
        Direction::LEFT_TO_RIGHT,
        &["v2", "v1"],
        &["m4", "m5", "via3", "via4"],
    );
    let base_below = order(Direction::BOTTOM_TO_TOP, &["v1", "v2"], &["m4", "m5"]);
    let local_below = order(
        Direction::BOTTOM_TO_TOP,
        &["v1", "v2"],
        &["m4", "m5", "via3", "via4"],
    );

    assert!(same_direction_side(&base_left, &local_left));
    assert!(same_direction_side(&base_below, &local_below));
    assert!(!same_direction_side(&base_left, &local_opposite));
    assert!(!same_direction_side(&base_left, &local_below));
}
