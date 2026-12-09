// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The choices of the vias' rooms: a choice of one cut and every way of
//! it, a pick's axes, the choices of a graph's targets by the kind's modes
//! and the statements of two cuts with their refusals, the targets that a
//! connection makes by one cut, the statements of single cuts with theirs,
//! what a drawing found, and the choices of a crossing, on the hand-written
//! request's edits on both PDKs. Each case's answer is written as text and
//! held to a recorded text; a case's header is `--`.

use buffa::Message;
use geometry::Rect;
use graph_rust_proto::ledare::routing::correspondence::Transform;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction::{RIGHT, UP};
use graph_rust_proto::ledare::routing::{Correspondence, NativeAccess, Pair};
use ledare_literals::quoted;
use parameters_rust_proto::ledare::SingleCuts;
use pdk_rust_proto::ledare::Pdk;
use statements_rust_proto::ledare::{
    CutChoices, Statement, TwoCuts, cut_choices as modes, statement, two_cuts as axes,
};

use super::*;

#[path = "../testing/request_testing.rs"]
mod request_testing;

use request_testing::{first, graph, junction, request, segment, via};

fn tech(pdk: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(pdk.to_uppercase()).expect("an rlocation path");
    let bytes = std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes");
    Tech::new(Pdk::decode_from_slice(&bytes).expect("a descriptor")).expect("its rules")
}

type Message_ = lowering_rust_proto::ledare::lowering::Request;

fn pin(name: &str, source: &str) -> graph::Node {
    request_testing::pin(name, source, graph::pin::NativeArea::OFF)
}

fn seg(
    name: &str,
    layer: &str,
    start: &str,
    end: &str,
    direction: graph::segment::Direction,
) -> graph::Segment {
    segment(name, layer, start, end, direction, 0, false)
}

/// `m` without the hand-written request's statement of two cuts.
fn without_two_cuts(m: &mut Message_) {
    m.stated
        .retain(|s| !matches!(s.kind, Some(statement::Kind::TwoCuts(_))));
}

fn correspondence(name: &str, transform: Transform, pairs: &[(&str, &str)]) -> Correspondence {
    Correspondence {
        name: name.into(),
        pairs: pairs
            .iter()
            .map(|&(a, b)| Pair {
                first: a.into(),
                second: b.into(),
                ..Default::default()
            })
            .collect(),
        about: buffa::MessageField::some(Pair {
            first: "pa".into(),
            second: "pb".into(),
            ..Default::default()
        }),
        transform: buffa::EnumValue::from(transform),
        ..Default::default()
    }
}

fn access(name: &str, pin: &str, landing: &str, envelope: &[&str]) -> NativeAccess {
    NativeAccess {
        name: name.into(),
        pin: pin.into(),
        landing: landing.into(),
        side: buffa::EnumValue::from(AccessSide::UP),
        envelope: envelope.iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    }
}

/// A graph of choices: pins pa and pb, vias v and u at them and t at a
/// junction, a landing L on v and u's track, wires w and x1 along m2, z up
/// m4 and q up m3, an access from pb to t, and v and u each other's images.
fn choices_graph(m: &mut Message_) {
    without_two_cuts(m);
    let g = m.graph.get_or_insert_default();
    g.nodes = vec![
        pin("pa", "pa"),
        pin("pb", "pb"),
        via("v", "m1", "m2", Some("pa"), None),
        via("u", "m1", "m2", Some("pb"), None),
        junction("j", "m2", false),
        via("t", "m2", "m4", Some("j"), None),
        junction("k", "m4", false),
        via("L", "m2", "m3", None, Some(("v", "u"))),
        junction("h", "m3", false),
    ];
    g.segments = vec![
        seg("w", "m2", "v", "u", RIGHT),
        seg("x1", "m2", "u", "j", RIGHT),
        seg("z", "m4", "t", "k", UP),
        seg("q", "m3", "L", "h", UP),
    ];
    g.orders.clear();
    g.accesses = vec![access("acc", "pb", "t", &[])];
    g.correspondences = vec![correspondence("c1", Transform::MIRROR_X, &[("v", "u")])];
}

