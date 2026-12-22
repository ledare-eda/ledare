// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The nets of the graph's components.

use crate::testing::request_testing::{first, request};
use crate::testing::{graph, request_testing, tech};

#[test]
fn pending_sites_supply_nets_for_netless_base_components_alone() {
    use request_testing::graph::node::Kind as NodeKind;
    use request_testing::graph::segment::Direction as SegDir;
    use request_testing::graph::{Alternative, Junction, Landing, Node, Segment, Site, Via};

    let run_nodes = || {
        vec![
            Node {
                kind: Some(NodeKind::Junction(Box::new(Junction {
                    name: "jl".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(NodeKind::Junction(Box::new(Junction {
                    name: "jr".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ]
    };
    let run_seg = || Segment {
        name: "run".into(),
        layer: "m2".into(),
        start: "jl".into(),
        end: "jr".into(),
        direction: SegDir::RIGHT.into(),
        ..Default::default()
    };
    let alt_on_pin = |name: &str, pin: &str| Alternative {
        name: name.into(),
        nodes: vec![Node {
            kind: Some(NodeKind::Via(Box::new(Via {
                name: format!("s.{name}.v"),
                bottom: "m1".into(),
                top: "m2".into(),
                on: buffa::MessageField::some(Landing {
                    first: "jl".into(),
                    second: "jr".into(),
                    layer: "m2".into(),
                    ..Default::default()
                }),
                ..Default::default()
            }))),
            ..Default::default()
        }],
        segments: vec![Segment {
            name: format!("s.{name}.e"),
            layer: "m1".into(),
            start: pin.into(),
            end: format!("s.{name}.v"),
            direction: SegDir::UP.into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    // A netless free-end run `['jl', 'jr']` takes net `x` from the pending
    // site's `Via.on` connecting it to pin `pa` (on net `x`), while an
    // unrelated netless orphan is still refused.
    let mut m = first("sky130A");
    graph(&mut m).nodes.extend(run_nodes());
    graph(&mut m).segments.push(run_seg());
    graph(&mut m).sites.push(Site {
        name: "s".into(),
        alternatives: vec![alt_on_pin("a", "pa")],
        ..Default::default()
    });
    let r = request(&m);
    let checked = crate::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .expect("pending site supplies net x");
    assert_eq!(checked.nets.get("jl").map(String::as_str), Some("x"));
    assert_eq!(checked.nets.get("jr").map(String::as_str), Some("x"));

    // A genuinely disconnected junction alongside a pending site still fails.
    let mut orphan = m.clone();
    graph(&mut orphan).nodes.push(Node {
        kind: Some(NodeKind::Junction(Box::new(Junction {
            name: "orphan".into(),
            layer: "m2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    let r = request(&orphan);
    let err = crate::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .unwrap_err();
    assert_eq!(
        format!("{err:?}"),
        "Layout(\"['orphan']: graph component needs terminals on exactly one named net, or none and exports on one, got []\")"
    );

    // Two alternatives disagreeing on the net of a netless base component
    // refuse with both nets reported.
    let mut disagree = first("sky130A");
    disagree.pins[1].shape.get_or_insert_default().net = "y".into();
    graph(&mut disagree).segments.clear();
    graph(&mut disagree)
        .nodes
        .retain(|n| matches!(&n.kind, Some(NodeKind::Pin(_))));
    graph(&mut disagree).nodes.extend(run_nodes());
    graph(&mut disagree).segments.push(run_seg());
    graph(&mut disagree).sites.push(Site {
        name: "s".into(),
        alternatives: vec![alt_on_pin("a", "pa"), alt_on_pin("b", "pb")],
        ..Default::default()
    });
    let r = request(&disagree);
    let err = crate::checked(
        &r,
        &r.graph,
        &r.pins,
        r.objects.as_ref().expect("objects"),
        &tech("sky130A"),
    )
    .unwrap_err();
    assert_eq!(
        format!("{err:?}"),
        "Layout(\"['jl', 'jr']: graph component needs terminals on exactly one named net, or none and exports on one, got ['x', 'y']\")"
    );
}
