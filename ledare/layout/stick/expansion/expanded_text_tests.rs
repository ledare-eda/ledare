// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of what an expansion must never give, and of its text, on graphs
//! written by hand.

use buffa::{EnumValue, MessageField};
use expansion_rust_proto::ledare::stick::{Caller, Expanded, Origin};
use graph_rust_proto::ledare::routing::within::End;
use graph_rust_proto::ledare::routing::{
    Graph, Junction, NativeAccess, Node, Pin, Segment, Via, Within, node,
};

use statements_rust_proto::ledare::{Statement, statement};

use super::{describe, problems, statement_text};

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
fn a_rows_objects_provenance_with_its_row_needs_no_name_of_the_graph() {
    // The bound of a row that nothing of the graph names: traced with its
    // row, as the expansion traces every object of the placed rows; without
    // its row, a stray; and with its row twice, two provenances.
    let mut found = expanded(graph(), &["p", "v", "s", "a", "row.m1"]);
    found.provenance[4].row = "m1".to_string();
    assert_eq!(problems(&found), Vec::<String>::new());
    found.provenance[4].row.clear();
    assert_eq!(
        problems(&found),
        ["the provenance names \"row.m1\", which the graph doesn't"]
    );
    found.provenance[4].row = "m1".to_string();
    found.provenance.push(found.provenance[4].clone());
    assert_eq!(problems(&found), ["\"row.m1\" has two provenances"]);
}

#[test]
fn the_text_gives_each_ranges_place_as_a_line_and_column() {
    let mut found = expanded(graph(), &["p", "v", "s", "a"]);
    found.provenance[0].start = 4;
    let text = describe(&found, "f.stk", "ab\ncd\n");
    assert!(text.contains("  p: f.stk:2:2: it\n"), "{text}");
    assert!(!text.contains("problem"), "{text}");
}

#[test]
fn the_text_gives_each_caller_after_its_place_the_innermost_first() {
    let mut found = expanded(graph(), &["p", "v", "s", "a"]);
    found.provenance[0].start = 4;
    found.provenance[0].callers = vec![
        Caller {
            start: 7,
            end: 9,
            ..Default::default()
        },
        Caller {
            start: 1,
            end: 2,
            ..Default::default()
        },
    ];
    let text = describe(&found, "f.stk.star", "ab\ncd\nef()\n");
    assert!(
        text.contains(
            "  p: f.stk.star:2:2: it\n    called at f.stk.star:3:2\n    called at f.stk.star:1:2\n  v: "
        ),
        "{text}"
    );
}

#[test]
fn a_place_without_callers_is_one_line() {
    let text = describe(&expanded(graph(), &["p", "v", "s", "a"]), "f.stk", "");
    assert!(!text.contains("called at"), "{text}");
    assert!(
        text.ends_with(
            "  p: f.stk:1:1: it\n  v: f.stk:1:1: it\n  s: f.stk:1:1: it\n  a: f.stk:1:1: it\n"
        ),
        "{text}"
    );
}

fn within(name: &str, item: &str, object: &str) -> Within {
    Within {
        name: name.to_string(),
        item: item.to_string(),
        object: object.to_string(),
        end: EnumValue::from(End::RIGHT),
        layers: vec!["m1".to_string()],
        label: "right_end(r)".to_string(),
        ..Default::default()
    }
}

#[test]
fn a_within_of_a_via_in_an_object_with_provenance_has_none() {
    let mut g = graph();
    g.withins.push(within("w", "v", "native.r.rail"));
    let found = expanded(g, &["p", "v", "s", "a", "w", "native.r.rail"]);
    assert!(problems(&found).is_empty(), "{:?}", problems(&found));
    let text = describe(&found, "f.stk", "");
    assert!(
        text.contains(
            "  w: v within native.r.rail, at its right end on m1, labelled right_end(r)\n"
        ),
        "{text}"
    );
}