/// A crossing's graph: wires s1 and s2 on m2, a to b and c to d, each
/// other's images under c2, vias up from m1 at a and d, lifts to m3 at all
/// four ends, and an access whose envelope holds lb and lc.
fn crossing_graph(m: &mut Message_) {
    without_two_cuts(m);
    let g = m.graph.get_or_insert_default();
    g.nodes = vec![
        pin("pa", "pa"),
        pin("pb", "pb"),
        junction("a", "m2", false),
        junction("b", "m2", false),
        junction("c", "m2", false),
        junction("d", "m2", false),
        via("va", "m1", "m2", Some("a"), None),
        via("vd", "m1", "m2", Some("d"), None),
        via("la", "m2", "m3", Some("a"), None),
        via("lb", "m2", "m3", Some("b"), None),
        via("lc", "m2", "m3", Some("c"), None),
        via("ld", "m2", "m3", Some("d"), None),
    ];
    g.segments = vec![
        seg("s1", "m2", "a", "b", RIGHT),
        seg("s2", "m2", "c", "d", RIGHT),
    ];
    g.orders.clear();
    g.correspondences = vec![correspondence(
        "c2",
        Transform::HALF_TURN,
        &[("a", "c"), ("b", "d")],
    )];
    g.accesses = vec![access("acc", "pa", "lb", &["lc"])];
}

