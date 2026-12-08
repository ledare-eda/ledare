// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;

/// A place of no text.
fn nowhere() -> Place {
    Place {
        call: 0..0,
        callers: Vec::new(),
    }
}

/// A junction named `name` on m1.
fn junction(routing: &mut Routing, name: &str) -> Arc<Thing> {
    routing.make(
        name.to_string(),
        &nowhere(),
        String::new(),
        Kind::Junction {
            layer: "m1".to_string(),
            reaching: false,
            joint: false,
        },
    )
}

/// A segment named `name` on m1 from `start` right to `end`.
fn segment(routing: &mut Routing, name: &str, start: &Arc<Thing>, end: &Arc<Thing>) -> Arc<Thing> {
    routing.make(
        name.to_string(),
        &nowhere(),
        String::new(),
        Kind::Segment(Segment {
            layer: "m1".to_string(),
            start: start.clone(),
            end: end.clone(),
            way: Way::Right,
            width: 0,
            continues: false,
        }),
    )
}

/// The names of `things`.
fn names(things: &[Arc<Thing>]) -> Vec<&str> {
    things.iter().map(|t| t.name.as_str()).collect()
}

#[test]
fn a_transform_turns_the_ways_and_the_edges_that_it_reflects() {
    let ways = [Way::Right, Way::Left, Way::Up, Way::Down];
    let under = |kind| ways.map(|way| way.under(kind));
    assert_eq!(
        under(Transform::MirrorX),
        [Way::Left, Way::Right, Way::Up, Way::Down]
    );
    assert_eq!(
        under(Transform::MirrorY),
        [Way::Right, Way::Left, Way::Down, Way::Up]
    );
    assert_eq!(
        under(Transform::HalfTurn),
        [Way::Left, Way::Right, Way::Down, Way::Up]
    );
    let edges = [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right];
    assert_eq!(
        edges.map(|edge| edge.under(Transform::MirrorX)),
        [Edge::Top, Edge::Bottom, Edge::Right, Edge::Left]
    );
    assert_eq!(
        edges.map(|edge| edge.under(Transform::HalfTurn)),
        [Edge::Bottom, Edge::Top, Edge::Right, Edge::Left]
    );
    assert!(Transform::MirrorX.reflects(Axis::X) && !Transform::MirrorX.reflects(Axis::Y));
    assert!(Transform::HalfTurn.reflects(Axis::X) && Transform::HalfTurn.reflects(Axis::Y));
}

#[test]
fn contents_visit_each_thing_before_its_parts_and_a_shared_part_once() {
    let mut routing = Routing::default();
    let a = junction(&mut routing, "a");
    let b = junction(&mut routing, "b");
    let c = junction(&mut routing, "c");
    let first = segment(&mut routing, "first", &a, &b);
    let second = segment(&mut routing, "second", &b, &c);
    // As `Design`'s `contents` of a group of the two segments: each, then
    // its ends, `b` where the first holds it.
    assert_eq!(
        names(&contents(&[first.clone(), second.clone()])),
        ["first", "a", "b", "second", "c"]
    );
    assert_eq!(
        names(&contents(&[second, first])),
        ["second", "b", "c", "first", "a"]
    );
}

#[test]
fn a_traversal_of_things_nested_deep_takes_no_stack_of_rusts() {
    // A via at a via at a via ..., as deep as a script may make them.
    let mut routing = Routing::default();
    let mut at = junction(&mut routing, "foot");
    for i in 0..200_000 {
        at = routing.make(
            format!("v{i}"),
            &nowhere(),
            String::new(),
            Kind::Via(Via {
                bottom: "m1".to_string(),
                top: "m2".to_string(),
                at: Some(at),
                on: None,
                cuts: None,
            }),
        );
    }
    assert_eq!(contents(std::slice::from_ref(&at)).len(), 200_001);
    routing.write(std::slice::from_ref(&at));
    assert_eq!(routing.graph.nodes.len(), 200_001);
    assert_eq!(routing.nodes.len(), 200_001);
    // And dropping them: the last via holds the rest.
    drop(routing);
    drop(at);
}

#[test]
fn the_graph_holds_each_thing_once_where_it_is_first_written() {
    let mut routing = Routing::default();
    let a = junction(&mut routing, "a");
    let b = junction(&mut routing, "b");
    let wire = segment(&mut routing, "wire", &a, &b);
    routing.write(std::slice::from_ref(&b));
    routing.write(std::slice::from_ref(&wire));
    routing.write(std::slice::from_ref(&wire));
    let nodes: Vec<&str> = routing
        .graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Junction(j)) => Some(j.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(nodes, ["b", "a"]);
    assert_eq!(routing.graph.segments.len(), 1);
    let provenance: Vec<String> = routing.provenance().into_iter().map(|o| o.name).collect();
    assert_eq!(provenance, ["b", "a", "wire"]);
}
