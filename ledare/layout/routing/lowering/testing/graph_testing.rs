// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A graph's messages for the tests of spacings and widths: the pins,
//! junctions and vias, the segments, and the case that both test on (two
//! pins of nets a and b, a junction of a on m2, a via of a from m1 to m3 at
//! pin pa, a junction of b on m3, and segments on m2, m1 and m3).

use std::collections::HashMap;

use buffa::MessageField;
use exact::Ordered;
use geometry::Rect;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Graph, Junction, Landing, Node, Pin, Segment, Via};
use shapes::Shape;

pub fn pin(name: &str, source: &str) -> Node {
    Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: source.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub fn junction(name: &str, layer: &str) -> Node {
    Node {
        kind: Some(Kind::Junction(Box::new(Junction {
            name: name.into(),
            layer: layer.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

pub fn via(name: &str, bottom: &str, top: &str, at: Option<&str>, on: Option<(&str, &str)>) -> Via {
    Via {
        name: name.into(),
        bottom: bottom.into(),
        top: top.into(),
        at: at.map(String::from),
        on: match on {
            Some((first, second)) => MessageField::some(Landing {
                first: first.into(),
                second: second.into(),
                ..Default::default()
            }),
            None => MessageField::none(),
        },
        ..Default::default()
    }
}

pub fn via_node(via: Via) -> Node {
    Node {
        kind: Some(Kind::Via(Box::new(via))),
        ..Default::default()
    }
}

pub fn segment(name: &str, layer: &str, start: &str, end: &str, width: i64) -> Segment {
    Segment {
        name: name.into(),
        layer: layer.into(),
        start: start.into(),
        end: end.into(),
        width,
        ..Default::default()
    }
}

/// The case's graph, of nothing but its nodes and segments.
pub fn graph() -> Graph {
    Graph {
        nodes: vec![
            pin("pa", "a"),
            pin("pb", "b"),
            junction("j", "m2"),
            via_node(via("v", "m1", "m3", Some("pa"), None)),
            junction("k", "m3"),
        ],
        segments: vec![
            segment("s0", "m2", "pa", "j", 0),
            segment("s1", "m1", "pb", "k", 0),
            segment("s2", "m3", "pb", "k", 0),
        ],
        ..Default::default()
    }
}

/// Each node's net.
pub fn nets() -> HashMap<String, String> {
    [("pa", "a"), ("pb", "b"), ("j", "a"), ("v", "a"), ("k", "b")]
        .into_iter()
        .map(|(n, net)| (n.to_string(), net.to_string()))
        .collect()
}

/// The case's pins and what is drawn before it.
pub fn pins_and_drawn() -> (Ordered<String, Shape>, Vec<Shape>) {
    let mut pins = Ordered::new();
    pins.insert(
        "pa".to_string(),
        Shape::new("m1", Rect::new(0, 0, 100, 100), "a"),
    );
    (pins, vec![Shape::new("m4", Rect::new(0, 0, 10, 10), "d")])
}

pub fn tech(name: &str) -> tech::Tech {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("an rlocation path");
    let file = runfiles.rlocation(&path).expect("the descriptor");
    let bytes = std::fs::read(file).expect("read");
    tech::Tech::new(pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("decodes"))
        .expect("rules")
}
