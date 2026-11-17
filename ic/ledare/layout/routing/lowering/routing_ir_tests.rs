//! The routing IR's methods, held to recorded answers that their originals
//! in graph.py, orders.py and transforms.py give too, so that an answer
//! that moves parts a copy from its original: a segment's horizontality by
//! each direction; an order's axis, edges and label by each direction, of
//! no item, one and three, with and without a name and a label; each side
//! under each transform; and two orders the same as orders.py's
//! `SpatialOrder` compares them, by each field but the label; and a
//! within's name in the reasons, with a label and without.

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

fn list(items: &[&str]) -> String {
    let items: Vec<String> = items.iter().map(|i| format!("'{i}'")).collect();
    format!("[{}]", items.join(", "))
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
    let mut lines = Vec::new();
    for (towards, word) in [
        (Towards::LEFT_TO_RIGHT, "left_to_right"),
        (Towards::BOTTOM_TO_TOP, "bottom_to_top"),
        (Towards::TOP_TO_BOTTOM, "top_to_bottom"),
    ] {
        for items in [&[][..], &["a"][..], &["a", "b", "c"][..]] {
            for (name, label) in [("", ""), ("n", ""), ("n", "lab"), ("", "lab")] {
                let o = SpatialOrder {
                    direction: EnumValue::from(towards),
                    items: items.iter().map(|i| i.to_string()).collect(),
                    name: name.into(),
                    label: label.into(),
                    ..Default::default()
                };
                let found: Vec<String> = edges(&o)
                    .iter()
                    .map(|(a, b)| format!("('{a}', '{b}')"))
                    .collect();
                lines.push(format!(
                    "{word} {} '{name}' '{label}': {} [{}] {}",
                    list(items),
                    axis(&o),
                    found.join(", "),
                    labelled(&o, 7)
                ));
            }
        }
    }
    check(&lines, ORDERS);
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

/// What an order's `axis`, `edges` and `labelled` give on these cases,
/// recorded.
const ORDERS: &str = r#"left_to_right [] '' '': x [] orders[7]
left_to_right [] 'n' '': x [] order n
left_to_right [] 'n' 'lab': x [] lab
left_to_right [] '' 'lab': x [] lab
left_to_right ['a'] '' '': x [] orders[7]
left_to_right ['a'] 'n' '': x [] order n
left_to_right ['a'] 'n' 'lab': x [] lab
left_to_right ['a'] '' 'lab': x [] lab
left_to_right ['a', 'b', 'c'] '' '': x [('a', 'b'), ('b', 'c')] orders[7]
left_to_right ['a', 'b', 'c'] 'n' '': x [('a', 'b'), ('b', 'c')] order n
left_to_right ['a', 'b', 'c'] 'n' 'lab': x [('a', 'b'), ('b', 'c')] lab
left_to_right ['a', 'b', 'c'] '' 'lab': x [('a', 'b'), ('b', 'c')] lab
bottom_to_top [] '' '': y [] orders[7]
bottom_to_top [] 'n' '': y [] order n
bottom_to_top [] 'n' 'lab': y [] lab
bottom_to_top [] '' 'lab': y [] lab
bottom_to_top ['a'] '' '': y [] orders[7]
bottom_to_top ['a'] 'n' '': y [] order n
bottom_to_top ['a'] 'n' 'lab': y [] lab
bottom_to_top ['a'] '' 'lab': y [] lab
bottom_to_top ['a', 'b', 'c'] '' '': y [('a', 'b'), ('b', 'c')] orders[7]
bottom_to_top ['a', 'b', 'c'] 'n' '': y [('a', 'b'), ('b', 'c')] order n
bottom_to_top ['a', 'b', 'c'] 'n' 'lab': y [('a', 'b'), ('b', 'c')] lab
bottom_to_top ['a', 'b', 'c'] '' 'lab': y [('a', 'b'), ('b', 'c')] lab
top_to_bottom [] '' '': y [] orders[7]
top_to_bottom [] 'n' '': y [] order n
top_to_bottom [] 'n' 'lab': y [] lab
top_to_bottom [] '' 'lab': y [] lab
top_to_bottom ['a'] '' '': y [] orders[7]
top_to_bottom ['a'] 'n' '': y [] order n
top_to_bottom ['a'] 'n' 'lab': y [] lab
top_to_bottom ['a'] '' 'lab': y [] lab
top_to_bottom ['a', 'b', 'c'] '' '': y [('c', 'b'), ('b', 'a')] orders[7]
top_to_bottom ['a', 'b', 'c'] 'n' '': y [('c', 'b'), ('b', 'a')] order n
top_to_bottom ['a', 'b', 'c'] 'n' 'lab': y [('c', 'b'), ('b', 'a')] lab
top_to_bottom ['a', 'b', 'c'] '' 'lab': y [('c', 'b'), ('b', 'a')] lab"#;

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
