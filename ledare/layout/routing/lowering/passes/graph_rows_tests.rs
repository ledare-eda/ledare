// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The straight runs, the landings' tracks and the joined vias, on small
//! graphs whose expected values are recorded: runs chained by layer, width
//! and direction, a segment that runs left or down turned, a fork, a merge,
//! an aliased end and a segment from a point to itself; a cycle refused; a
//! track's ends along its run either way round, a track of one via, and a
//! landing that no run joins, a run that stands upright among them; and
//! the vias joined by a segment, by a track and by two landings on one
//! track.

use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::{Landing, Node, Pin};

use super::*;

fn segment(
    name: &str,
    layer: &str,
    start: &str,
    end: &str,
    direction: Direction,
    width: i64,
) -> Segment {
    Segment {
        name: name.into(),
        layer: layer.into(),
        start: start.into(),
        end: end.into(),
        direction: EnumValue::from(direction),
        width,
        ..Default::default()
    }
}

fn via(name: &str, bottom: &str, top: &str, on: Option<(&str, &str)>) -> Via {
    Via {
        name: name.into(),
        bottom: bottom.into(),
        top: top.into(),
        on: match on {
            Some((first, second)) => buffa::MessageField::some(Landing {
                first: first.into(),
                second: second.into(),
                ..Default::default()
            }),
            None => buffa::MessageField::none(),
        },
        ..Default::default()
    }
}

fn identity(names: &[&str]) -> Ordered<String, String> {
    let mut alias = Ordered::new();
    for n in names {
        alias.insert(n.to_string(), n.to_string());
    }
    alias
}

fn word(s: &Segment) -> &'static str {
    match s.direction.as_known() {
        Some(Direction::RIGHT) => "right",
        Some(Direction::LEFT) => "left",
        Some(Direction::UP) => "up",
        Some(Direction::DOWN) => "down",
        _ => "",
    }
}

