// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! That graph_rust_proto decodes testdata/graph.txtpb, a graph of every kind
//! of node and record, which Python encoded in the build, and encodes it back
//! to the same bytes.

use buffa::Message;
use graph_rust_proto::ledare::routing::{
    Graph, boundary, correspondence, node, pin, same_metal, segment, spatial_order, within,
};

const GRAPH: &[u8] = include_bytes!(env!("GRAPH"));

fn graph() -> Graph {
    Graph::decode_from_slice(GRAPH).expect("the graph decodes")
}

#[test]
fn decodes_every_kind_of_node() {
    let graph = graph();
    let kinds: Vec<&str> = graph
        .nodes
        .iter()
        .map(|n| match &n.kind {
            Some(node::Kind::Pin(_)) => "pin",
            Some(node::Kind::Junction(_)) => "junction",
            Some(node::Kind::Via(_)) => "via",
            Some(node::Kind::Boundary(_)) => "boundary",
            None => "none",
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "pin", "pin", "pin", "junction", "junction", "via", "via", "via", "boundary",
            "boundary"
        ]
    );
    let Some(node::Kind::Pin(c)) = &graph.nodes[2].kind else {
        panic!("the third node is not a pin");
    };
    assert_eq!(c.native_area.as_known(), Some(pin::NativeArea::AUTO));
    let (Some(node::Kind::Junction(turn)), Some(node::Kind::Junction(far))) =
        (&graph.nodes[3].kind, &graph.nodes[4].kind)
    else {
        panic!("the fourth and fifth nodes are not junctions");
    };
    assert_eq!((turn.joint, turn.reaching), (true, false));
    assert_eq!((far.joint, far.reaching), (false, true));
    let Some(node::Kind::Via(w)) = &graph.nodes[6].kind else {
        panic!("the seventh node is not a via");
    };
    assert_eq!(w.at.as_deref(), Some("a"));
    let Some(node::Kind::Via(landing)) = &graph.nodes[7].kind else {
        panic!("the eighth node is not a via");
    };
    let on = landing.on.as_option().expect("the landing is on a track");
    assert_eq!((on.first.as_str(), on.second.as_str()), ("turn", "far"));
    let Some(node::Kind::Boundary(edge)) = &graph.nodes[8].kind else {
        panic!("the ninth node is not a boundary");
    };
    assert_eq!(edge.side.as_known(), Some(boundary::Side::TOP));
}

#[test]
fn decodes_the_records() {
    let graph = graph();
    assert_eq!(
        graph.segments[1].direction.as_known(),
        Some(segment::Direction::UP)
    );
    assert_eq!(graph.segments[1].width, 560);
    assert!(graph.segments[2].continues);
    let lifted = &graph.orders[1];
    assert_eq!(
        lifted.direction.as_known(),
        Some(spatial_order::Direction::BOTTOM_TO_TOP)
    );
    assert_eq!(lifted.label, "order.s3.s2");
    assert_eq!(
        graph.correspondences[1].transform.as_known(),
        Some(correspondence::Transform::HALF_TURN)
    );
    assert_eq!(graph.widths[0].nm, 4000);
    assert_eq!(
        graph.same_metals[1].coverage.as_known(),
        Some(same_metal::Coverage::EQUAL)
    );
    let flush = &graph.withins[1];
    assert_eq!(flush.end.as_known(), Some(within::End::RIGHT));
    assert_eq!(
        (
            flush.item.as_str(),
            flush.object.as_str(),
            flush.label.as_str()
        ),
        ("w", "native.a.rail", "flush(w)")
    );
    assert_eq!(graph.withins[2].layers, ["m1", "m2"]);
    // The last holds its item's points, the others its shapes.
    let points: Vec<bool> = graph.withins.iter().map(|w| w.points).collect();
    assert_eq!(points, [false, false, false, true]);
    let near = &graph.distances[0];
    assert_eq!(
        (near.first.as_str(), near.second.as_str(), near.most),
        ("v", "s2", 340)
    );
    // The second at 0 nm, its field left out, and labelled.
    let steps = &graph.distances[1];
    assert_eq!((steps.most, steps.label.as_str()), (0, "most_gap(a, b, 0)"));
    // The first two across x, their `across_y` left out; the third across
    // y, of a junction and a horizontal segment.
    let across: Vec<bool> = graph.distances.iter().map(|d| d.across_y).collect();
    assert_eq!(across, [false, false, true]);
    let level = &graph.distances[2];
    assert_eq!(
        (level.first.as_str(), level.second.as_str(), level.most),
        ("turn", "s1", 120)
    );
}

#[test]
fn encodes_the_same_bytes() {
    assert_eq!(graph().encode_to_vec(), GRAPH);
}
