//! Tests of what an expansion must never give, on graphs written by hand.

use buffa::MessageField;
use expansion_rust_proto::ledare::stick::{Expanded, Origin};
use graph_rust_proto::ledare::routing::{Graph, NativeAccess, Node, Pin, Segment, Via, node};

use super::{describe, problems};

fn pin(name: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_string(),
            source: name.to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via(name: &str) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_string(),
            bottom: "m1".to_string(),
            top: "m2".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn origin(name: &str) -> Origin {
    Origin {
        name: name.to_string(),
        what: "it".to_string(),
        ..Default::default()
    }
}

fn expanded(graph: Graph, provenance: &[&str]) -> Expanded {
    Expanded {
        graph: MessageField::some(graph),
        provenance: provenance.iter().map(|n| origin(n)).collect(),
        ..Default::default()
    }
}

fn graph() -> Graph {
    Graph {
        nodes: vec![pin("p"), via("v")],
        segments: vec![Segment {
            name: "s".to_string(),
            start: "p".to_string(),
            end: "v".to_string(),
            ..Default::default()
        }],
        accesses: vec![NativeAccess {
            name: "a".to_string(),
            pin: "p".to_string(),
            landing: "v".to_string(),
            envelope: vec!["v".to_string()],
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_closed_graph_with_every_names_provenance_has_none() {
    assert!(problems(&expanded(graph(), &["p", "v", "s", "a"])).is_empty());
}

#[test]
fn a_dangling_name_a_shared_one_and_a_missing_provenance_are_problems() {
    let mut g = graph();
    g.segments[0].end = "w".to_string();
    g.accesses[0].name = "s".to_string();
    let found = problems(&expanded(g, &["p", "v", "s", "x"]));
    assert_eq!(
        found,
        [
            "s names \"w\", which no node is",
            "\"s\" names two things",
            "the provenance names \"x\", which the graph doesn't",
        ]
    );
    let missing = problems(&expanded(graph(), &["p", "v", "s", "s"]));
    assert_eq!(
        missing,
        ["\"a\" has no provenance", "\"s\" has two provenances"]
    );
}

#[test]
fn the_text_gives_each_ranges_place_as_a_line_and_column() {
    let mut found = expanded(graph(), &["p", "v", "s", "a"]);
    found.provenance[0].start = 4;
    let text = describe(&found, "f.stk", "ab\ncd\n");
    assert!(text.contains("  p: f.stk:2:2: it\n"), "{text}");
    assert!(!text.contains("problem"), "{text}");
}
