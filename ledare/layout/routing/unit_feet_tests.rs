// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::EnumValue;
use graph_rust_proto::ledare::routing::{Junction, Pin, Segment, SpatialOrder};

use super::*;

const METALS: &[&str] = &["m1", "m2", "m3", "m4"];

fn metals() -> Vec<String> {
    METALS.iter().map(|m| m.to_string()).collect()
}

fn pin(name: &str, source: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: source.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via(name: &str, bottom: &str, top: &str, at: Option<&str>) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_string(),
            bottom: bottom.to_string(),
            top: top.to_string(),
            at: at.map(String::from),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn junction(name: &str) -> Node {
    Node {
        kind: Some(node::Kind::Junction(Box::new(Junction {
            name: name.to_string(),
            layer: "m3".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn segment(name: &str, start: &str, end: &str) -> Segment {
    Segment {
        name: name.to_string(),
        layer: "m3".to_string(),
        start: start.to_string(),
        end: end.to_string(),
        ..Default::default()
    }
}

fn order(name: &str, items: &[&str], layers: &[&str], own: bool) -> SpatialOrder {
    SpatialOrder {
        name: name.to_string(),
        direction: EnumValue::from(Direction::TOP_TO_BOTTOM),
        items: items.iter().map(|i| i.to_string()).collect(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        own,
        ..Default::default()
    }
}

/// Of the row `upper`, its legs down, the foot of its unit's pin `foot`,
/// on m3.
fn feet(source: &str) -> Option<Foot> {
    (source == "upper.C1.b.0").then(|| Foot {
        row: "upper".to_string(),
        down: true,
        layer: "m3".to_string(),
    })
}

/// A stub from the foot to a via onto m4, with the orders `orders`.
fn stub_graph(orders: Vec<SpatialOrder>) -> Graph {
    Graph {
        nodes: vec![
            pin("foot", "upper.C1.b.0"),
            via("landing", "m3", "m4", None),
        ],
        segments: vec![segment("stub", "foot", "landing")],
        orders,
        ..Default::default()
    }
}

#[test]
fn a_stub_whose_via_an_order_holds_below_the_bound_passes() {
    let graph = stub_graph(vec![order("held", &["row.upper", "landing"], &[], false)]);
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn an_order_on_the_plates_metal_alone_holds_it() {
    let graph = stub_graph(vec![order(
        "held",
        &["row.upper", "landing"],
        &["m3"],
        false,
    )]);
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn a_stub_with_no_order_is_refused_naming_the_order_to_state() {
    let found = check(&stub_graph(Vec::new()), &metals(), feet);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].stub, "stub");
    assert!(
        found[0]
            .message
            .contains("no order names the row's bound, `row.upper`"),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("state `above(bound(\"upper\"), landing)`"),
        "{}",
        found[0].message
    );
}

#[test]
fn an_own_a_reversed_and_an_other_layers_order_hold_nothing() {
    for (orders, why) in [
        (
            vec![order("o", &["row.upper", "landing"], &[], true)],
            "own = True",
        ),
        (
            vec![order("o", &["landing", "row.upper"], &[], false)],
            "puts `landing` above the bound",
        ),
        (
            vec![order("o", &["row.upper", "landing"], &["m4"], false)],
            "on m4 alone, not on m3",
        ),
        (
            vec![order("o", &["row.upper", "shield", "landing"], &[], false)],
            "puts `shield` between the bound and `landing`",
        ),
    ] {
        let found = check(&stub_graph(orders), &metals(), feet);
        assert_eq!(found.len(), 1, "{why}");
        assert!(found[0].message.contains(why), "{}", found[0].message);
    }
}

#[test]
fn a_segment_that_ends_at_the_via_holds_it_too() {
    let mut graph = stub_graph(vec![order("held", &["row.upper", "track"], &[], false)]);
    graph.nodes.push(via("drop", "m2", "m4", None));
    graph.segments.push(segment("track", "landing", "drop"));
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn a_stub_to_a_point_holds_each_via_there_whose_stack_takes_the_plates_metal() {
    let graph = Graph {
        nodes: vec![
            pin("foot", "upper.C1.b.0"),
            junction("point"),
            via("up", "m3", "m4", Some("point")),
            via("over", "m2", "m4", Some("point")),
            via("above", "m4", "m4", Some("point")),
        ],
        segments: vec![segment("stub", "foot", "point")],
        orders: vec![order("held", &["row.upper", "up"], &[], false)],
        ..Default::default()
    };
    // `up` is held; `over` stands on m3 within its stack and isn't; `above`
    // has no pad on m3.
    let found = check(&graph, &metals(), feet);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .message
            .contains("to the via `over`, at the junction `point`")
    );
}

#[test]
fn a_stub_to_a_point_where_no_via_stands_is_refused() {
    let graph = Graph {
        nodes: vec![pin("foot", "upper.C1.b.0"), junction("point")],
        segments: vec![segment("stub", "foot", "point")],
        ..Default::default()
    };
    let found = check(&graph, &metals(), feet);
    assert_eq!(found.len(), 1);
    assert!(
        found[0].message.starts_with(
            "the segment `stub` leaves `foot`, the foot of a unit of `upper`, to the junction \
             `point`, where no via stands with a pad on m3"
        ),
        "{}",
        found[0].message
    );
}

#[test]
fn a_pin_that_is_no_foot_is_not_read() {
    let graph = Graph {
        nodes: vec![pin("pad", "upper.C1.a.0"), junction("point")],
        segments: vec![segment("run", "pad", "point")],
        ..Default::default()
    };
    assert_eq!(check(&graph, &metals(), feet), Vec::new());
}

#[test]
fn legs_up_hold_the_via_above_the_bound() {
    let up = |source: &str| {
        (source == "upper.C1.b.0").then(|| Foot {
            row: "upper".to_string(),
            down: false,
            layer: "m3".to_string(),
        })
    };
    let held = stub_graph(vec![order("held", &["landing", "row.upper"], &[], false)]);
    assert_eq!(check(&held, &metals(), up), Vec::new());
    let reversed = stub_graph(vec![order("o", &["row.upper", "landing"], &[], false)]);
    let found = check(&reversed, &metals(), up);
    assert_eq!(found.len(), 1);
    assert!(
        found[0]
            .message
            .contains("puts `landing` below the bound, where the row's legs leave it up"),
        "{}",
        found[0].message
    );
    assert!(
        found[0]
            .message
            .contains("state `above(landing, bound(\"upper\"))`")
    );
}
