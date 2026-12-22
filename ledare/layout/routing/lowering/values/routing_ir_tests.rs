// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The routing IR's methods, held to recorded answers that their originals
//! in graph.py, orders.py and transforms.py gave too, so that an answer
//! that moves parts a copy from its original: a segment's horizontality by
//! each direction; an order's axis, edges and label by each direction, of
//! no item, one and three, with and without a name and a label; each side
//! under each transform; and two orders the same as orders.py's
//! `SpatialOrder` compares them, by each field but the label; and a
//! within's and a distance's name in the reasons, with a label and
//! without.

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Towards;

use super::*;

/// `lines` against the recorded `expected`.
fn check(lines: &[String], expected: &str) {
    assert_eq!(lines.join("\n"), expected);
}

fn py_bool(b: bool) -> &'static str {
    if b { "True" } else { "False" }
}

#[test]
fn a_segment_is_horizontal_left_or_right() {
    let lines: Vec<String> = [
        (Direction::RIGHT, "right"),
        (Direction::LEFT, "left"),
        (Direction::UP, "up"),
        (Direction::DOWN, "down"),
    ]
    .iter()
    .map(|&(d, word)| {
        let s = Segment {
            direction: EnumValue::from(d),
            ..Default::default()
        };
        format!("{word} {}", py_bool(horizontal(&s)))
    })
    .collect();
    check(&lines, HORIZONTAL);
}

#[test]
fn orders_keep_axis_adjacent_edges_and_explicit_or_default_labels() {
    for (towards, expected_axis, expected_edges) in [
        (Towards::LEFT_TO_RIGHT, "x", [("a", "b"), ("b", "c")]),
        (Towards::BOTTOM_TO_TOP, "y", [("a", "b"), ("b", "c")]),
        (Towards::TOP_TO_BOTTOM, "y", [("c", "b"), ("b", "a")]),
    ] {
        // Three items have two adjacent edges, never the transitive a-c
        // edge. Top-to-bottom reverses the list before taking neighbours;
        // bottom-to-top does not, though both act on y.
        for items in [&[][..], &["a"][..], &["a", "b", "c"][..]] {
            for (name, label, expected_label) in [
                ("", "", "orders[7]"),
                ("n", "", "order n"),
                ("n", "lab", "lab"),
                ("", "lab", "lab"),
            ] {
                let o = SpatialOrder {
                    direction: EnumValue::from(towards),
                    items: items.iter().map(|i| i.to_string()).collect(),
                    name: name.into(),
                    label: label.into(),
                    ..Default::default()
                };
                assert_eq!(axis(&o), expected_axis);
                let expected: Vec<(String, String)> = if items.len() < 2 {
                    vec![]
                } else {
                    expected_edges
                        .iter()
                        .map(|(a, b)| (a.to_string(), b.to_string()))
                        .collect()
                };
                assert_eq!(edges(&o), expected);
                // Label wins over name, which wins over the indexed fallback.
                assert_eq!(labelled(&o, 7), expected_label);
            }
        }
    }
}

#[test]
fn each_side_is_where_each_transform_takes_it() {
    let name = |s: Side| match s {
        Side::TOP => "top",
        Side::BOTTOM => "bottom",
        Side::LEFT => "left",
        _ => "right",
    };
    let mut lines = Vec::new();
    for side in [Side::TOP, Side::BOTTOM, Side::LEFT, Side::RIGHT] {
        for (t, word) in [
            (Transform::MIRROR_X, "mirror_x"),
            (Transform::MIRROR_Y, "mirror_y"),
            (Transform::HALF_TURN, "half_turn"),
        ] {
            let found = transformed_side(side, t).expect("a side");
            lines.push(format!("{} {word}: {}", name(side), name(found)));
        }
    }
    check(&lines, TRANSFORMED_SIDE);
    assert_eq!(
        transformed_side(Side::TOP, Transform::TRANSFORM_UNSPECIFIED),
        None
    );
}

// ---------------------------------------------------------------------------
// The recorded answers.

/// What `horizontal` gives on these cases, recorded.
const HORIZONTAL: &str = r#"right True
left True
up False
down False"#;

/// What `transformed_side` gives on these cases, recorded.
const TRANSFORMED_SIDE: &str = r#"top mirror_x: top
top mirror_y: bottom
top half_turn: bottom
bottom mirror_x: bottom
bottom mirror_y: top
bottom half_turn: top
left mirror_x: right
left mirror_y: left
left half_turn: right
right mirror_x: left
right mirror_y: right
right half_turn: left"#;

#[test]
fn two_orders_are_the_same_by_each_field_but_the_label() {
    let order = SpatialOrder {
        direction: EnumValue::from(Towards::LEFT_TO_RIGHT),
        items: vec!["a".into(), "b".into()],
        name: "n".into(),
        layers: vec!["m1".into()],
        own: false,
        label: "l".into(),
        ..Default::default()
    };
    assert!(same_order(&order, &order.clone()));
    let relabelled = SpatialOrder {
        label: "another".into(),
        ..order.clone()
    };
    assert!(same_order(&order, &relabelled));
    let others = [
        SpatialOrder {
            direction: EnumValue::from(Towards::BOTTOM_TO_TOP),
            ..order.clone()
        },
        SpatialOrder {
            items: vec!["b".into(), "a".into()],
            ..order.clone()
        },
        SpatialOrder {
            name: "".into(),
            ..order.clone()
        },
        SpatialOrder {
            layers: vec![],
            ..order.clone()
        },
        SpatialOrder {
            own: true,
            ..order.clone()
        },
    ];
    for other in &others {
        assert!(!same_order(&order, other), "{other:?}");
        assert!(!same_order(other, &order), "{other:?}");
    }
}

#[test]
fn a_within_is_named_by_its_label_else_by_its_name() {
    // graph.py's `Within.label`: the client's label where it gives one,
    // else `within <name>`, so that one that always took the name, or the
    // label, empty or not, names one of the two wrongly.
    let within = |name: &str, label: &str| Within {
        name: name.into(),
        label: label.into(),
        ..Default::default()
    };
    assert_eq!(within_labelled(&within("c", "")), "within c");
    assert_eq!(
        within_labelled(&within("c", "c between left_end(r) and right_end(r)")),
        "c between left_end(r) and right_end(r)"
    );
}

#[test]
fn a_distance_is_named_by_its_label_else_by_its_name() {
    // graph.py's `Distance.label`, as a within's.
    let distance = |name: &str, label: &str| Distance {
        name: name.into(),
        label: label.into(),
        ..Default::default()
    };
    assert_eq!(distance_labelled(&distance("d", "")), "distance d");
    assert_eq!(
        distance_labelled(&distance("d", "max_centre_distance(a, b, 340)")),
        "max_centre_distance(a, b, 340)"
    );
    // Across y alike: its axis is in its rows' reasons, not in its name.
    for label in ["", "max_centre_distance(a, b, 340)"] {
        let mut across_y = distance("d", label);
        across_y.across_y = true;
        assert_eq!(
            distance_labelled(&across_y),
            distance_labelled(&distance("d", label))
        );
    }
}