#[test]
fn a_within_by_its_points_says_so() {
    // A within of the segment s by its points, which holds no end and no
    // layer: the text says what it holds, as it writes out each field; the
    // case above, of the via's shapes, says nothing of points.
    let mut g = graph();
    g.withins.push(Within {
        end: EnumValue::from(End::NEITHER),
        layers: Vec::new(),
        label: "column(s)".to_string(),
        points: true,
        ..within("w", "s", "native.r.rail")
    });
    let found = expanded(g, &["p", "v", "s", "a", "w", "native.r.rail"]);
    let text = describe(&found, "f.stk", "");
    assert!(
        text.contains("  w: s within native.r.rail, by its points, labelled column(s)\n"),
        "{text}"
    );
}

#[test]
fn a_within_without_a_name_of_no_via_or_of_no_object_is_a_problem() {
    let mut g = graph();
    g.withins.push(within("", "v", "native.r.rail"));
    g.withins.push(within("w", "p", "native.r.rail"));
    g.withins.push(within("x", "s", "native.q.rail"));
    let found = problems(&expanded(
        g,
        &["p", "v", "s", "a", "", "w", "x", "native.r.rail"],
    ));
    assert_eq!(
        found,
        [
            "a within of \"v\" has no name",
            "w: p is no via or segment of the graph, which a within holds",
            "x names \"native.q.rail\", which no object is",
        ]
    );
}

#[test]
fn a_within_holds_a_junction_by_its_point_alone_and_no_pin() {
    // A junction has a point, which a within by its points holds, and no
    // shapes of its own, which a within of the item's shapes would hold.
    let mut g = graph();
    g.nodes.push(Node {
        kind: Some(node::Kind::Junction(Box::new(Junction {
            name: "j".to_string(),
            layer: "m1".to_string(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.withins.push(Within {
        end: EnumValue::from(End::NEITHER),
        layers: Vec::new(),
        points: true,
        ..within("w", "j", "native.r.rail")
    });
    g.withins.push(within("x", "j", "native.r.rail"));
    // A pin by its points: its point stands on its terminal, which no
    // client holds.
    g.withins.push(Within {
        end: EnumValue::from(End::NEITHER),
        layers: Vec::new(),
        points: true,
        ..within("y", "p", "native.r.rail")
    });
    let found = problems(&expanded(
        g,
        &["p", "v", "j", "s", "a", "w", "x", "y", "native.r.rail"],
    ));
    assert_eq!(
        found,
        [
            "x: j is a junction, which only a within by its points holds",
            "y: p is no via, junction or segment of the graph, which a within by its points \
             holds",
        ]
    );
}

#[test]
fn a_statement_of_matched_devices_least_enclosures_reads_as_its_devices_and_why() {
    let statement = Statement {
        kind: Some(statement::Kind::NoMatchedEnclosures(Box::new(
            parameters_rust_proto::ledare::NoMatchedEnclosures {
                devices: vec!["M1".to_string(), "M2".to_string()],
                why: Some("the spec".to_string()),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    assert_eq!(
        statement_text(&statement),
        "no matched enclosures [M1, M2]: the spec"
    );
}

#[test]
fn an_order_and_a_pads_side_read_as_their_items_and_relation() {
    use statements_rust_proto::ledare::{Ordered, Sided, ordered};
    let ordered = Statement {
        kind: Some(statement::Kind::Ordered(Box::new(Ordered {
            first: "a".to_string(),
            second: "b".to_string(),
            relation: ordered::Relation::LEFT_OF.into(),
            layers: vec!["m2".to_string()],
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(statement_text(&ordered), "ordered a left of b on [m2]");
    let sided = |shape| Statement {
        kind: Some(statement::Kind::Sided(Box::new(Sided {
            via: "v".to_string(),
            other: "row.r".to_string(),
            relation: ordered::Relation::ABOVE.into(),
            layer: "m1".to_string(),
            shape,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(statement_text(&sided(None)), "sided v above row.r on m1");
    assert_eq!(
        statement_text(&sided(Some(2))),
        "sided v above row.r on m1, its shape 2"
    );
}
