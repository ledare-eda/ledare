//! The orders that the layout states as open_orders.py's `stated_orders`
//! gives them, each answer the Python's from a scratch run: of each
//! relation, with layers and without, between nodes, segments and
//! objects, and none of an order that names what the graph doesn't hold;
//! and those of them that a pass holds, as its `held_orders` gives them
//! (scratch/assembly/probe.py): completing or not, beside a completed
//! order of the same side or the other, its layers alike or not, its
//! label another, and of an order that differs from the statement's by its
//! name.

#[path = "request_testing.rs"]
mod request_testing;

use request_testing::{first, request};
use statements_rust_proto::ledare::{Ordered as OrderedMessage, Statement, ordered, statement};

use super::*;

fn order_text(o: &SpatialOrder) -> String {
    let direction = match o.direction.as_known() {
        Some(Direction::LEFT_TO_RIGHT) => "left_to_right",
        Some(Direction::BOTTOM_TO_TOP) => "bottom_to_top",
        Some(Direction::TOP_TO_BOTTOM) => "top_to_bottom",
        _ => "",
    };
    let own = if o.own { "True" } else { "False" };
    format!(
        "{direction} {} [{}] {} {own} [{}]",
        o.items.join(","),
        o.name,
        o.layers.join(","),
        o.label
    )
}

#[test]
fn the_orders_that_the_layout_states_join_the_graphs() {
    let mut m = first("sky130A");
    for (first, second, relation, layers) in [
        ("pa", "w", ordered::Relation::LEFT_OF, &[][..]),
        ("w", "R1.a", ordered::Relation::RIGHT_OF, &["m2"][..]),
        ("v", "row.upper", ordered::Relation::BELOW, &[][..]),
        ("u", "pb", ordered::Relation::ABOVE, &["m1", "m2"][..]),
        ("pa", "nothing", ordered::Relation::BELOW, &[][..]),
    ] {
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(OrderedMessage {
                first: first.into(),
                second: second.into(),
                relation: buffa::EnumValue::from(relation),
                layers: layers.iter().map(|l| l.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let req = request(&m);
    let objects = req.objects.clone().unwrap_or_default();
    let (graph, used) = stated_orders(&req, &req.graph, &objects);
    let orders: Vec<String> = graph.orders.iter().map(order_text).collect();
    assert_eq!(orders.join("\n"), EXPECTED_ORDERS);
    let used: Vec<String> = used.iter().map(|u| u.to_string()).collect();
    assert_eq!(used.join("\n"), EXPECTED_USED);
    // None stated: the graph as it was.
    let req = request(&first("sky130A"));
    let objects = req.objects.clone().unwrap_or_default();
    let (graph, used) = stated_orders(&req, &req.graph, &objects);
    assert_eq!((graph, used.len()), (req.graph.clone(), 0));
}

/// A graph's order towards `direction` of `items`, on `layers`.
fn spatial_order(
    direction: Direction,
    items: [&str; 2],
    layers: &[&str],
    own: bool,
    label: &str,
    name: &str,
) -> SpatialOrder {
    SpatialOrder {
        direction: EnumValue::from(direction),
        items: items.iter().map(|i| i.to_string()).collect(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        own,
        label: label.into(),
        name: name.into(),
        ..Default::default()
    }
}

#[test]
fn a_pass_holds_the_stated_orders_that_a_completed_order_holds() {
    use Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT, TOP_TO_BOTTOM};
    let mut m = first("sky130A");
    for (first, second, relation, layers) in [
        ("v", "u", ordered::Relation::LEFT_OF, &[][..]),
        ("w", "v", ordered::Relation::BELOW, &["m2"][..]),
    ] {
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(OrderedMessage {
                first: first.into(),
                second: second.into(),
                relation: buffa::EnumValue::from(relation),
                layers: layers.iter().map(|l| l.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    let req = request(&m);
    let cases: [Vec<SpatialOrder>; 6] = [
        vec![spatial_order(LEFT_TO_RIGHT, ["v", "u"], &[], false, "", "")],
        vec![
            spatial_order(LEFT_TO_RIGHT, ["v", "u"], &[], false, "", ""),
            spatial_order(LEFT_TO_RIGHT, ["u", "v"], &[], true, "", ""),
        ],
        vec![
            spatial_order(LEFT_TO_RIGHT, ["v", "u"], &[], false, "x", ""),
            spatial_order(BOTTOM_TO_TOP, ["v", "w"], &["m2"], true, "", ""),
        ],
        vec![
            spatial_order(BOTTOM_TO_TOP, ["w", "v"], &["m2"], false, "", ""),
            spatial_order(TOP_TO_BOTTOM, ["v", "w"], &["m2"], true, "", ""),
        ],
        vec![
            spatial_order(BOTTOM_TO_TOP, ["w", "v"], &["m2"], false, "", ""),
            spatial_order(TOP_TO_BOTTOM, ["v", "w"], &["m1"], true, "", ""),
        ],
        vec![spatial_order(
            LEFT_TO_RIGHT,
            ["v", "u"],
            &[],
            false,
            "",
            "n",
        )],
    ];
    let mut lines = Vec::new();
    for orders in cases {
        let graph = Graph {
            orders: orders.clone(),
            ..req.graph.clone()
        };
        for completing in [true, false] {
            let found = held_orders(&req, &graph, completing);
            let completing = if completing { "True" } else { "False" };
            lines.push(format!("-- {} {completing}", orders.len()));
            lines.extend(found.iter().map(order_text));
        }
    }
    assert_eq!(lines.join("\n"), EXPECTED_HELD);
}

// The Python's answers.
const EXPECTED_ORDERS: &str = "top_to_bottom row.upper,w,row.lower []  False []\nleft_to_right pa,w []  False []\nleft_to_right R1.a,w [] m2 False []\nbottom_to_top v,row.upper []  False []\nbottom_to_top pb,u [] m1,m2 False []";
const EXPECTED_USED: &str = "order('pa', 'w', 'left of')\norder('w', 'R1.a', 'right of', layers=('m2',))\norder('v', 'row.upper', 'below')\norder('u', 'pb', 'above', layers=('m1', 'm2'))";
const EXPECTED_HELD: &str = "-- 1 True
left_to_right v,u []  False []
-- 1 False
-- 2 True
left_to_right v,u []  False []
-- 2 False
-- 2 True
left_to_right v,u []  False [x]
-- 2 False
-- 2 True
bottom_to_top w,v [] m2 False []
-- 2 False
bottom_to_top w,v [] m2 False []
-- 2 True
bottom_to_top w,v [] m2 False []
-- 2 False
-- 1 True
-- 1 False";