fn two_cuts_stated(m: &mut Message_, at: &[&str], along: axes::Axis) {
    m.stated.push(Statement {
        kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
            at: at.iter().map(|a| a.to_string()).collect(),
            along: buffa::EnumValue::from(along),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

fn single_cuts_stated(m: &mut Message_, nets: &[&str], why: &str, at: &[&str]) {
    m.stated.push(Statement {
        kind: Some(statement::Kind::SingleCuts(Box::new(SingleCuts {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            why: Some(why.into()),
            at: at.iter().map(|a| a.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

fn heuristic(m: &mut Message_) {
    m.stated.push(Statement {
        kind: Some(statement::Kind::CutChoices(Box::new(CutChoices {
            mode: buffa::EnumValue::from(modes::Mode::HEURISTIC),
            ..Default::default()
        }))),
        ..Default::default()
    });
}

fn nodes_of(r: &Request) -> Ordered<String, Node> {
    let mut found = Ordered::new();
    for n in &r.graph.nodes {
        found.insert(name_of(n).to_string(), n.clone());
    }
    found
}

fn ordered<K: Clone + Eq + std::hash::Hash, V>(entries: Vec<(K, V)>) -> Ordered<K, V> {
    let mut found = Ordered::new();
    for (k, v) in entries {
        found.insert(k, v);
    }
    found
}

fn cuts(names: &[&str]) -> BTreeSet<String> {
    names.iter().map(|c| c.to_string()).collect()
}

fn word(way: Way) -> &'static str {
    match way {
        Way::X => "x",
        Way::Y => "y",
        Way::One => "None",
    }
}

fn choices_text(choices: &[CutChoice]) -> Vec<String> {
    choices
        .iter()
        .map(|c| {
            let members: Vec<String> = c
                .members
                .iter()
                .map(|(v, cuts)| {
                    let cuts: Vec<&str> = cuts.iter().map(String::as_str).collect();
                    format!("{v}:{}", cuts.join(","))
                })
                .collect();
            let options: Vec<String> = c
                .options
                .iter()
                .map(|o| {
                    let ways: Vec<String> = o
                        .iter()
                        .map(|(cut, w)| format!("{cut}={}", word(*w)))
                        .collect();
                    ways.join(",")
                })
                .collect();
            // Sorted by word, None, x, y, as the recorded texts list them.
            let mut left: Vec<Way> = c.left_out.iter().copied().collect();
            left.sort_by_key(|w| word(*w));
            let left: Vec<&str> = left.iter().map(|w| w.repr()).collect();
            format!(
                "{} [{}] [{}] axis={} line={} left_out=[{}] free={}",
                c.name,
                members.join("; "),
                options.join(" | "),
                c.axis.as_deref().unwrap_or("None"),
                c.line.as_deref().unwrap_or("None"),
                left.join(", "),
                quoted(&c.free)
            )
        })
        .collect()
}

fn failure(e: &Error) -> String {
    match e {
        Error::Layout(text) => format!("LayoutError: {text}"),
        Error::Rules(e) => format!("TechError: {e:?}"),
    }
}

/// `lines` against the recorded `expected`, line by line.
fn check(lines: &[String], expected: &str) {
    let found = lines.join("\n");
    if found != expected {
        for (i, (a, b)) in found.lines().zip(expected.lines()).enumerate() {
            assert_eq!(a, b, "line {i}");
        }
        assert_eq!(found.lines().count(), expected.lines().count(), "{found}");
    }
}

fn join_names(names: &BTreeSet<String>) -> String {
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    names.join(", ")
}

// ---------------------------------------------------------------------------
// The cases.

#[test]
fn a_via_of_one_cut_is_a_choice_of_one_option_and_every_way_of_it() {
    let one = one_cut("v", &cuts(&["via2", "via1"]));
    let lines = choices_text(&[one, one_cut("v", &cuts(&["via1"])).every_way()]);
    check(&lines, ONE_CUT);
}

#[test]
fn an_options_axes_are_its_two_cuts_at_the_cuts_given() {
    let mut lines = Vec::new();
    for (option, at) in [
        (
            vec![("via1", Way::X), ("via2", Way::One)],
            cuts(&["via1", "via2"]),
        ),
        (vec![("via1", Way::Y), ("via2", Way::Y)], cuts(&["via2"])),
    ] {
        let option: Vec<(String, Way)> = option
            .into_iter()
            .map(|(c, w)| (c.to_string(), w))
            .collect();
        let found: Vec<String> = axes_of(&option, &at)
            .iter()
            .map(|(c, w)| format!("{}: {}", quoted(c), w.repr()))
            .collect();
        lines.push(format!("{{{}}}", found.join(", ")));
    }
    check(&lines, AXES_OF);
}

#[test]
fn a_graphs_targets_are_choices_by_the_kinds_mode_and_the_statements() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        // The statements of two cuts, and whether the mode is heuristic.
        type Case<'a> = (Vec<(&'a [&'a str], axes::Axis)>, bool);
        let cases: Vec<Case> = vec![
            (vec![], false),
            (vec![], true),
            (vec![(&["v", "u"], axes::Axis::Y)], false),
            (vec![(&["v"], axes::Axis::X)], false),
            (
                vec![(&["v"], axes::Axis::X), (&["u"], axes::Axis::Y)],
                false,
            ),
            (vec![(&["zz", "pa"], axes::Axis::X)], false),
            (vec![(&["L"], axes::Axis::X)], false),
            (vec![(&["w"], axes::Axis::X)], false),
            (vec![(&["acc"], axes::Axis::X)], false),
            (vec![(&["t"], axes::Axis::Y)], true),
        ];
        for (stated, mode) in cases {
            let mut m = first(pdk);
            choices_graph(&mut m);
            for (at, along) in stated {
                two_cuts_stated(&mut m, at, along);
            }
            if mode {
                heuristic(&mut m);
            }
            let r = request(&m);
            let targets = ordered(vec![
                ("v".to_string(), cuts(&["via1"])),
                ("u".to_string(), cuts(&["via1"])),
                ("t".to_string(), cuts(&["via2", "via3"])),
            ]);
            let names: Vec<String> = targets.iter().map(|(v, _)| v.clone()).collect();
            let groups = mirror_groups(&r.graph, &names);
            lines.push("--".to_string());
            lines.push(format!("named {}", join_names(&named_vias(&r, &r.graph))));
            match cut_choices(
                &r,
                &r.graph,
                &nodes_of(&r),
                &targets,
                &groups,
                &r.pins,
                &tech,
            ) {
                Ok(choices) => lines.extend(choices_text(&choices)),
                Err(e) => lines.push(failure(&e)),
            }
        }
        let mut m = first(pdk);
        crossing_graph(&mut m);
        heuristic(&mut m);
        let r = request(&m);
        let targets = ordered(
            ["va", "vd", "la", "lb", "lc", "ld"]
                .iter()
                .map(|v| {
                    let cut = if v.starts_with('v') { "via1" } else { "via2" };
                    (v.to_string(), cuts(&[cut]))
                })
                .collect(),
        );
        let names: Vec<String> = targets.iter().map(|(v, _)| v.clone()).collect();
        let groups = coupled_groups(&r.graph, &nodes_of(&r), &mirror_groups(&r.graph, &names));
        lines.push("--".to_string());
        let choices = cut_choices(
            &r,
            &r.graph,
            &nodes_of(&r),
            &targets,
            &groups,
            &r.pins,
            &tech,
        )
        .expect("the crossing's choices");
        lines.extend(choices_text(&choices));
    }
    check(&lines, CUT_CHOICES);
}

fn cell_shape(layer: &str, net: &str, r: (i64, i64, i64, i64)) -> cell_rust_proto::ledare::Shape {
    request_testing::shape(layer, net, request_testing::rect(r.0, r.1, r.2, r.3))
}

fn cut(layer: &str) -> Shape {
    Shape::new(layer, Rect::new(0, 0, 10, 10), "x")
}

#[test]
fn a_via_is_a_target_where_a_connection_has_its_cut_alone() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        for (spanning, single, drawn_v) in [
            (false, &[][..], 1),
            (true, &[][..], 1),
            (false, &["x"][..], 1),
            (false, &[][..], 2),
        ] {
            let mut m = first(pdk);
            choices_graph(&mut m);
            let placed = m.placed.get_or_insert_default();
            if spanning {
                placed
                    .shapes
                    .push(cell_shape("m1", "x", (-1200, -800, 1200, -700)));
            } else {
                placed
                    .shapes
                    .push(cell_shape("m1", "x", (-1300, 0, -1100, 100)));
            }
            if !single.is_empty() {
                single_cuts_stated(&mut m, single, "w", &[]);
            }
            let r = request(&m);
            let layer = |i: usize| tech.pdk().layout.cuts[i].name.clone();
            let via1 = layer(tech.stack("m1", "m2").expect("a stack")[0]);
            let upper: Vec<String> = tech
                .stack("m2", "m4")
                .expect("a stack")
                .into_iter()
                .map(layer)
                .collect();
            let mut drawn: Vec<(String, Shape)> = (0..drawn_v)
                .map(|_| ("v".to_string(), cut(&via1)))
                .collect();
            drawn.extend([
                ("u".to_string(), cut(&via1)),
                ("t".to_string(), cut(&upper[0])),
                ("t".to_string(), cut(&upper[1])),
                ("pa".to_string(), cut(&via1)),
            ]);
            let nodes = nodes_of(&r);
            let first_pass = FirstPass {
                drawn,
                nets: ordered(
                    nodes
                        .iter()
                        .map(|(n, _)| (n.clone(), "x".to_string()))
                        .collect(),
                ),
            };
            lines.push("--".to_string());
            let found = room_targets(&tech, &r.graph, &nodes, &r.pins, &first_pass, &r)
                .expect("the targets");
            let found: Vec<String> = found
                .iter()
                .map(|(v, cuts)| {
                    let cuts: Vec<&str> = cuts.iter().map(String::as_str).collect();
                    format!("{v}={}", cuts.join(","))
                })
                .collect();
            lines.push(found.join("; "));
        }
    }
    check(&lines, ROOM_TARGETS);
}

#[test]
fn the_single_cuts_stated_at_vias_are_found_and_their_misnamings_refused() {
    let mut lines = Vec::new();
    let cases: [(&[&str], &[&str]); 9] = [
        (&["x"], &["v", "u"]),
        (&["x"], &["v"]),
        (&["x"], &["pa"]),
        (&["x"], &["w"]),
        (&["x"], &["acc"]),
        (&["y"], &["u"]),
        (&["x"], &["zz"]),
        (&["x"], &["t", "L"]),
        (&["x"], &["v", "t"]),
    ];
    let targets: Vec<String> = ["v", "u", "t"].iter().map(|v| v.to_string()).collect();
    for (nets, at) in cases {
        let mut m = first("sky130A");
        choices_graph(&mut m);
        single_cuts_stated(&mut m, nets, "room", at);
        let r = request(&m);
        let nodes = nodes_of(&r);
        let first_pass = FirstPass {
            nets: ordered(
                nodes
                    .iter()
                    .map(|(n, _)| (n.clone(), "x".to_string()))
                    .collect(),
            ),
            ..FirstPass::default()
        };
        lines.push("--".to_string());
        match stated_vias(&r, &r.graph, &first_pass, &nodes, &targets) {
            Ok(found) => lines.push(format!("found {}", join_names(&found))),
            Err(e) => lines.push(failure(&e)),
        }
    }
    let mut m = first("sky130A");
    choices_graph(&mut m);
    let r = request(&m);
    lines.push("--".to_string());
    let found = stated_vias(
        &r,
        &r.graph,
        &FirstPass::default(),
        &nodes_of(&r),
        &["v".to_string()],
    )
    .expect("none stated");
    lines.push(format!("found {}", join_names(&found)));
    check(&lines, STATED_VIAS);
}

#[test]
fn a_drawing_finds_the_stated_vias_and_the_cuts_that_they_drew() {
    let tech = tech("sky130A");
    let drawn = Drawn {
        points: vec![],
        shapes: vec![
            ("v".into(), Shape::new("via1", Rect::new(0, 0, 10, 10), "x")),
            ("v".into(), Shape::new("m1", Rect::new(0, 0, 20, 20), "x")),
            ("u".into(), Shape::new("via1", Rect::new(5, 5, 15, 15), "x")),
        ],
        constraints: 3,
        runs: vec![],
        access_bounds: vec![],
        orders: vec![],
        pins: vec![],
        to_edges: vec![],
        meeting: vec![],
        kept: vec![],
        cuts_kept: vec![],
        vias_found: BTreeSet::new(),
        named_cuts: vec![],
        single_vias: vec![],
        orders_found: vec![],
        end_rooms: vec![],
        discovery: Default::default(),
        objective: Default::default(),
        decided: None,
        decided_points: Vec::new(),
        work: Default::default(),
        choices: Default::default(),
    };
    let vias: HashSet<&str> = ["v", "u"].into_iter().collect();
    let mut lines = Vec::new();
    for (stated, two) in [
        (cuts(&[]), cuts(&[])),
        (cuts(&["v"]), cuts(&["u"])),
        (cuts(&["u", "zz"]), cuts(&[])),
    ] {
        let d = drew(&tech, &drawn, &vias, &stated, &two, &BTreeSet::new());
        let found: Vec<String> = d.vias_found.iter().map(|v| quoted(v)).collect();
        let named: Vec<String> = d
            .named_cuts
            .iter()
            .map(|c| format!("{} {} {}", c.via, c.cut.layer, c.cut.rect.x0))
            .collect();
        lines.push("--".to_string());
        lines.push(format!(
            "found [{}] cuts {}",
            found.join(", "),
            named.join("; ")
        ));
    }
    check(&lines, DREW);
}

#[test]
fn a_drawing_records_each_cut_that_a_via_drew_alone_on_its_layer() {
    let tech = tech("sky130A");
    let cut = |x: i64| Rect::new(x, 0, x + 170, 170);
    let drawn = Drawn {
        points: vec![],
        shapes: vec![
            // v: two via1 cuts, one via2: its via2 alone.
            ("v".into(), Shape::new("via1", cut(0), "x")),
            ("v".into(), Shape::new("via1", cut(400), "x")),
            ("v".into(), Shape::new("via2", cut(0), "x")),
            ("v".into(), Shape::new("m2", Rect::new(0, 0, 600, 200), "x")),
            // u: one mcon, which a statement names.
            ("u".into(), Shape::new("mcon", cut(1000), "y")),
            // w is no via of the graph, a junction's cut.
            ("w".into(), Shape::new("via1", cut(2000), "y")),
        ],
        constraints: 0,
        runs: vec![],
        access_bounds: vec![],
        orders: vec![],
        pins: vec![],
        to_edges: vec![],
        meeting: vec![],
        kept: vec![],
        cuts_kept: vec![],
        vias_found: BTreeSet::new(),
        named_cuts: vec![],
        single_vias: vec![],
        orders_found: vec![],
        end_rooms: vec![],
        discovery: Default::default(),
        objective: Default::default(),
        decided: None,
        decided_points: Vec::new(),
        work: Default::default(),
        choices: Default::default(),
    };
    let vias: HashSet<&str> = ["v", "u"].into_iter().collect();
    for stated in [cuts(&[]), cuts(&["u"])] {
        let d = drew(&tech, &drawn, &vias, &stated, &cuts(&[]), &BTreeSet::new());
        let found: Vec<(String, String, i64)> = d
            .single_vias
            .iter()
            .map(|c| (c.via.clone(), c.cut.layer.clone(), c.cut.rect.x0))
            .collect();
        assert_eq!(
            found,
            [
                ("u".to_string(), "mcon".to_string(), 1000),
                ("v".to_string(), "via2".to_string(), 0),
            ]
        );
    }
}

// ---------------------------------------------------------------------------
// The answers, as recorded.

/// What `one_cut` gives on these cases, as recorded.
const ONE_CUT: &str = r#"v [v:via1,via2] [via1=None,via2=None] axis=None line=None left_out=[] free=''
v [v:via1] [via1=x | via1=y | via1=None] axis=None line=None left_out=['x', 'y'] free=''"#;

/// What `axes_of` gives on these cases, as recorded.
const AXES_OF: &str = r#"{'via1': 'x'}
{'via2': 'y'}"#;

/// What `cut_choices` gives on these cases, as recorded; a group that a
/// statement of two cuts names holds the axis of its wires and of its line
/// as it does unnamed, the IR's (u's x, and on gf180mcuD its line along y and
/// t's), which a drawing's levels count its stated room against.
const CUT_CHOICES: &str = r#"--
named 
u [v:via1; u:via1] [via1=x | via1=y | via1=None] axis=x line=None left_out=[] free=''
t [t:via2,via3] [via2=x,via3=x | via2=y,via3=y | via2=None,via3=None] axis=None line=None left_out=[] free=''
--
named 
u [v:via1; u:via1] [via1=x | via1=None] axis=x line=None left_out=[] free=''
t [t:via2,via3] [via2=x,via3=x | via2=None,via3=None] axis=None line=None left_out=[] free=''
--
named u, v
u [v:via1; u:via1] [via1=y] axis=x line=None left_out=[] free=''
t [t:via2,via3] [via2=x,via3=x | via2=y,via3=y | via2=None,via3=None] axis=None line=None left_out=[] free=''
--
named v
LayoutError: pair: two_cuts(at="v", along='x'): the vias v, u take their cuts alike, as mirror images or a crossing's: name them all, along one axis
--
named u, v
LayoutError: pair: two_cuts(at="v", along='x'): the vias v, u take their cuts alike, as mirror images or a crossing's: name them all, along one axis
--
named pa
LayoutError: pair: two_cuts(at=("zz", "pa"), along='x'): pa is a pin of the routing, not a via
--
named L
LayoutError: pair: two_cuts(at="L", along='x'): L makes no connection by one cut, so the lowering chooses nothing there: name the vias whose cuts it chooses, as the lowering reports their rooms (Layout.lowered_choices)
--
named 
LayoutError: pair: two_cuts(at="w", along='x'): w is a wire of the routing, not a via
--
named 
LayoutError: pair: two_cuts(at="acc", along='x'): acc is an access of the routing, not a via
--
named t
u [v:via1; u:via1] [via1=x | via1=None] axis=x line=None left_out=[] free=''
t [t:via2,via3] [via2=y,via3=y] axis=None line=None left_out=[] free=''
--
va [va:via1; vd:via1] [via1=x | via1=None] axis=x line=None left_out=[] free=''
la [la:via2; lb:via2; lc:via2; ld:via2] [via2=x | via2=None] axis=x line=None left_out=[] free=''
--
named 
u [v:via1; u:via1] [via1=x | via1=y | via1=None] axis=x line=y left_out=[] free=''
t [t:via2,via3] [via2=x,via3=x | via2=y,via3=y | via2=None,via3=None] axis=None line=y left_out=[] free=''
--
named 
u [v:via1; u:via1] [via1=y | via1=None] axis=x line=y left_out=[] free=''
t [t:via2,via3] [via2=y,via3=y | via2=None,via3=None] axis=None line=y left_out=[] free=''
--
named u, v
u [v:via1; u:via1] [via1=y] axis=x line=y left_out=[] free=''
t [t:via2,via3] [via2=x,via3=x | via2=y,via3=y | via2=None,via3=None] axis=None line=y left_out=[] free=''
--
named v
LayoutError: pair: two_cuts(at="v", along='x'): the vias v, u take their cuts alike, as mirror images or a crossing's: name them all, along one axis
--
named u, v
LayoutError: pair: two_cuts(at="v", along='x'): the vias v, u take their cuts alike, as mirror images or a crossing's: name them all, along one axis
--
named pa
LayoutError: pair: two_cuts(at=("zz", "pa"), along='x'): pa is a pin of the routing, not a via
--
named L
LayoutError: pair: two_cuts(at="L", along='x'): L makes no connection by one cut, so the lowering chooses nothing there: name the vias whose cuts it chooses, as the lowering reports their rooms (Layout.lowered_choices)
--
named 
LayoutError: pair: two_cuts(at="w", along='x'): w is a wire of the routing, not a via
--
named 
LayoutError: pair: two_cuts(at="acc", along='x'): acc is an access of the routing, not a via
--
named t
u [v:via1; u:via1] [via1=y | via1=None] axis=x line=y left_out=[] free=''
t [t:via2,via3] [via2=y,via3=y] axis=None line=y left_out=[] free=''
--
va [va:via1; vd:via1] [via1=x | via1=None] axis=x line=x left_out=[] free=''
la [la:via2; lb:via2; lc:via2; ld:via2] [via2=x | via2=None] axis=x line=x left_out=[] free=''"#;

/// What `room_targets` gives on these cases, as recorded.
const ROOM_TARGETS: &str = r#"--
v=via1; u=via1; t=via2,via3; L=via2
--
t=via2,via3; L=via2
--

--
u=via1; t=via2,via3; L=via2
--
v=via1; u=via1; t=via2,via3; L=via2
--
t=via2,via3; L=via2
--

--
u=via1; t=via2,via3; L=via2"#;

/// What `stated_vias` gives on these cases, as recorded.
const STATED_VIAS: &str = r#"--
found u, v
--
LayoutError: pair: single_cuts("x", at="v", why='room'): names v but not its mirror image u, at which the lowering would make room for a second cut: name it too, as mirror images take their cuts alike
--
LayoutError: pair: single_cuts("x", at="pa", why='room'): pa is a pin of the routing, not a via
--
LayoutError: pair: single_cuts("x", at="w", why='room'): w is a wire of the routing, not a via
--
LayoutError: pair: single_cuts("x", at="acc", why='room'): acc is an access of the routing, not a via
--
LayoutError: pair: single_cuts("y", at="u", why='room'): u is a via of x, not of the statement's nets
--
found 
--
found L, t
--
LayoutError: pair: single_cuts("x", at=("v", "t"), why='room'): names v but not its mirror image u, at which the lowering would make room for a second cut: name it too, as mirror images take their cuts alike
--
found "#;

/// What `drew` gives on these cases, as recorded.
const DREW: &str = r#"--
found [] cuts 
--
found ['u', 'v'] cuts v via1 0
--
found ['u', 'zz'] cuts u via1 5"#;

/// The targets that `room_targets` finds of `m`'s graph, each via drawn
/// with one via1 cut, every node of x, as text.
fn targets_of(tech: &Tech, m: &Message_) -> String {
    let r = request(m);
    let nodes = nodes_of(&r);
    let via1 = tech.pdk().layout.cuts[tech.stack("m1", "m2").expect("a stack")[0]]
        .name
        .clone();
    let drawn = nodes
        .iter()
        .filter(|(_, n)| matches!(n.kind, Some(Kind::Via(_))))
        .map(|(name, _)| (name.clone(), cut(&via1)))
        .collect();
    let first_pass = FirstPass {
        drawn,
        nets: ordered(
            nodes
                .iter()
                .map(|(n, _)| (n.clone(), "x".to_string()))
                .collect(),
        ),
    };
    let found =
        room_targets(tech, &r.graph, &nodes, &r.pins, &first_pass, &r).expect("the targets");
    found
        .iter()
        .map(|(v, cuts)| format!("{v}={}", cuts.iter().cloned().collect::<Vec<_>>().join(",")))
        .collect::<Vec<_>>()
        .join("; ")
}

#[test]
fn a_copper_group_and_a_landing_s_layer_join_conductors_for_the_cut_census() {
    let tech = tech("sky130A");
    // v at pa and u at the junction jm, both on pa's m1 piece by wm, each
    // up to a stub of m2 of its own, sa and sb: each via makes its
    // connection alone, a target.
    let mut m = first("sky130A");
    without_two_cuts(&mut m);
    let g = m.graph.get_or_insert_default();
    g.nodes = vec![
        pin("pa", "pa"),
        junction("jm", "m1", false),
        via("v", "m1", "m2", Some("pa"), None),
        via("u", "m1", "m2", Some("jm"), None),
        junction("a", "m2", false),
        junction("b", "m2", false),
    ];
    g.segments = vec![
        seg("wm", "m1", "pa", "jm", RIGHT),
        seg("sa", "m2", "v", "a", UP),
        seg("sb", "m2", "u", "b", UP),
    ];
    g.orders.clear();
    assert_eq!(targets_of(&tech, &m), "v=via1; u=via1");
    // A copper group of the two stubs on m2 is one conductor, which a cover
    // may join where nothing else does: the two vias make one connection.
    m.graph.get_or_insert_default().copper_groups = vec![graph::CopperGroup {
        name: "g".into(),
        net: "x".into(),
        layer: "m2".into(),
        members: vec!["sa".into(), "sb".into()],
        ..Default::default()
    }];
    assert_eq!(targets_of(&tech, &m), "");
    // A group on another layer joins nothing here.
    m.graph.get_or_insert_default().copper_groups[0].layer = "m3".into();
    assert_eq!(targets_of(&tech, &m), "v=via1; u=via1");
    // A landing L from m1 to m2, joined to pa by lm on m1, on v's m2 track
    // to e: on its top, its pad is the track's metal, one connection with
    // v's; on its bottom, m1, its m2 pad is a conductor of its own.
    for (layer, expected) in [("m2", ""), ("", "v=via1; L=via1")] {
        let mut m = first("sky130A");
        without_two_cuts(&mut m);
        let g = m.graph.get_or_insert_default();
        let mut landing = via("L", "m1", "m2", None, Some(("v", "e")));
        if let Some(Kind::Via(l)) = &mut landing.kind {
            l.on.get_or_insert_default().layer = layer.into();
        }
        g.nodes = vec![
            pin("pa", "pa"),
            via("v", "m1", "m2", Some("pa"), None),
            junction("e", "m2", false),
            landing,
        ];
        g.segments = vec![
            seg("w", "m2", "v", "e", RIGHT),
            seg("lm", "m1", "pa", "L", UP),
        ];
        g.orders.clear();
        assert_eq!(targets_of(&tech, &m), expected, "{layer}");
    }
}