type Run = Vec<(String, String, String, &'static str)>;

fn described(runs: &[Vec<Segment>]) -> Vec<Run> {
    runs.iter()
        .map(|run| {
            run.iter()
                .map(|s| (s.name.clone(), s.start.clone(), s.end.clone(), word(s)))
                .collect()
        })
        .collect()
}

fn expected(runs: &[&[(&str, &str, &str, &'static str)]]) -> Vec<Run> {
    runs.iter()
        .map(|run| {
            run.iter()
                .map(|(n, a, b, d)| (n.to_string(), a.to_string(), b.to_string(), *d))
                .collect()
        })
        .collect()
}

#[test]
fn runs_chain_one_layers_width_and_direction_end_to_end() {
    use Direction::{DOWN, LEFT, RIGHT, UP};
    let segments = [
        segment("s1", "m2", "a", "b", RIGHT, 0),
        segment("s2", "m2", "c", "b", LEFT, 0),
        segment("s3", "m2", "c", "d", RIGHT, 0),
        segment("s4", "m2", "d", "e", RIGHT, 500),
        segment("s5", "m3", "b", "f", UP, 0),
        segment("s6", "m3", "g", "f", DOWN, 0),
        segment("s7", "m2", "e", "j", RIGHT, 500),
        segment("s8", "m2", "e", "k", RIGHT, 500),
        segment("t1", "m4", "p", "vq", RIGHT, 0),
        segment("t2", "m4", "q", "r", RIGHT, 0),
        segment("t3", "m5", "q", "vq", RIGHT, 0),
        segment("x1", "m3", "h", "m", RIGHT, 0),
        segment("x2", "m3", "n", "m", RIGHT, 0),
        segment("x3", "m3", "m", "o", RIGHT, 0),
    ];
    let mut alias = identity(&[
        "a", "b", "c", "d", "e", "f", "g", "j", "k", "p", "q", "r", "h", "m", "n", "o",
    ]);
    alias.insert("vq".into(), "q".into());
    let runs = straight_runs(&segments, &alias).expect("runs");
    assert_eq!(
        described(&runs),
        expected(&[
            &[
                ("s1", "a", "b", "right"),
                ("s2", "b", "c", "right"),
                ("s3", "c", "d", "right"),
            ],
            &[("s4", "d", "e", "right")],
            &[("s5", "b", "f", "up"), ("s6", "f", "g", "up")],
            &[("s7", "e", "j", "right")],
            &[("s8", "e", "k", "right")],
            &[("t1", "p", "vq", "right"), ("t2", "q", "r", "right")],
            &[("t3", "q", "vq", "right")],
            &[("x1", "h", "m", "right")],
            &[("x2", "n", "m", "right")],
            &[("x3", "m", "o", "right")],
        ])
    );
}

#[test]
fn runs_in_a_cycle_are_refused() {
    let segments = [
        segment("c1", "m2", "a", "b", Direction::RIGHT, 0),
        segment("c2", "m2", "b", "a", Direction::RIGHT, 0),
        segment("s0", "m3", "a", "x", Direction::UP, 0),
    ];
    let alias = identity(&["a", "b", "x"]);
    assert_eq!(straight_runs(&segments, &alias), Err(RunCycle));
}

fn track_runs() -> (Vec<Vec<Segment>>, Ordered<String, String>) {
    let segments = [
        segment("w1", "m2", "va", "vb", Direction::RIGHT, 0),
        segment("w2", "m2", "vc", "vb", Direction::LEFT, 0),
    ];
    let alias = identity(&["va", "vb", "vc", "pa"]);
    let runs = straight_runs(&segments, &alias).expect("runs");
    (runs, alias)
}

/// A landing's name, its track's run's segments' and its ends.
type Named = (String, Option<Vec<String>>, (String, String));

#[test]
fn a_landings_track_is_its_run_its_ends_along_it() {
    let (runs, alias) = track_runs();
    assert_eq!(
        described(&runs),
        expected(&[&[("w1", "va", "vb", "right"), ("w2", "vb", "vc", "right")]])
    );
    let mut landings = Ordered::new();
    for v in [
        via("L1", "m2", "m3", Some(("va", "vc"))),
        via("L2", "m2", "m3", Some(("vc", "va"))),
        via("L3", "m2", "m3", Some(("vb", "vb"))),
    ] {
        landings.insert(v.name.clone(), v);
    }
    let found = tracks(&landings, &runs, &alias).expect("tracks");
    let named: Vec<Named> = found
        .iter()
        .map(|(n, t)| {
            (
                n.clone(),
                t.run
                    .as_ref()
                    .map(|r| r.iter().map(|s| s.name.clone()).collect()),
                t.ends.clone(),
            )
        })
        .collect();
    let run = Some(vec!["w1".to_string(), "w2".to_string()]);
    let ends = |a: &str, b: &str| (a.to_string(), b.to_string());
    assert_eq!(
        named,
        [
            ("L1".to_string(), run.clone(), ends("va", "vc")),
            ("L2".to_string(), run, ends("va", "vc")),
            ("L3".to_string(), None, ends("vb", "vb")),
        ]
    );
    // A landing on another layer than any run's, or between two points that
    // no run joins.
    for (landing, refused) in [
        (
            via("L4", "m3", "m4", Some(("va", "vb"))),
            "L4: lands on a track of m3 from va to vb, but no straight run of m3 joins them",
        ),
        (
            via("L5", "m2", "m3", Some(("va", "pa"))),
            "L5: lands on a track of m2 from va to pa, but no straight run of m2 joins them",
        ),
    ] {
        let mut landings = Ordered::new();
        landings.insert(landing.name.clone(), landing);
        assert_eq!(
            tracks(&landings, &runs, &alias).map(|_| ()),
            Err(refused.to_string())
        );
    }
    // A run that joins the landing's ends but stands upright.
    let segments = [
        segment("w1", "m2", "va", "vb", Direction::RIGHT, 0),
        segment("w2", "m2", "vc", "vb", Direction::LEFT, 0),
        segment("w5", "m2", "va", "vd", Direction::UP, 0),
    ];
    let alias = identity(&["va", "vb", "vc", "vd", "pa"]);
    let upright = straight_runs(&segments, &alias).expect("runs");
    let names: Vec<Vec<&str>> = upright
        .iter()
        .map(|r| r.iter().map(|s| s.name.as_str()).collect())
        .collect();
    assert_eq!(names, [vec!["w1", "w2"], vec!["w5"]]);
    let mut landings = Ordered::new();
    landings.insert("L6".to_string(), via("L6", "m2", "m3", Some(("va", "vd"))));
    assert_eq!(
        tracks(&landings, &upright, &alias).map(|_| ()),
        Err(
            "L6: lands on a track of m2 from va to vd, but no straight run of m2 joins them"
                .to_string()
        )
    );
}

fn node_of(kind: Kind) -> Node {
    Node {
        kind: Some(kind),
        ..Default::default()
    }
}

#[test]
fn vias_are_joined_by_a_segment_a_track_and_a_landing_beside_them() {
    let mut nodes = Ordered::new();
    for v in [
        via("va", "m1", "m3", None),
        via("vb", "m1", "m3", None),
        via("vc", "m1", "m3", None),
    ] {
        nodes.insert(v.name.clone(), node_of(Kind::Via(Box::new(v))));
    }
    nodes.insert(
        "pa".into(),
        node_of(Kind::Pin(Box::new(Pin {
            name: "pa".into(),
            source: "pa".into(),
            ..Default::default()
        }))),
    );
    let landings = [
        via("L1", "m2", "m3", Some(("va", "vc"))),
        via("L3", "m2", "m3", Some(("vb", "vb"))),
        via("L4", "m2", "m3", Some(("vc", "va"))),
    ];
    let mut on = Ordered::new();
    for v in landings {
        on.insert(v.name.clone(), v.clone());
        nodes.insert(v.name.clone(), node_of(Kind::Via(Box::new(v))));
    }
    let segments = [
        segment("w1", "m2", "va", "vb", Direction::RIGHT, 0),
        segment("w2", "m2", "vc", "vb", Direction::LEFT, 0),
        segment("w3", "m1", "pa", "va", Direction::RIGHT, 0),
        segment("w4", "m3", "va", "vb", Direction::RIGHT, 0),
    ];
    let names: Vec<&str> = nodes.iter().map(|(n, _)| n.as_str()).collect();
    let alias = identity(&names);
    let runs = straight_runs(&segments, &alias).expect("runs");
    let found = tracks(&on, &runs, &alias).expect("tracks");
    let joined: Vec<(Pair, Vec<String>)> = joined(&nodes, &segments, &found)
        .iter()
        .map(|(p, layers)| (p.clone(), layers.iter().cloned().collect()))
        .collect();
    let of = |a: &str, b: &str, layers: &[&str]| {
        (
            (a.to_string(), b.to_string()),
            layers.iter().map(|l| l.to_string()).collect::<Vec<_>>(),
        )
    };
    assert_eq!(
        joined,
        [
            of("va", "vb", &["m2", "m3"]),
            of("vb", "vc", &["m2"]),
            of("L1", "va", &["m2"]),
            of("L1", "vb", &["m2"]),
            of("L1", "vc", &["m2"]),
            of("L3", "vb", &["m2"]),
            of("L4", "va", &["m2"]),
            of("L4", "vb", &["m2"]),
            of("L4", "vc", &["m2"]),
            of("L1", "L4", &["m2"]),
        ]
    );
}

#[test]
fn a_graphs_joined_vias_are_read_as_a_lowering_reads_them() {
    // v and u at the pins pa and pb, joined by w, and L on their track: a
    // via at a pin by the pin's name, as `joined_of` reads them.
    let pin = |name: &str| {
        node_of(Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: name.into(),
            ..Default::default()
        })))
    };
    let at = |name: &str, at: &str| Via {
        at: Some(at.into()),
        ..via(name, "m1", "m2", None)
    };
    let mut graph = Graph {
        nodes: vec![
            pin("pa"),
            pin("pb"),
            node_of(Kind::Via(Box::new(at("v", "pa")))),
            node_of(Kind::Via(Box::new(at("u", "pb")))),
            node_of(Kind::Via(Box::new(via("L", "m2", "m3", Some(("v", "u")))))),
        ],
        segments: vec![segment("w", "m2", "v", "u", Direction::RIGHT, 0)],
        ..Default::default()
    };
    let found: Vec<(Pair, Vec<String>)> = joined_of(&graph)
        .expect("the joined vias")
        .iter()
        .map(|(pair, layers)| (pair.clone(), layers.iter().cloned().collect()))
        .collect();
    let m2 = vec!["m2".to_string()];
    assert_eq!(
        found,
        vec![
            (("u".into(), "v".into()), m2.clone()),
            (("L".into(), "v".into()), m2.clone()),
            (("L".into(), "u".into()), m2),
        ]
    );
    // No run of m2 joins a track along m3, and a run's segments in a cycle.
    graph.segments[0].layer = "m3".into();
    assert_eq!(
        joined_of(&graph).map(|_| ()),
        Err(JoinedError::Layout(
            "L: lands on a track of m2 from v to u, but no straight run of m2 joins them".into()
        ))
    );
    graph.segments = vec![
        segment("w", "m2", "v", "u", Direction::RIGHT, 0),
        segment("back", "m2", "u", "v", Direction::RIGHT, 0),
    ];
    assert_eq!(joined_of(&graph).map(|_| ()), Err(JoinedError::RunCycle));
}

#[path = "graph_rows_relations_tests.rs"]
mod relations;
