// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Run-area optima derived from end-pad unions, the cell's top and bottom
//! edges derived from the top and the bottom row's offsets, and the
//! relations' recorded answers: the correspondences and their refusals, the
//! reaching ends' pulls, the anchors of rails and exports, the landings
//! that the rules keep from their tracks' cuts, the runs' least lengths,
//! the cell's edges by the pads, the options, the rows and the frames and
//! the three refusals of a request that the edges can't read, the orders'
//! differences with their refusals, and the accesses' bounds in their lanes
//! with theirs, on the hand-written request's edits on both PDKs. Each
//! case's answer is written as text, each difference and row with its
//! reason and names, in their order, and compared with the recorded text,
//! so that a change that moves one changes what the relations state, their
//! order or their reasons' words; a case's header is `--`.

use std::collections::BTreeSet;

use buffa::Message;
use geometry::Rect;
use graph_rust_proto::ledare::routing::boundary::Side as BoundarySide;
use graph_rust_proto::ledare::routing::correspondence::{Axis as FreeAxis, Transform};
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction::{DOWN, LEFT, RIGHT, UP};
use graph_rust_proto::ledare::routing::spatial_order::Direction as Towards;
use graph_rust_proto::ledare::routing::{Correspondence, Export, NativeAccess, Pair, Spacing};
use ledare_literals::quoted;
use pdk_rust_proto::ledare::{Pdk, Rule};
use placing::Expr;
use statements_rust_proto::ledare::statement;

use super::super::*;

#[path = "../testing/request_testing.rs"]
mod request_testing;

use request_testing::{first, graph, junction, request};

type Message_ = lowering_rust_proto::ledare::lowering::Request;
type Cs = Constraints<metric::Native>;

fn descriptor(pdk: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(pdk.to_uppercase()).expect("an rlocation path");
    let bytes = std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes");
    Pdk::decode_from_slice(&bytes).expect("a descriptor")
}

fn tech(pdk: &str) -> Tech {
    Tech::new(descriptor(pdk)).expect("its rules")
}

fn constraints(pinned: &[(&str, i64)]) -> Cs {
    Constraints::new(5, pinned, metric::Native)
}

fn shape(layer: &str, r: (i64, i64, i64, i64), net: &str) -> Shape {
    Shape::new(layer, Rect::new(r.0, r.1, r.2, r.3), net)
}

fn s(layer: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    shape(layer, (x0, y0, x1, y1), "n")
}

fn ordered<K: Clone + Eq + std::hash::Hash, V>(entries: Vec<(K, V)>) -> Ordered<K, V> {
    let mut found = Ordered::new();
    for (k, v) in entries {
        found.insert(k, v);
    }
    found
}

fn pin(name: &str, source: &str) -> graph::Node {
    request_testing::pin(name, source, graph::pin::NativeArea::OFF)
}

fn boundary(name: &str, layer: &str, side: BoundarySide) -> graph::Node {
    request_testing::boundary(name, layer, side)
}

fn via_node(name: &str, bottom: &str, top: &str) -> graph::Node {
    request_testing::via(name, bottom, top, None, None)
}

fn seg(
    name: &str,
    layer: &str,
    start: &str,
    end: &str,
    direction: Direction,
    width: i64,
) -> Segment {
    request_testing::segment(name, layer, start, end, direction, width, false)
}

/// `m` without the hand-written request's statement of two cuts.
fn without_two_cuts(m: &mut Message_) {
    m.stated
        .retain(|s| !matches!(s.kind, Some(statement::Kind::TwoCuts(_))));
}

/// `m`'s graph emptied of nodes, segments and orders.
fn cleared(m: &mut Message_) -> &mut Graph {
    without_two_cuts(m);
    let g = m.graph.get_or_insert_default();
    g.nodes.clear();
    g.segments.clear();
    g.orders.clear();
    g
}

fn nodes_of(r: &Request) -> Ordered<String, Node> {
    ordered(
        r.graph
            .nodes
            .iter()
            .map(|n| (proofs::name(n).to_string(), n.clone()))
            .collect(),
    )
}

fn terminals_of(r: &Request) -> Ordered<String, Shape> {
    ordered(
        r.graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(Kind::Pin(p)) => r
                    .pins
                    .get(p.source.as_str())
                    .map(|s| (p.name.clone(), s.clone())),
                _ => None,
            })
            .collect(),
    )
}

// ---------------------------------------------------------------------------
// The text of the answers.

fn w(d: &Wide) -> String {
    format!(
        "{} -> {} {} {} [{}]",
        d.before,
        d.after,
        d.distance,
        quoted(&d.reason),
        d.names.join(", ")
    )
}

fn row_text(r: &metric::Row) -> String {
    let terms: Vec<String> = r.terms.iter().map(|(n, k)| format!("{n}*{k}")).collect();
    let upper = r.upper.map_or("None".to_string(), |u| u.to_string());
    format!(
        "{} [{}, {upper}] {} [{}]",
        terms.join(" "),
        r.lower,
        quoted(&r.reason),
        r.names.join(", ")
    )
}

fn terms_text(terms: &Ordered<String, i64>) -> String {
    let entries: Vec<String> = terms.iter().map(|(n, k)| format!("{n}={k}")).collect();
    entries.join(", ")
}

fn state(cs: &Cs) -> Vec<String> {
    let mut out = vec!["edges:".to_string()];
    out.extend(cs.edges.iter().map(|e| {
        format!(
            "  {} -> {} {} {} [{}] {}",
            e.before,
            e.after,
            e.distance,
            quoted(&e.reason),
            e.names.join(", "),
            quoted(&e.source)
        )
    }));
    out.push("sums:".into());
    out.extend(cs.sums().iter().map(|r| format!("  {}", row_text(r))));
    out.push(format!("objective: {}", terms_text(&cs.objective)));
    out.push(format!("extent: {}", terms_text(&cs.extent)));
    out
}

fn failure(e: &Error) -> String {
    match e {
        Error::Layout(text) => format!("LayoutError: {text}"),
        Error::Geometry(text) => format!("UnspecifiedGeometry: {text}"),
        Error::Constraint(metric::Error::Constraint {
            held: Some(held),
            reason,
            ..
        }) => format!("ConstraintError {} {}", held.name(), quoted(reason)),
        Error::Constraint(e) => format!("ConstraintError {e:?}"),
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

// ---------------------------------------------------------------------------
// The correspondences and the reaching ends.

fn corr(
    name: &str,
    transform: Transform,
    pairs: &[(&str, &str)],
    about: (&str, &str),
    free: &[FreeAxis],
) -> Correspondence {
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
            first: about.0.into(),
            second: about.1.into(),
            ..Default::default()
        }),
        transform: EnumValue::from(transform),
        free: free.iter().map(|&a| EnumValue::from(a)).collect(),
        ..Default::default()
    }
}

/// The correspondences' cases' graph: pins pa, pb and pc (an odd edge),
/// junctions a, b and s, boundaries on each side, and `which`'s
/// correspondences.
fn correspondence_graph(m: &mut Message_, which: &str) {
    for (name, x0) in [("pc", -1199), ("pd", -1202)] {
        m.pins.push(request_testing::request_pin(
            name,
            request_testing::shape("m1", "x", request_testing::rect(x0, -800, -800, 1200)),
        ));
    }
    let g = cleared(m);
    g.nodes = vec![
        pin("pa", "pa"),
        pin("pb", "pb"),
        pin("pc", "pc"),
        pin("pd", "pd"),
        junction("a", "m2", false),
        junction("b", "m2", false),
        junction("s", "m2", false),
        boundary("bl", "m2", BoundarySide::LEFT),
        boundary("br", "m2", BoundarySide::RIGHT),
        boundary("bt", "m2", BoundarySide::TOP),
        boundary("bb", "m2", BoundarySide::BOTTOM),
    ];
    use Transform::{HALF_TURN, MIRROR_X, MIRROR_Y};
    let pa = ("pa", "pb");
    g.correspondences = match which {
        "each" => vec![
            corr(
                "cm",
                MIRROR_X,
                &[("a", "b"), ("bl", "br"), ("s", "s"), ("bt", "bt")],
                pa,
                &[],
            ),
            corr(
                "cy",
                MIRROR_Y,
                &[("a", "b"), ("bt", "bb")],
                pa,
                &[FreeAxis::Y],
            ),
            corr("ch", HALF_TURN, &[("a", "b"), ("s", "s")], pa, &[]),
            corr(
                "cf",
                HALF_TURN,
                &[("a", "s")],
                pa,
                &[FreeAxis::X, FreeAxis::Y],
            ),
        ],
        "no pairs" => vec![corr("cm", MIRROR_X, &[], pa, &[])],
        "unnamed" => vec![corr("", MIRROR_X, &[("a", "b")], pa, &[])],
        "about" => vec![corr("cm", MIRROR_X, &[("a", "b")], ("pa", "pz"), &[])],
        "unknown" => vec![corr("cm", MIRROR_X, &[("a", "q")], pa, &[])],
        "boundary" => vec![corr("cm", MIRROR_X, &[("bl", "bt")], pa, &[])],
        "boundary and node" => vec![corr("cm", HALF_TURN, &[("bl", "a")], pa, &[])],
        "odd" => vec![corr("cm", MIRROR_X, &[("a", "b")], ("pa", "pc"), &[])],
        "self odd" => vec![corr("cm", MIRROR_X, &[("s", "s")], ("pb", "pc"), &[])],
        "grid" => vec![corr("cm", MIRROR_X, &[("a", "b")], ("pa", "pd"), &[])],
        _ => vec![],
    };
}

#[test]
fn the_correspondences_reflect_their_pairs_and_refuse_what_cant() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        for which in [
            "each",
            "no pairs",
            "unnamed",
            "about",
            "unknown",
            "boundary",
            "boundary and node",
            "odd",
            "self odd",
            "grid",
        ] {
            let mut m = first(pdk);
            correspondence_graph(&mut m, which);
            let r = request(&m);
            let mut cs = constraints(&[("$row.upper", 120)]);
            lines.push("--".to_string());
            if let Err(e) = correspondences(
                &mut cs,
                &r.graph,
                &nodes_of(&r),
                &terminals_of(&r),
                &Ordered::new(),
                &ordered(vec![("pa".to_string(), "$row.upper".to_string())]),
                &ordered(vec![("pb".to_string(), "$frame.left".to_string())]),
                &ordered(vec![
                    ("$row.upper".to_string(), 120),
                    ("$frame.left".to_string(), -4000),
                ]),
                &[],
            ) {
                lines.push(failure(&e));
            }
            lines.extend(state(&cs));
        }
    }
    check(&lines, CORRESPONDENCES);
}

#[test]
fn each_reaching_end_is_pulled_toward_its_counterpart() {
    let mut m = first("sky130A");
    let g = cleared(&mut m);
    g.nodes = vec![
        junction("ra", "m2", true),
        junction("rb", "m2", true),
        junction("o", "m2", false),
        junction("p", "m3", false),
        junction("rc", "m3", true),
        pin("pa", "pa"),
        pin("pb", "pb"),
    ];
    g.segments = vec![
        seg("s1", "m2", "o", "ra", RIGHT, 0),
        seg("s2", "m2", "rb", "o", RIGHT, 0),
        seg("s3", "m3", "p", "rc", UP, 0),
    ];
    g.correspondences = vec![
        corr(
            "c1",
            Transform::MIRROR_X,
            &[("ra", "rb"), ("o", "o")],
            ("pa", "pb"),
            &[],
        ),
        corr(
            "c2",
            Transform::MIRROR_Y,
            &[("rc", "p"), ("rc", "rc"), ("p", "rc")],
            ("pa", "pb"),
            &[],
        ),
    ];
    let r = request(&m);
    let reaching: Ordered<String, Junction> = ordered(
        r.graph
            .nodes
            .iter()
            .filter_map(|n| match &n.kind {
                Some(Kind::Junction(j)) if j.reaching => Some((j.name.clone(), (**j).clone())),
                _ => None,
            })
            .collect(),
    );
    let mut cs = constraints(&[]);
    cs.objective.insert("$reach.c1.ra.rb".into(), 3);
    let mut lines = vec![format!(
        "pulls {}",
        reach(&mut cs, &r.graph, &reaching).join(", ")
    )];
    lines.extend(state(&cs));
    check(&lines, REACH);
}

// ---------------------------------------------------------------------------
// The anchors, the unstacked landings and the runs' least lengths.

#[test]
fn rails_and_exports_anchor_their_ends() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let mut m = first(pdk);
        m.pins.push(request_testing::request_pin(
            "rail",
            request_testing::shape("m1", "vss", request_testing::rect(-1001, -571, 1003, -230)),
        ));
        let g = cleared(&mut m);
        g.nodes = vec![
            pin("r", "rail"),
            boundary("e", "m1", BoundarySide::RIGHT),
            boundary("w", "m1", BoundarySide::LEFT),
            junction("j", "m2", false),
            boundary("left", "m2", BoundarySide::LEFT),
            boundary("right", "m2", BoundarySide::RIGHT),
            junction("k", "m2", false),
            boundary("top", "m2", BoundarySide::TOP),
        ];
        g.segments = vec![
            seg("c", "m1", "r", "e", RIGHT, 341),
            seg("d", "m1", "r", "w", LEFT, 340),
            seg("x1", "m2", "left", "j", RIGHT, 0),
            seg("x2", "m2", "j", "k", RIGHT, 0),
            seg("x3", "m2", "k", "right", RIGHT, 0),
            seg("up", "m2", "k", "top", UP, 0),
        ];
        let export = |net: &str, segment: &str, run: bool| Export {
            net: net.into(),
            segment: segment.into(),
            run,
            ..Default::default()
        };
        g.exports = vec![
            export("a", "x2", true),
            export("b", "x3", false),
            export("b", "up", false),
            export("vss", "x1", false),
            export("a", "nothing", false),
        ];
        let r = request(&m);
        let nodes = nodes_of(&r);
        let alias = ordered(nodes.iter().map(|(n, _)| (n.clone(), n.clone())).collect());
        let runs = straight_runs(&r.graph.segments, &alias).expect("the runs");
        let continued = ordered(vec![
            ("c".to_string(), "tap.rail".to_string()),
            ("d".to_string(), "tap.rail".to_string()),
            ("x1".to_string(), "nothing".to_string()),
        ]);
        let terms = terminals_of(&r);
        let cont_anchors: Vec<proofs::ContinuationAnchor> = r
            .graph
            .segments
            .iter()
            .filter_map(|s| {
                let source = continued.get(s.name.as_str())?;
                let terminal = terms.get(s.start.as_str())?;
                let upright = matches!(proofs::direction(s), "up" | "down");
                Some(proofs::ContinuationAnchor {
                    pin: s.start.clone(),
                    source: source.clone(),
                    offer_label: source.clone(),
                    strip: terminal.rect,
                    upright,
                    layer: s.layer.clone(),
                    outward: proofs::direction(s),
                    first_segment: s.name.clone(),
                    width: s.width,
                    depth: lowered_rows::across(&terminal.rect, !upright),
                    from_pin: false,
                    path_segments: vec![s.name.clone()],
                    meets_pin: None,
                })
            })
            .collect();
        lines.push("--".to_string());
        for (node, axis, value, reason) in anchors(&r, &r.graph, &nodes, &runs, &cont_anchors) {
            lines.push(format!("{node} {axis} {value} {reason}"));
        }
    }
    check(&lines, ANCHORS);
}

#[test]
fn an_exports_parts_anchor_their_boundary_at_the_edge_whatever_its_first_member() {
    // The rail r continued by d to the cell's left edge, exported as one pin
    // of a, whose pin the parameters state at y = -0.4 um on the left edge:
    // d's boundary there is held at it, whether the export names d first
    // and r among its parts or r, a pin, first and d among them, as d runs
    // along the rail's middle line, the pin's centre across.
    for (segment, parts) in [("d", "r"), ("r", "d")] {
        let mut m = first("sky130A");
        m.pins.push(request_testing::request_pin(
            "rail",
            request_testing::shape("m1", "vss", request_testing::rect(-1001, -571, 1003, -230)),
        ));
        let g = cleared(&mut m);
        g.nodes = vec![pin("r", "rail"), boundary("w", "m1", BoundarySide::LEFT)];
        g.segments = vec![seg("d", "m1", "r", "w", LEFT, 340)];
        g.exports = vec![Export {
            net: "a".into(),
            segment: segment.into(),
            parts: vec![parts.into()],
            ..Default::default()
        }];
        let r = request(&m);
        let nodes = nodes_of(&r);
        let alias = ordered(nodes.iter().map(|(n, _)| (n.clone(), n.clone())).collect());
        let runs = straight_runs(&r.graph.segments, &alias).expect("the runs");
        let terms = terminals_of(&r);
        let cont_anchors = vec![proofs::ContinuationAnchor {
            pin: "r".into(),
            source: "tap.rail".into(),
            offer_label: "tap.rail".into(),
            strip: terms.get("r").unwrap().rect,
            upright: false,
            layer: "m1".into(),
            outward: "left",
            first_segment: "d".into(),
            width: 340,
            depth: lowered_rows::across(&terms.get("r").unwrap().rect, true),
            from_pin: false,
            path_segments: vec!["d".into()],
            meets_pin: None,
        }];
        let found: Vec<String> = anchors(&r, &r.graph, &nodes, &runs, &cont_anchors)
            .into_iter()
            .filter(|(node, ..)| node == "w")
            .map(|(node, axis, value, reason)| format!("{node} {axis} {value} {reason}"))
            .collect();
        assert_eq!(
            found,
            [
                "w y -400 w: a's pin at the cell's left edge, where the parameters state it, y = -0.4 um"
            ],
            "{segment} first"
        );
    }
}

#[test]
fn a_cells_rail_pin_anchors_its_continuation_at_its_own_end_turned_or_not() {
    // The row of cells (testdata/cells.txtpb): X1's vss rail pin lies
    // across, -5000 to -1000 by 0 to 340; X2's, turned a quarter, stands
    // upright, 4660 to 5000 by 0 to 4000. A wire as wide as each is across,
    // 340, starts half that within its end, at its middle across: from
    // X1's left end at (-4830, 170); from X2's top at (4830, 3830), and
    // from its bottom at (4830, 170). A rail 1000 nm long and 1400 across,
    // from 0 to 1000 and 0 to 1400, is shorter along than its wire is
    // wide: a wire that continues it left starts half its width within the
    // rail's right end, at x = 300, and one that continues it right within
    // its left end, at x = 700, so that each wire's start stays flush with
    // the end that it doesn't continue from.
    let mut m = first("sky130A");
    request_testing::with_cells(&mut m);
    m.pins.push(request_testing::request_pin(
        "short",
        request_testing::shape("m1", "vss", request_testing::rect(0, 0, 1000, 1400)),
    ));
    let g = cleared(&mut m);
    g.nodes = vec![
        pin("r1", "cells.X1.vss"),
        pin("r2", "cells.X2.vss"),
        pin("r3", "cells.X2.vss"),
        pin("r4", "short"),
        pin("r5", "short"),
        boundary("w", "m1", BoundarySide::LEFT),
        boundary("w2", "m1", BoundarySide::LEFT),
        boundary("e2", "m1", BoundarySide::RIGHT),
        boundary("top", "m1", BoundarySide::TOP),
        boundary("bottom", "m1", BoundarySide::BOTTOM),
    ];
    g.segments = vec![
        seg("c1", "m1", "r1", "w", LEFT, 340),
        seg("c2", "m1", "r2", "top", UP, 340),
        seg("c3", "m1", "r3", "bottom", DOWN, 340),
        seg("c4", "m1", "r4", "w2", LEFT, 1400),
        seg("c5", "m1", "r5", "e2", RIGHT, 1400),
    ];
    let r = request(&m);
    let nodes = nodes_of(&r);
    let alias = ordered(nodes.iter().map(|(n, _)| (n.clone(), n.clone())).collect());
    let runs = straight_runs(&r.graph.segments, &alias).expect("the runs");
    let continued = ordered(vec![
        ("c1".to_string(), "cells.X1.vss".to_string()),
        ("c2".to_string(), "cells.X2.vss".to_string()),
        ("c3".to_string(), "cells.X2.vss".to_string()),
        ("c4".to_string(), "short".to_string()),
        ("c5".to_string(), "short".to_string()),
    ]);
    let terms = terminals_of(&r);
    let cont_anchors: Vec<proofs::ContinuationAnchor> = r
        .graph
        .segments
        .iter()
        .filter_map(|s| {
            let source = continued.get(s.name.as_str())?;
            let terminal = terms.get(s.start.as_str())?;
            let upright = matches!(proofs::direction(s), "up" | "down");
            Some(proofs::ContinuationAnchor {
                pin: s.start.clone(),
                source: source.clone(),
                offer_label: source.clone(),
                strip: terminal.rect,
                upright,
                layer: s.layer.clone(),
                outward: proofs::direction(s),
                first_segment: s.name.clone(),
                width: s.width,
                depth: lowered_rows::across(&terminal.rect, !upright),
                from_pin: false,
                path_segments: vec![s.name.clone()],
                meets_pin: None,
            })
        })
        .collect();
    let lines: Vec<String> = anchors(&r, &r.graph, &nodes, &runs, &cont_anchors)
        .into_iter()
        .map(|(node, axis, value, reason)| format!("{node} {axis} {value} {reason}"))
        .collect();
    assert_eq!(
        lines,
        [
            "r1 x -4830 r1: at the left end of cells.X1.vss, which c1 continues",
            "r1 y 170 r1: at the left end of cells.X1.vss, which c1 continues",
            "r2 x 4830 r2: at the top end of cells.X2.vss, which c2 continues",
            "r2 y 3830 r2: at the top end of cells.X2.vss, which c2 continues",
            "r3 x 4830 r3: at the bottom end of cells.X2.vss, which c3 continues",
            "r3 y 170 r3: at the bottom end of cells.X2.vss, which c3 continues",
            "r4 x 300 r4: at the left end of short, which c4 continues",
            "r4 y 700 r4: at the left end of short, which c4 continues",
            "r5 x 700 r5: at the right end of short, which c5 continues",
            "r5 y 700 r5: at the right end of short, which c5 continues",
        ]
    );
}

#[test]
fn a_landing_is_refused_where_the_rules_keep_its_cut_from_its_tracks() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD", "gf180mcuD apart"] {
        let tech = if pdk.ends_with("apart") {
            let mut d = descriptor("gf180mcuD");
            d.layout.get_or_insert_default().rules.push(Rule {
                layer: "via2".into(),
                other: "via1".into(),
                space_nm: Some(260),
                ..Default::default()
            });
            Tech::new(d).expect("its rules")
        } else {
            tech(pdk)
        };
        let cut = |bottom: &str, top: &str| {
            tech.pdk().layout.cuts[tech.stack(bottom, top).expect("a stack")[0]]
                .name
                .clone()
        };
        let (v1, v2) = (cut("m1", "m2"), cut("m2", "m3"));
        let landing = |name: &str, on: (&str, &str)| -> Via {
            match request_testing::via(name, "m2", "m3", None, Some(on)).kind {
                Some(Kind::Via(v)) => *v,
                _ => unreachable!(),
            }
        };
        let landings = ordered(vec![
            ("L".to_string(), landing("L", ("v", "u"))),
            ("M".to_string(), landing("M", ("u", "u"))),
        ]);
        let tracks = ordered(vec![
            (
                "L".to_string(),
                Track {
                    run: Some(vec![seg("w", "m2", "v", "u", RIGHT, 0)]),
                    ends: ("v".into(), "u".into()),
                },
            ),
            (
                "M".to_string(),
                Track {
                    run: None,
                    ends: ("u".into(), "u".into()),
                },
            ),
        ]);
        let alias = ordered(
            [
                ("L", "L"),
                ("M", "M"),
                ("v", "pa"),
                ("u", "pb"),
                ("pa", "pa"),
                ("pb", "pb"),
                ("far", "far"),
            ]
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
        );
        let f = |owner: &str, layer: &str| at(owner, owner, &s(layer, 0, 0, 1, 1), BTreeSet::new());
        for fps in [
            vec![f("v", &v1), f("L", &v2)],
            vec![f("u", &v1), f("M", &v2), f("M", "m2")],
            vec![f("v", &v2), f("L", &v2)],
            vec![f("pa", &v1), f("L", &v2)],
            vec![f("far", &v1), f("L", &v2)],
        ] {
            lines.push("--".to_string());
            match unstacked(&tech, &landings, &tracks, &fps, &alias) {
                Ok(()) => lines.push("stacked".into()),
                Err(e) => lines.push(failure(&e)),
            }
        }
    }
    check(&lines, UNSTACKED);
}

#[test]
fn two_landings_on_a_junction_run_are_refused_when_their_cuts_cannot_stack() {
    let mut d = descriptor("gf180mcuD");
    d.layout.get_or_insert_default().rules.push(Rule {
        layer: "via2".into(),
        other: "via1".into(),
        space_nm: Some(260),
        ..Default::default()
    });
    let apart = Tech::new(d).expect("its rules");
    let stacked = tech("gf180mcuD");

    let make_via = |name: &str, bottom: &str, top: &str, on: (&str, &str)| -> Via {
        match request_testing::via(name, bottom, top, None, Some(on)).kind {
            Some(Kind::Via(v)) => *v,
            _ => unreachable!(),
        }
    };
    // A junction-bounded straight run (no endpoint vias) shared by a bottom-layer
    // column landing (`col`, m2->m3) and a top-layer site landing (`site`, m1->m2).
    let run = vec![seg("w", "m2", "jl", "jr", RIGHT, 0)];
    let landings = ordered(vec![
        ("col".to_string(), make_via("col", "m2", "m3", ("jl", "jr"))),
        (
            "site".to_string(),
            make_via("site", "m1", "m2", ("jl", "jr")),
        ),
    ]);
    let tracks = ordered(vec![
        (
            "col".to_string(),
            Track {
                run: Some(run.clone()),
                ends: ("jl".into(), "jr".into()),
            },
        ),
        (
            "site".to_string(),
            Track {
                run: Some(run),
                ends: ("jl".into(), "jr".into()),
            },
        ),
    ]);
    let alias = ordered(
        [("col", "col"), ("site", "site"), ("jl", "jl"), ("jr", "jr")]
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    );
    let f = |owner: &str, layer: &str| at(owner, owner, &s(layer, 0, 0, 1, 1), BTreeSet::new());
    let fps = vec![f("col", "via2"), f("site", "via1")];

    assert!(unstacked(&stacked, &landings, &tracks, &fps, &alias).is_ok());
    let err = unstacked(&apart, &landings, &tracks, &fps, &alias)
        .expect_err("via2 and via1 cannot stack on a shared junction run");
    let words = failure(&err);
    assert!(
        words.contains("col:") && words.contains("via2") && words.contains("site's via1"),
        "{words}"
    );

    // Two landings with the same cut layer (e.g. two columns on the same run)
    // are not cross-layer stacked and remain allowed here.
    let same_cut = vec![f("col", "via2"), f("site", "via2")];
    assert!(unstacked(&apart, &landings, &tracks, &same_cut, &alias).is_ok());

    // Two sibling landings sharing a single aliased via (`track.run == None`)
    // are also checked against each other's cuts.
    let single_landings = ordered(vec![
        ("col".to_string(), make_via("col", "m2", "m3", ("u", "u"))),
        ("site".to_string(), make_via("site", "m1", "m2", ("u", "u"))),
    ]);
    let single_tracks = ordered(vec![
        (
            "col".to_string(),
            Track {
                run: None,
                ends: ("u".into(), "u".into()),
            },
        ),
        (
            "site".to_string(),
            Track {
                run: None,
                ends: ("u".into(), "u".into()),
            },
        ),
    ]);
    let single_alias = ordered(
        [("col", "col"), ("site", "site"), ("u", "pb"), ("pb", "pb")]
            .iter()
            .map(|&(a, b)| (a.to_string(), b.to_string()))
            .collect(),
    );
    assert!(
        unstacked(
            &stacked,
            &single_landings,
            &single_tracks,
            &fps,
            &single_alias
        )
        .is_ok()
    );
    let err = unstacked(
        &apart,
        &single_landings,
        &single_tracks,
        &fps,
        &single_alias,
    )
    .expect_err("sibling landings on one aliased via must check cross-layer cuts");
    let words = failure(&err);
    assert!(
        words.contains("col:") && words.contains("via2") && words.contains("site's via1"),
        "{words}"
    );
}

#[test]
fn a_runs_least_length_meets_its_area_with_its_ends_pads() {
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        // The run's layer, whether it is horizontal, its ends' pads, its width.
        type Case<'a> = (&'a str, bool, Vec<Shape>, Vec<Shape>, i128);
        let cases: [Case; 5] = [
            ("m2", true, vec![], vec![], 140),
            (
                "m2",
                false,
                vec![s("m2", -150, -150, 150, 150)],
                vec![s("m2", -150, -150, 150, 150)],
                140,
            ),
            (
                "m1",
                true,
                vec![s("m1", -200, -100, 200, 100), s("m2", -900, -900, 900, 900)],
                vec![],
                140,
            ),
            ("m3", true, vec![], vec![s("m3", -50, -400, 50, 400)], 300),
            (
                "m2",
                true,
                vec![s("m2", -2000, -2000, 2000, 2000)],
                vec![],
                280,
            ),
        ];
        for (layer, along, before, after, wide) in cases {
            let run = seg("s", layer, "a", "b", if along { RIGHT } else { UP }, 0);
            let found = least_length(&tech, &run, &before, &after, wide).expect("a length");
            let along = if along { "True" } else { "False" };
            lines.push(format!("{pdk} {layer} {along} {wide}: {found}"));
        }
    }
    check(&lines, LEAST_LENGTH);
}

// ---------------------------------------------------------------------------
// The cell's edges.

/// The edges' cases' request: the hand-written request with boundaries on
/// each side and two junctions, its native rows the hand-written ones where
/// `frames`, with a frame of no row where `empty_frame`, their shapes
/// drawn but where `undrawn`, its shapes none where not `shapes`, and the
/// edges where it abuts.
fn edges_request(
    pdk: &str,
    frames: bool,
    shapes: bool,
    abutting: &[circuit_rust_proto::ledare::port::Edge],
    empty_frame: bool,
    undrawn: bool,
) -> Message_ {
    let mut m = first(pdk);
    without_two_cuts(&mut m);
    let placed = m.placed.get_or_insert_default();
    if frames {
        let mut rows = request_testing::rows();
        // Two frames of a row each: no gap between rows.
        rows.least.clear();
        rows.stated.clear();
        if empty_frame {
            let envelope = request_testing::rect(8000, 0, 9000, 100);
            rows.frames.push(placed_rust_proto::ledare::rows::Frame {
                name: "empty".into(),
                offset: 9000,
                envelope: buffa::MessageField::some(envelope.clone()),
                extent: buffa::MessageField::some(envelope),
                ..Default::default()
            });
            rows.frame_gaps.push(placed_rust_proto::ledare::rows::Gap {
                gap: Some(placed_rust_proto::ledare::rows::gap::Gap::Nm(0)),
                ..Default::default()
            });
        }
        if !undrawn {
            placed.shapes.extend(rows.shapes.iter().cloned());
        }
        placed.native_rows = buffa::MessageField::some(rows);
    }
    if !shapes {
        placed.shapes.clear();
    }
    placed.abutting = abutting.iter().map(|&a| EnumValue::from(a)).collect();
    let g = cleared(&mut m);
    g.nodes = vec![
        boundary("bt", "m2", BoundarySide::TOP),
        boundary("br", "m2", BoundarySide::RIGHT),
        boundary("bl", "m2", BoundarySide::LEFT),
        boundary("bb", "m2", BoundarySide::BOTTOM),
        junction("x", "m2", false),
        junction("y", "m2", false),
    ];
    m
}

#[test]
fn the_cells_edges_hold_the_pads_and_what_is_drawn_and_refuse_what_they_cant_read() {
    use circuit_rust_proto::ledare::port::Edge::{LEFT as AT_LEFT, TOP as AT_TOP};
    let pad = |name: &str| (name.to_string(), vec![s("m2", -70, -70, 70, 70)]);
    let caps = ordered(vec![
        pad("bt"),
        pad("br"),
        (
            "x".to_string(),
            vec![s("m1", -100, -100, 100, 100), s("m2", -50, -200, 50, 200)],
        ),
        ("y".to_string(), vec![]),
        pad("bl"),
        pad("bb"),
    ]);
    let options = ordered(vec![(
        "x".to_string(),
        vec![
            vec![s("m1", -150, -100, 150, 100)],
            vec![s("m2", -50, -300, 50, 300)],
            vec![],
        ],
    )]);
    let both = [AT_TOP, AT_LEFT];
    let mut lines = Vec::new();
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        // Name, frames, shapes, abutting, a frame of no row, its shapes
        // undrawn; the boundaries; with rows; with options; the extent kept.
        type Case<'a> = (
            bool,
            bool,
            &'a [circuit_rust_proto::ledare::port::Edge],
            bool,
            bool,
            &'a [&'a str],
            bool,
            bool,
            bool,
        );
        let cases: [Case; 11] = [
            (
                false,
                true,
                &both,
                false,
                false,
                &["bt", "br"],
                false,
                false,
                true,
            ),
            (
                false,
                true,
                &both,
                false,
                false,
                &["bt", "br", "bl"],
                false,
                true,
                true,
            ),
            (
                false,
                true,
                &both,
                false,
                false,
                &["bt", "bb"],
                true,
                false,
                true,
            ),
            (
                false,
                true,
                &[],
                false,
                false,
                &["bt", "br", "bb", "bl"],
                true,
                true,
                true,
            ),
            (
                true,
                true,
                &both,
                false,
                false,
                &["bt", "bb", "bl", "br"],
                true,
                false,
                true,
            ),
            (
                true,
                true,
                &[],
                false,
                false,
                &["bt", "bb", "bl", "br"],
                true,
                true,
                true,
            ),
            (
                false,
                false,
                &both,
                false,
                false,
                &["bt"],
                false,
                false,
                false,
            ),
            (
                false,
                false,
                &both,
                false,
                false,
                &["bt"],
                false,
                false,
                true,
            ),
            (true, true, &both, true, false, &["bb"], true, false, true),
            (true, true, &both, false, true, &["bt"], true, false, true),
            (false, true, &both, false, false, &[], false, false, true),
        ];
        for (frames, shapes, abutting, empty, undrawn, sides, with_rows, with_options, extent) in
            cases
        {
            let mut m = edges_request(pdk, frames, shapes, abutting, empty, undrawn);
            if !extent {
                m.placed.get_or_insert_default().extent = buffa::MessageField::none();
            }
            let r = request(&m);
            let nodes = nodes_of(&r);
            let bounds: Vec<&Boundary> = sides
                .iter()
                .map(|b| match &nodes.get(*b).expect("a boundary").kind {
                    Some(Kind::Boundary(b)) => &**b,
                    _ => unreachable!(),
                })
                .collect();
            let rows = if with_rows {
                r.placed.native_rows.as_ref()
            } else {
                None
            };
            let rows_at = rows.map(|rows| {
                let mut at = Ordered::new();
                for x in &rows.rows {
                    at.insert(format!("$row.{}", x.name), x.offset);
                }
                for f in &rows.frames {
                    at.insert(format!("$frame.{}", f.name), f.offset);
                }
                at
            });
            let mut calls: Vec<(String, usize, Wide)> = Vec::new();
            let mut record = |n: &str, k: usize, d: Wide| calls.push((n.to_string(), k, d));
            let mut cs = constraints(&[]);
            lines.push("--".to_string());
            if let Err(e) = edges(
                &r,
                &mut cs,
                &caps,
                &bounds,
                rows,
                rows_at.as_ref(),
                with_options.then_some(&options),
                if with_options {
                    Some(&mut record)
                } else {
                    None
                },
                // The edges that the boundaries reach; the box is
                // `the_cells_box_...`'s.
                false,
                &tech,
            ) {
                lines.push(failure(&e));
            }
            lines.extend(state(&cs));
            lines.extend(
                calls
                    .iter()
                    .map(|(n, k, d)| format!("option {n} {k}: {}", w(d))),
            );
        }
    }
    check(&lines, EDGES);
}

#[test]
fn the_cells_box_holds_the_pads_and_what_is_drawn_beyond_the_reached_edges() {
    // The cell's box (`CELL_BOX`), the lengths' level's: at or beyond every
    // node's pads, by option where a choice gives them, and every shape
    // drawn before, the rows' moving with their rows; beyond each edge that
    // a boundary reaches, with no margin where the cell abuts, as that edge
    // keeps it; where nothing is drawn, the rows' envelopes; none where
    // nothing bounds it, nor in a pass that doesn't read it (`boxed`).
    use circuit_rust_proto::ledare::port::Edge::{LEFT as AT_LEFT, TOP as AT_TOP};
    let pad = |name: &str| (name.to_string(), vec![s("m2", -70, -70, 70, 70)]);
    let caps = ordered(vec![
        pad("bt"),
        (
            "x".to_string(),
            vec![s("m1", -100, -100, 100, 100), s("m2", -50, -200, 50, 200)],
        ),
        ("y".to_string(), vec![]),
        pad("bl"),
    ]);
    let options = ordered(vec![(
        "x".to_string(),
        vec![
            vec![s("m1", -150, -100, 150, 100)],
            vec![s("m2", -50, -300, 50, 300)],
        ],
    )]);
    let both = [AT_TOP, AT_LEFT];
    let nothing: Ordered<String, Vec<Shape>> = Ordered::new();
    let mut lines = Vec::new();
    let tech = tech("gf180mcuD");
    // Name, the pads, frames, shapes drawn, abutting, the boundaries, with
    // rows, with options, boxed.
    type Case<'a> = (
        &'a str,
        &'a Ordered<String, Vec<Shape>>,
        bool,
        bool,
        &'a [circuit_rust_proto::ledare::port::Edge],
        &'a [&'a str],
        bool,
        bool,
        bool,
    );
    let cases: [Case; 8] = [
        (
            "pads alone",
            &caps,
            false,
            false,
            &[],
            &[],
            false,
            false,
            true,
        ),
        (
            "pads by option",
            &caps,
            false,
            false,
            &[],
            &[],
            false,
            true,
            true,
        ),
        (
            "beyond the reached edges, abutting there",
            &caps,
            false,
            true,
            &both,
            &["bt", "bl"],
            true,
            false,
            true,
        ),
        ("frames", &caps, true, true, &[], &[], true, false, true),
        (
            "frames undrawn",
            &nothing,
            true,
            false,
            &[],
            &[],
            true,
            false,
            true,
        ),
        (
            "drawn alone",
            &nothing,
            false,
            true,
            &[],
            &[],
            false,
            false,
            true,
        ),
        (
            "nothing",
            &nothing,
            false,
            false,
            &[],
            &[],
            false,
            false,
            true,
        ),
        (
            "not boxed",
            &caps,
            false,
            true,
            &both,
            &["bt"],
            true,
            false,
            false,
        ),
    ];
    for (name, pads, frames, shapes, abutting, sides, with_rows, with_options, boxed) in cases {
        let mut m = edges_request("gf180mcuD", frames, shapes, abutting, false, false);
        if !shapes {
            m.placed.get_or_insert_default().extent = buffa::MessageField::none();
        }
        let r = request(&m);
        let nodes = nodes_of(&r);
        let bounds: Vec<&Boundary> = sides
            .iter()
            .map(|b| match &nodes.get(*b).expect("a boundary").kind {
                Some(Kind::Boundary(b)) => &**b,
                _ => unreachable!(),
            })
            .collect();
        let rows = if with_rows {
            r.placed.native_rows.as_ref()
        } else {
            None
        };
        let rows_at = rows.map(|rows| {
            let mut at = Ordered::new();
            for x in &rows.rows {
                at.insert(format!("$row.{}", x.name), x.offset);
            }
            for f in &rows.frames {
                at.insert(format!("$frame.{}", f.name), f.offset);
            }
            at
        });
        let mut calls: Vec<(String, usize, Wide)> = Vec::new();
        let mut record = |n: &str, k: usize, d: Wide| calls.push((n.to_string(), k, d));
        let mut cs = constraints(&[]);
        lines.push(format!("-- {name}"));
        edges(
            &r,
            &mut cs,
            pads,
            &bounds,
            rows,
            rows_at.as_ref(),
            with_options.then_some(&options),
            if with_options {
                Some(&mut record)
            } else {
                None
            },
            boxed,
            &tech,
        )
        .expect("the edges");
        let of_box = |d: &Wide| d.before.starts_with("$box.") || d.after.starts_with("$box.");
        lines.push(format!("cell_box: {}", terms_text(&cs.cell_box)));
        lines.extend(state(&cs).into_iter().filter(|l| l.contains("$box.")));
        lines.extend(
            calls
                .iter()
                .filter(|(_, _, d)| of_box(d))
                .map(|(n, k, d)| format!("option {n} {k}: {}", w(d))),
        );
    }
    check(&lines, BOX);
}

/// Native rows of two rows, upper at offset 1600 above lower at 400, the
/// top row first, as rows are listed; in one frame, `f`, at offset 0,
/// whose shapes are `framed`'s, where it is given.
fn two_rows(framed: Option<&Shape>) -> Rows {
    let row = |name: &str, offset: i64| lowered_rows::Row {
        name: name.into(),
        offset,
        envelope: Rect::new(-1000, offset, 1000, offset + 800),
        frame: if framed.is_some() { "f" } else { "" }.into(),
        rail: None,
        contacts: Vec::new(),
        clearance: 0,
        markers: Vec::new(),
    };
    let frames: Vec<lowered_rows::Frame> = framed
        .map(|well| lowered_rows::Frame {
            name: "f".into(),
            rows: vec!["upper".into(), "lower".into()],
            offset: 0,
            envelope: Rect::new(-1000, 400, 1000, 2400),
            extent: well.rect,
            shapes: vec![well.clone()],
            cells: Vec::new(),
            fill_markers: Vec::new(),
            bridges: Vec::new(),
            device_class: String::new(),
        })
        .into_iter()
        .collect();
    Rows {
        rows: vec![row("upper", 1600), row("lower", 400)],
        frames,
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners: Ordered::new(),
        edges: Ordered::new(),
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::default(),
        stated: Vec::new(),
        frame_gaps: Vec::new(),
        align: None,
        shapes: framed.into_iter().cloned().collect(),
        matched_groups: Vec::new(),
        placed_channels: Vec::new(),
    }
}

#[test]
fn the_cells_top_edge_moves_with_the_top_row_and_its_bottom_edge_with_the_bottom_row() {
    // A well drawn before the routing spans both rows, from y = 50 to 2450,
    // so the cell's edges move with the rows: the top edge with the top
    // row, upper at 1600, and the bottom edge with the bottom row, lower at
    // 400. Boundaries at the top and the bottom name the sides. No node has
    // pads, so the edges hold only what is drawn. The cell abuts nowhere,
    // so no margins apply. The top edge stands 2450 - 1600 = 850 above
    // upper's offset: $top >= $row.upper + 850. The bottom edge stands
    // 50 - 400 = -350 above lower's: $bottom <= $row.lower - 350, held as
    // $row.lower >= $bottom + 350. The sides come in order, bottom before
    // top. Taking the top from the last row would give $row.lower -> $top
    // 2050, and the bottom from the first row $bottom -> $row.upper 1550.
    // In a stack, the reach is the drawn extent's. In a frame it is the
    // frame's extent's, which here is the same well, and the frame's top
    // and bottom rows, its first and last, are upper and lower again.
    let tech = tech("gf180mcuD");
    let well = Shape::new("nwell", Rect::new(-1200, 50, 1200, 2450), "");
    let boundary = |name: &str, side: BoundarySide| Boundary {
        name: name.into(),
        layer: "m2".into(),
        side: EnumValue::from(side),
        ..Default::default()
    };
    let (top, bottom) = (
        boundary("bt", BoundarySide::TOP),
        boundary("bb", BoundarySide::BOTTOM),
    );
    let mut r = request(&first("gf180mcuD"));
    r.placed.shapes = vec![well.clone()];
    r.placed.extent = Some(well.rect);
    r.placed.abutting.clear();
    for (framed, what) in [(None, "shapes"), (Some(&well), "frame f's shapes")] {
        let rows = two_rows(framed);
        let mut rows_at = Ordered::new();
        for x in &rows.rows {
            rows_at.insert(format!("$row.{}", x.name), x.offset);
        }
        for f in &rows.frames {
            rows_at.insert(format!("$frame.{}", f.name), f.offset);
        }
        let mut cs = constraints(&[]);
        edges(
            &r,
            &mut cs,
            &Ordered::new(),
            &[&top, &bottom],
            Some(&rows),
            Some(&rows_at),
            None,
            None,
            true,
            &tech,
        )
        .expect("the edges");
        // The box's top and bottom move with the rows as the cell's edges
        // do; its sides stay where they are.
        let stated: Vec<(&str, &str, i64, &str)> = cs
            .edges
            .iter()
            .filter(|e| {
                e.reason.starts_with(what)
                    && (e.reason.ends_with("top edge") || e.reason.ends_with("bottom edge"))
            })
            .map(|e| {
                (
                    e.before.as_str(),
                    e.after.as_str(),
                    e.distance,
                    e.reason.as_str(),
                )
            })
            .collect();
        let reason =
            |whose: &str, side: &str| format!("{what} drawn before within the {whose} {side} edge");
        let (below, above) = (reason("cell's", "bottom"), reason("cell's", "top"));
        let (box_below, box_above) = (
            reason("cell's box's", "bottom"),
            reason("cell's box's", "top"),
        );
        assert_eq!(
            stated,
            vec![
                ("$bottom", "$row.lower", 350, below.as_str()),
                ("$row.upper", "$top", 850, above.as_str()),
                ("$box.bottom", "$row.lower", 350, box_below.as_str()),
                ("$row.upper", "$box.top", 850, box_above.as_str()),
            ],
            "{what}"
        );
    }
}

// ---------------------------------------------------------------------------
// The orders' differences.

// ---------------------------------------------------------------------------
// The accesses' bounds.

#[test]
fn an_accesss_landing_is_bounded_by_the_native_metal_in_its_lane() {
    let mut lines = Vec::new();
    let window = shape("m1", (-1200, -800, -800, 1200), "x");
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        let x = |layer: &str, r: (i64, i64, i64, i64)| shape(layer, r, "x");
        let base_caps = ordered(vec![
            ("pa".to_string(), vec![x("m1", (-200, -70, 200, 70))]),
            (
                "L".to_string(),
                vec![
                    x("m1", (-100, -100, 100, 100)),
                    x("m2", (-80, -130, 80, 130)),
                ],
            ),
            ("L2".to_string(), vec![x("m1", (-90, -200, 90, 200))]),
            ("j".to_string(), vec![]),
        ]);
        let drawn = vec![
            shape("m1", (-1150, -2000, -950, -1500), "y"),
            shape("m1", (-1150, 1600, -950, 1700), "y"),
            shape("m1", (-1150, 1600, -950, 1700), "w"),
            shape("m1", (-1150, 1800, -950, 2000), "a"),
            shape("m1", (-3000, 0, -2800, 100), "z"),
            shape("m1", (-1105, -1300, -1050, -1200), "x"),
            shape("m1", (-1300, -1300, -800, -1200), "x"),
            shape("m1", (-1150, -2500, -950, -1500), "b"),
        ];
        let acc = |pin: &str, landing: &str, envelope: &[&str]| NativeAccess {
            name: "acc".into(),
            pin: pin.into(),
            landing: landing.into(),
            side: EnumValue::from(AccessSide::UP),
            envelope: envelope.iter().map(|e| e.to_string()).collect(),
            ..Default::default()
        };
        let nodes_list = vec![
            pin("pa", "pa"),
            via_node("L", "m1", "m2"),
            via_node("L2", "m1", "m2"),
            junction("j", "m1", false),
        ];
        let escape = seg("e", "m1", "pa", "L", UP, 0);
        // Name, the access, the escape, the placed shapes, the drawn shapes,
        // the pads; the envelope's equality, a proof, `only`, a choice, `capsf`.
        let mut lanes_of = Vec::new();
        let covering = vec![x("m1", (-1300, -900, -700, 1300))];
        // The escape's end wider than the window, 600 nm across 400 nm.
        let wider = {
            let mut caps = base_caps.clone();
            caps.insert("pa".to_string(), vec![x("m1", (-300, -70, 300, 70))]);
            caps
        };
        type Case = (
            NativeAccess,
            Segment,
            Vec<Shape>,
            Vec<Shape>,
            Ordered<String, Vec<Shape>>,
            bool,
            Option<i64>,
            Option<&'static str>,
            bool,
            bool,
        );
        let cases: Vec<Case> = vec![
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                Some("acc"),
                true,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                true,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                true,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                Some(5000),
                None,
                false,
                false,
            ),
            (
                acc("pz", "L", &[]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "j", &[]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                vec![shape("m1", (-1300, -900, -700, 1300), "q")],
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                seg("e", "m1", "pa", "L", DOWN, 0),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                wider,
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["j"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                drawn.clone(),
                base_caps.clone(),
                false,
                None,
                None,
                false,
                false,
            ),
            (
                acc("pa", "L", &["L2"]),
                escape.clone(),
                covering.clone(),
                vec![shape("m1", (-1150, 0, -1100, 100), "y")],
                base_caps.clone(),
                true,
                None,
                None,
                false,
                false,
            ),
        ];
        for (access, escape, placed, drawn, caps, equal, proof, only, choice, capsf) in cases {
            let graph = Graph {
                nodes: nodes_list.clone(),
                segments: vec![escape],
                accesses: vec![access],
                ..Default::default()
            };
            let nodes = ordered(
                graph
                    .nodes
                    .iter()
                    .map(|n| (proofs::name(n).to_string(), n.clone()))
                    .collect(),
            );
            lanes_of.push((
                graph, nodes, placed, drawn, caps, equal, proof, only, choice, capsf,
            ));
        }
        let none = Ordered::new();
        let spaced = Asked::default();
        for (graph, nodes, placed, drawn, caps, equal, proof, only, choice, capsf) in &lanes_of {
            let mut drawn_by_layer: Ordered<String, Vec<Shape>> = Ordered::new();
            for s in drawn {
                drawn_by_layer
                    .setdefault(s.layer.clone(), Vec::new)
                    .push(s.clone());
            }
            let lanes = Lanes {
                tech: &tech,
                graph,
                nodes,
                caps: caps.clone(),
                access_choice: if *choice {
                    ordered(vec![("acc".to_string(), vec![])])
                } else {
                    Ordered::new()
                },
                placed_shapes: placed,
                placed_terminals: ordered(vec![("pa".to_string(), window.clone())]),
                pin_sites: Ordered::new(),
                pin_orient_alts: Ordered::new(),
                drawn_by_layer,
                spaced: &spaced,
                shape_rows: &none,
                shape_tops: &none,
                shape_frames: &none,
                pin_frames: Box::leak(Box::new(Ordered::new())),
                pin_rows: Box::leak(Box::new(Ordered::new())),
                rows_at: &Ordered::new(),
            };
            let mut proofs_cs = constraints(&[]);
            if *equal {
                proofs_cs
                    .equal("L.y", "L2.y", "on the track", &[], "")
                    .expect("added");
            }
            if let Some(far) = proof {
                proofs_cs
                    .add("$zero", "L.y", (*far).into(), "far up", &[], "")
                    .expect("added");
            }
            let bigger = |n: &str| -> Vec<Shape> {
                let mut found = caps.get(n).expect("a node's pads").clone();
                if n == "L" {
                    found.push(x("m2", (-300, -300, 300, 300)));
                }
                found
            };
            lines.push("--".to_string());
            match access_bounds(
                &lanes,
                &mut proofs_cs,
                if *capsf { Some(&bigger) } else { None },
                *only,
            ) {
                Ok((edges, bounds)) => {
                    lines.extend(edges.iter().map(w));
                    for b in bounds {
                        let o = &b.obstacle;
                        let side = match b.side {
                            BoundSide::Above => "above",
                            BoundSide::Below => "below",
                            BoundSide::Left => "left",
                            BoundSide::Right => "right",
                        };
                        lines.push(format!(
                            "bound {} {} {} ({}, {}, {}, {}) {side} {}",
                            b.access,
                            o.layer,
                            o.net,
                            o.rect.x0,
                            o.rect.y0,
                            o.rect.x1,
                            o.rect.y1,
                            b.limit
                        ));
                    }
                }
                Err(e) => lines.push(failure(&e)),
            }
        }
    }
    check(&lines, ACCESS_BOUNDS);
}

/// A bound as the recorded answers write it.
fn bound_line(b: &AccessBound) -> String {
    let o = &b.obstacle;
    let side = match b.side {
        BoundSide::Above => "above",
        BoundSide::Below => "below",
        BoundSide::Left => "left",
        BoundSide::Right => "right",
    };
    format!(
        "bound {} {} {} ({}, {}, {}, {}) {side} {}",
        b.access, o.layer, o.net, o.rect.x0, o.rect.y0, o.rect.x1, o.rect.y1, b.limit
    )
}

/// The graph of one access up from the pin pa to the via L, as
/// `wide_lanes` reads it.
fn wide_graph() -> Graph {
    Graph {
        nodes: vec![pin("pa", "pa"), via_node("L", "m1", "m2")],
        segments: vec![seg("e", "m1", "pa", "L", UP, 0)],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "L".into(),
            side: EnumValue::from(AccessSide::UP),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The lanes of `wide_graph`'s access from the native m1 `window` of the
/// net x, which its own metal covers (`placed`), the escape's end 200 nm
/// wide and the landing's pad 300 nm, with the metal `drawn`, which moves
/// with the frames that `shape_frames` names, the pin's frame from
/// `pin_frames`, at `rows_at`.
#[allow(clippy::too_many_arguments)]
fn wide_lanes<'a>(
    tech: &'a Tech,
    graph: &'a Graph,
    nodes: &'a Ordered<String, Node>,
    window: &Shape,
    placed: &'a [Shape],
    drawn: &[Shape],
    shape_frames: &'a Ordered<Shape, String>,
    pin_frames: &'a Ordered<String, String>,
    rows_at: &'a Ordered<String, i64>,
    spaced: &'a Asked,
) -> Lanes<'a> {
    Lanes {
        tech,
        graph,
        nodes,
        caps: ordered(vec![
            (
                "pa".to_string(),
                vec![shape("m1", (-100, -100, 100, 100), "x")],
            ),
            (
                "L".to_string(),
                vec![shape("m1", (-150, -150, 150, 150), "x")],
            ),
        ]),
        access_choice: Ordered::new(),
        placed_shapes: placed,
        placed_terminals: ordered(vec![("pa".to_string(), window.clone())]),
        pin_sites: Ordered::new(),
        pin_orient_alts: Ordered::new(),
        drawn_by_layer: ordered(vec![("m1".to_string(), drawn.to_vec())]),
        spaced,
        shape_rows: Box::leak(Box::new(Ordered::new())),
        shape_tops: Box::leak(Box::new(Ordered::new())),
        shape_frames,
        pin_frames,
        pin_rows: Box::leak(Box::new(Ordered::new())),
        rows_at,
    }
}

#[test]
fn a_wide_windows_landing_is_bounded_beside_it_to_the_part_of_its_lane_left_clear() {
    // A window 2 um wide, whose escape's end, 200 nm wide, holds the
    // landing's point anywhere from x = 100 to 1900, its pad 300 nm wide
    // sweeping the lane from -50 to 2050. Metal of another net beside the
    // window that leaves one side of it clear bounds the landing to that
    // side, right of metal on the lane's left and left of that on its
    // right, whatever the order drawn; metal below the window that the part
    // left clear doesn't reach bounds nothing, and metal that leaves no
    // part, or two, is refused, as is metal across all of it. Metal of the
    // access's own net below the window bounds it where the landing joins
    // it at some x by less than its least width, and not where it joins it
    // wholly everywhere, or where a fixed lane's landing does.
    let mut lines = Vec::new();
    let graph = wide_graph();
    let nodes = nodes_of_graph(&graph);
    let spaced = Asked::default();
    let none = Ordered::new();
    let no_pins = Ordered::new();
    let wide = shape("m1", (0, 0, 2000, 400), "x");
    let fixed = shape("m1", (0, 0, 200, 400), "x");
    let on_left = shape("m1", (-300, 100, -100, 300), "y");
    let on_right = shape("m1", (2100, 100, 2300, 300), "z");
    let below = shape("m1", (2150, -800, 2400, -500), "q");
    let cases: Vec<(&str, &Shape, Vec<Shape>)> = vec![
        ("nothing beside", &wide, vec![]),
        ("left", &wide, vec![on_left.clone()]),
        ("right", &wide, vec![on_right.clone()]),
        ("both", &wide, vec![on_left.clone(), on_right.clone()]),
        (
            "both, the other order",
            &wide,
            vec![on_right.clone(), on_left.clone()],
        ),
        ("below, alone", &wide, vec![below.clone()]),
        (
            "below, past the right",
            &wide,
            vec![below.clone(), on_right.clone()],
        ),
        (
            "closed",
            &wide,
            vec![
                shape("m1", (-300, 100, 900, 300), "y"),
                shape("m1", (1100, 100, 2300, 300), "z"),
            ],
        ),
        (
            "split",
            &wide,
            vec![shape("m1", (800, 100, 1000, 300), "y")],
        ),
        (
            "across",
            &wide,
            vec![shape("m1", (-100, 100, 2100, 300), "y")],
        ),
        (
            "own, joined everywhere",
            &wide,
            vec![shape("m1", (-300, -800, 2300, -500), "x")],
        ),
        (
            "own, joined by less somewhere",
            &wide,
            vec![shape("m1", (-200, -800, 400, -500), "x")],
        ),
        (
            "own, a fixed lane joined",
            &fixed,
            vec![shape("m1", (-200, -800, 400, -500), "x")],
        ),
        (
            "own, a fixed lane joined by less",
            &fixed,
            vec![shape("m1", (-200, -800, 0, -500), "x")],
        ),
    ];
    for pdk in ["sky130A", "gf180mcuD"] {
        let tech = tech(pdk);
        for (label, window, drawn) in &cases {
            lines.push(format!("-- {pdk}: {label}"));
            let placed = vec![(*window).clone()];
            let at = Ordered::new();
            let lanes = wide_lanes(
                &tech, &graph, &nodes, window, &placed, drawn, &none, &no_pins, &at, &spaced,
            );
            match access_bounds(&lanes, &mut constraints(&[]), None, None) {
                Ok((edges, bounds)) => {
                    lines.extend(edges.iter().map(w));
                    lines.extend(bounds.iter().map(bound_line));
                }
                Err(e) => lines.push(failure(&e)),
            }
        }
    }
    check(&lines, WIDE_ACCESS_BOUNDS);
}

#[test]
fn a_landings_bound_beside_its_window_is_held_moved_with_its_obstacles_frame() {
    // The decide pass reads the access's bounds left of native metal on the
    // lane's right and right of that on its left, beside its wide window,
    // which moves with the frame f; where the frame stands 200 nm right, the
    // draw pass holds them moved as much in x, from the frame's offset, as
    // reading them again there does.
    let tech = tech("sky130A");
    let graph = wide_graph();
    let nodes = nodes_of_graph(&graph);
    let spaced = Asked::default();
    let window = shape("m1", (0, 0, 2000, 400), "x");
    let placed = vec![window.clone()];
    let read_at = |obstacles: &[Shape], frame: i64| {
        let frames = ordered(
            obstacles
                .iter()
                .map(|o| (o.clone(), "$frame.f".to_string()))
                .collect(),
        );
        (frames, ordered(vec![("$frame.f".to_string(), frame)]))
    };
    let space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1 drawn space");
    let obstacles = [
        shape("m1", (-300, 100, -100, 300), "y"),
        shape("m1", (2100, 100, 2300, 300), "z"),
    ];
    let (frames, at) = read_at(&obstacles, 300);
    let no_pins = Ordered::new();
    let lanes = wide_lanes(
        &tech, &graph, &nodes, &window, &placed, &obstacles, &frames, &no_pins, &at, &spaced,
    );
    let pinned = [("$frame.f", 300)];
    let (_, bounds) =
        access_bounds(&lanes, &mut constraints(&pinned), None, None).expect("the bounds");
    let read = landing_bounds(&lanes, &bounds);
    assert_eq!(
        read.iter()
            .map(|b| (b.bound.side, b.bound.limit))
            .collect::<Vec<_>>(),
        [
            (BoundSide::Right, -100 + space + 150),
            (BoundSide::Left, 2100 - space - 150)
        ]
    );
    assert!(
        read.iter()
            .all(|b| b.frame == "$frame.f" && b.frame_offset == 300 && b.row == "$zero")
    );
    // The frame placed again 200 nm right: the metal moved with it, and the
    // window, of a row of the frame, with it.
    let moved = obstacles.clone().map(|o| Shape {
        rect: Rect::new(o.rect.x0 + 200, o.rect.y0, o.rect.x1 + 200, o.rect.y1),
        ..o
    });
    let window = shape("m1", (200, 0, 2200, 400), "x");
    let placed = vec![window.clone()];
    let (frames, at) = read_at(&moved, 500);
    let again = wide_lanes(
        &tech, &graph, &nodes, &window, &placed, &moved, &frames, &no_pins, &at, &spaced,
    );
    let (held_edges, held) = held_bounds(&again, &read).expect("the bounds held");
    assert_eq!(
        held.iter()
            .map(|b| (b.obstacle.clone(), b.side, b.limit))
            .collect::<Vec<_>>(),
        [
            (moved[0].clone(), BoundSide::Right, 100 + space + 150),
            (moved[1].clone(), BoundSide::Left, 2300 - space - 150)
        ]
    );
    let pinned = [("$frame.f", 500)];
    let (again_edges, again_bounds) =
        access_bounds(&again, &mut constraints(&pinned), None, None).expect("the bounds");
    assert_eq!(again_bounds, held);
    assert_eq!(
        again_edges.iter().map(w).collect::<Vec<_>>(),
        held_edges.iter().map(w).collect::<Vec<_>>()
    );
    assert_eq!(
        held_edges.iter().map(w).collect::<Vec<_>>(),
        [
            format!(
                "$frame.f -> L.x -110 'acc: access right of native m1 (y) {}' [acc]",
                moved[0].rect
            ),
            format!(
                "L.x -> $frame.f -1510 'acc: access left of native m1 (z) {}' [acc]",
                moved[1].rect
            ),
        ]
    );
}

#[test]
fn cross_frame_side_bounds_defer_to_solver_and_do_not_prune_vertical_bounds() {
    let tech = tech("sky130A");
    let graph = wide_graph();
    let nodes = nodes_of_graph(&graph);
    let spaced = Asked::default();
    let space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1 drawn space");
    assert_eq!(space, 140);

    // 1. Finding 1: a 280 nm window (landing interval [100, 180] with 200 nm
    // escape pad and 300 nm landing pad) has left obstacle in $frame.left
    // requiring x >= 150 and right obstacle in $frame.right requiring x <= 130
    // + dx. At dx = 0 they cross, but widening $frame.right by 20 nm makes
    // x = 150 feasible: emit both frame-relative bounds instead of refusing.
    let narrow = shape("m1", (0, 0, 280, 400), "x");
    let placed_narrow = vec![narrow.clone()];
    let left_obs = shape("m1", (-340, 100, -140, 300), "y");
    let right_obs = shape("m1", (420, 100, 620, 300), "z");
    let drawn_narrow = vec![left_obs.clone(), right_obs.clone()];
    let cross_frames = ordered(vec![
        (narrow.clone(), "$frame.left".to_string()),
        (left_obs.clone(), "$frame.left".to_string()),
        (right_obs.clone(), "$frame.right".to_string()),
    ]);
    let at = ordered(vec![
        ("$frame.left".to_string(), 0),
        ("$frame.right".to_string(), 0),
    ]);
    let left_pin = ordered(vec![("pa".to_string(), "$frame.left".to_string())]);
    let lanes = wide_lanes(
        &tech,
        &graph,
        &nodes,
        &narrow,
        &placed_narrow,
        &drawn_narrow,
        &cross_frames,
        &left_pin,
        &at,
        &spaced,
    );
    let (edges, bounds) =
        access_bounds(&lanes, &mut constraints(&[]), None, None).expect("cross-frame bounds");
    assert_eq!(
        bounds.iter().map(|b| (b.side, b.limit)).collect::<Vec<_>>(),
        [(BoundSide::Right, 150), (BoundSide::Left, 130)]
    );
    // Solving with $frame.left = 0 and $frame.right free requires
    // $frame.right >= 20, and at $frame.right = 20 places L.x = 150 uniquely.
    let mut cs = constraints(&[("$frame.left", 0)]);
    cs.add("$zero", "$frame.right", 0, "non-negative", &[], "")
        .expect("add");
    cs.add("$frame.left", "L.x", 100, "window low", &[], "")
        .expect("add");
    cs.add("L.x", "$frame.left", -180, "window high", &[], "")
        .expect("add");
    for e in &edges {
        cs.add(&e.before, &e.after, e.distance, &e.reason, &[], "")
            .expect("add");
    }
    assert_eq!(
        cs.distance("$zero", "$frame.right").expect("dist"),
        Some(20)
    );
    cs.add("$frame.right", "$zero", -20, "at +20 nm", &[], "")
        .expect("add");
    assert_eq!(cs.distance("$zero", "L.x").expect("low"), Some(150));
    assert_eq!(cs.distance("L.x", "$zero").expect("high"), Some(-150));

    // Same two obstacles in the SAME frame ($frame.left) cannot separate: still
    // refused as Error::Geometry.
    let same_frames = ordered(vec![
        (narrow.clone(), "$frame.left".to_string()),
        (left_obs.clone(), "$frame.left".to_string()),
        (right_obs.clone(), "$frame.left".to_string()),
    ]);
    let same_lanes = wide_lanes(
        &tech,
        &graph,
        &nodes,
        &narrow,
        &placed_narrow,
        &drawn_narrow,
        &same_frames,
        &left_pin,
        &at,
        &spaced,
    );
    let err = access_bounds(&same_lanes, &mut constraints(&[]), None, None)
        .expect_err("same-frame crossed bounds must refuse");
    assert!(
        matches!(err, Error::Geometry(ref s) if s.contains("no room between them")),
        "unexpected error: {err:?}"
    );

    // A single cross-frame obstacle to the right that covers [100, 180] at
    // dx = 0 (e.g. x0 = 300 >= 280 -> left_most = 10 < 100) also emits a Left
    // bound rather than refusing at dx = 0.
    let close_right = shape("m1", (300, 100, 500, 300), "z");
    let close_frames = ordered(vec![
        (narrow.clone(), "$frame.left".to_string()),
        (close_right.clone(), "$frame.right".to_string()),
    ]);
    let close_lanes = wide_lanes(
        &tech,
        &graph,
        &nodes,
        &narrow,
        &placed_narrow,
        std::slice::from_ref(&close_right),
        &close_frames,
        &left_pin,
        &at,
        &spaced,
    );
    let (_, close_bounds) =
        access_bounds(&close_lanes, &mut constraints(&[]), None, None).expect("cross-frame left");
    assert_eq!(
        close_bounds
            .iter()
            .map(|b| (b.side, b.limit))
            .collect::<Vec<_>>(),
        [(BoundSide::Left, 10)]
    );

    // 2. Finding 2: [0, 2000] window in $frame.left, right obstacle at
    // x = 2140 in $frame.right (caps x <= 1850 at dx = 0), same-net metal above
    // window starting at x = 2020 in $frame.left. Because the right obstacle is
    // in another frame ($frame.right) and can move 50 nm right, the same-net
    // metal above the window must NOT be pruned.
    let wide = shape("m1", (0, 0, 2000, 400), "x");
    let placed_wide = vec![wide.clone()];
    let cross_right = shape("m1", (2140, 100, 2340, 300), "z");
    let above_own = shape("m1", (2020, 800, 2400, 1000), "x");
    let drawn_wide = vec![cross_right.clone(), above_own.clone()];
    let wide_cross_frames = ordered(vec![
        (wide.clone(), "$frame.left".to_string()),
        (cross_right.clone(), "$frame.right".to_string()),
        (above_own.clone(), "$frame.left".to_string()),
    ]);
    let wide_cross_lanes = wide_lanes(
        &tech,
        &graph,
        &nodes,
        &wide,
        &placed_wide,
        &drawn_wide,
        &wide_cross_frames,
        &left_pin,
        &at,
        &spaced,
    );
    let (_, wide_cross_bounds) =
        access_bounds(&wide_cross_lanes, &mut constraints(&[]), None, None)
            .expect("cross-frame vertical kept");
    assert_eq!(
        wide_cross_bounds
            .iter()
            .map(|b| (b.side, b.limit))
            .collect::<Vec<_>>(),
        [(BoundSide::Below, 510), (BoundSide::Left, 1850)]
    );

    // When all three (pin, right obstacle, and vertical metal) are in the SAME
    // frame, they move rigidly together so pruning the vertical metal is sound.
    let wide_same_frames = ordered(vec![
        (wide.clone(), "$frame.left".to_string()),
        (cross_right.clone(), "$frame.left".to_string()),
        (above_own.clone(), "$frame.left".to_string()),
    ]);
    let wide_same_lanes = wide_lanes(
        &tech,
        &graph,
        &nodes,
        &wide,
        &placed_wide,
        &drawn_wide,
        &wide_same_frames,
        &left_pin,
        &at,
        &spaced,
    );
    let (_, wide_same_bounds) = access_bounds(&wide_same_lanes, &mut constraints(&[]), None, None)
        .expect("same-frame vertical pruned");
    assert_eq!(
        wide_same_bounds
            .iter()
            .map(|b| (b.side, b.limit))
            .collect::<Vec<_>>(),
        [(BoundSide::Left, 1850)]
    );

    // 3. Round-2 P1: access_lane must read the pin's frame from `pin_frames`
    // (same as `window`), not from whichever covering shape happens to appear
    // first in `placed_shapes`. A pin in `$frame.right` with landing interval
    // `[100, 180]` covered by both a fixed bar (`$zero`) and a frame-owned bar
    // (`$frame.right`), beside a fixed left obstacle requiring `L.x >= 200`,
    // must emit the cross-frame Right bound and solve with `$frame.right >= 20`
    // in BOTH cover orders.
    let fixed_cover = shape("m1", (-10, -10, 290, 410), "x");
    let frame_cover = narrow.clone();
    let fixed_left = shape("m1", (-290, 100, -90, 300), "y");
    let cover_shape_frames = ordered(vec![(frame_cover.clone(), "$frame.right".to_string())]);
    let right_pin = ordered(vec![("pa".to_string(), "$frame.right".to_string())]);
    for covers in [
        vec![fixed_cover.clone(), frame_cover.clone()],
        vec![frame_cover.clone(), fixed_cover.clone()],
    ] {
        let lanes = wide_lanes(
            &tech,
            &graph,
            &nodes,
            &narrow,
            &covers,
            std::slice::from_ref(&fixed_left),
            &cover_shape_frames,
            &right_pin,
            &at,
            &spaced,
        );
        let (edges, bounds) =
            access_bounds(&lanes, &mut constraints(&[]), None, None).expect("cover-order bound");
        assert_eq!(
            bounds.iter().map(|b| (b.side, b.limit)).collect::<Vec<_>>(),
            [(BoundSide::Right, 200)]
        );
        let mut cs = constraints(&[]);
        cs.add("$zero", "$frame.right", 0, "non-negative", &[], "")
            .expect("add");
        cs.add("$frame.right", "L.x", 100, "window low", &[], "")
            .expect("add");
        cs.add("L.x", "$frame.right", -180, "window high", &[], "")
            .expect("add");
        for e in &edges {
            cs.add(&e.before, &e.after, e.distance, &e.reason, &[], "")
                .expect("add");
        }
        assert_eq!(
            cs.distance("$zero", "$frame.right").expect("dist"),
            Some(20)
        );
        cs.add("$frame.right", "$zero", -20, "at +20 nm", &[], "")
            .expect("add");
        assert_eq!(cs.distance("$zero", "L.x").expect("low"), Some(200));
        assert_eq!(cs.distance("L.x", "$zero").expect("high"), Some(-200));
    }
}

// ---------------------------------------------------------------------------
// The recorded answers.

/// What `correspondences` gives on these cases, recorded.
const CORRESPONDENCES: &str = r#"--
edges:
  a.y -> b.y 0 'cm: mirror_x a, b alike in y' [a, b] 'cm'
  b.y -> a.y 0 'cm: mirror_x a, b alike in y' [a, b] 'cm'
  bl.y -> br.y 0 'cm: mirror_x bl, br alike in y' [bl, br] 'cm'
  br.y -> bl.y 0 'cm: mirror_x bl, br alike in y' [bl, br] 'cm'
  a.x -> b.x 0 'cy: mirror_y a, b alike in x' [a, b] 'cy'
  b.x -> a.x 0 'cy: mirror_y a, b alike in x' [a, b] 'cy'
  bt.x -> bb.x 0 'cy: mirror_y bt, bb alike in x' [bt, bb] 'cy'
  bb.x -> bt.x 0 'cy: mirror_y bt, bb alike in x' [bt, bb] 'cy'
sums:
  a.x*1 b.x*1 $frame.left*-1 [800, 800] 'cm: mirror_x a, b about pa, pb (x)' [a, b, pa, pb]
  s.x*2 $frame.left*-1 [800, 800] 'cm: mirror_x s, its own image, about pa, pb (x)' [s, s, pa, pb]
  bt.x*2 $frame.left*-1 [800, 800] 'cm: mirror_x bt, its own image, about pa, pb (x)' [bt, bt, pa, pb]
  a.y*1 b.y*1 $centre.cy.y*-2 [0, 0] 'cy: mirror_y a, b about their free centre (y)' [a, b]
  a.x*1 b.x*1 $frame.left*-1 [800, 800] 'ch: half_turn a, b about pa, pb (x)' [a, b, pa, pb]
  a.y*1 b.y*1 [80, 80] 'ch: half_turn a, b about pa, pb (y)' [a, b, pa, pb]
  s.x*2 $frame.left*-1 [800, 800] 'ch: half_turn s, its own image, about pa, pb (x)' [s, s, pa, pb]
  s.y*2 [80, 80] 'ch: half_turn s, its own image, about pa, pb (y)' [s, s, pa, pb]
  a.x*1 s.x*1 $centre.cf.x*-2 [0, 0] 'cf: half_turn a, s about their free centre (x)' [a, s]
  a.y*1 s.y*1 $centre.cf.y*-2 [0, 0] 'cf: half_turn a, s about their free centre (y)' [a, s]
objective: 
extent: 
--
LayoutError: cm: correspondence needs pairs and a supported transform
edges:
sums:
objective: 
extent: 
--
LayoutError: : correspondence needs pairs and a supported transform
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: about must name two native pins
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: unknown counterpart a, q
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: bl and bt: a boundary's counterpart under mirror_x is a boundary on the side it mirrors to
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: bl and a: a boundary's counterpart under half_turn is a boundary on the side it mirrors to
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x a, b about pa, pc (x)'
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x s, its own image, about pb, pc (x)'
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x a, b about pa, pd (x)'
edges:
sums:
objective: 
extent: 
--
edges:
  a.y -> b.y 0 'cm: mirror_x a, b alike in y' [a, b] 'cm'
  b.y -> a.y 0 'cm: mirror_x a, b alike in y' [a, b] 'cm'
  bl.y -> br.y 0 'cm: mirror_x bl, br alike in y' [bl, br] 'cm'
  br.y -> bl.y 0 'cm: mirror_x bl, br alike in y' [bl, br] 'cm'
  a.x -> b.x 0 'cy: mirror_y a, b alike in x' [a, b] 'cy'
  b.x -> a.x 0 'cy: mirror_y a, b alike in x' [a, b] 'cy'
  bt.x -> bb.x 0 'cy: mirror_y bt, bb alike in x' [bt, bb] 'cy'
  bb.x -> bt.x 0 'cy: mirror_y bt, bb alike in x' [bt, bb] 'cy'
sums:
  a.x*1 b.x*1 $frame.left*-1 [800, 800] 'cm: mirror_x a, b about pa, pb (x)' [a, b, pa, pb]
  s.x*2 $frame.left*-1 [800, 800] 'cm: mirror_x s, its own image, about pa, pb (x)' [s, s, pa, pb]
  bt.x*2 $frame.left*-1 [800, 800] 'cm: mirror_x bt, its own image, about pa, pb (x)' [bt, bt, pa, pb]
  a.y*1 b.y*1 $centre.cy.y*-2 [0, 0] 'cy: mirror_y a, b about their free centre (y)' [a, b]
  a.x*1 b.x*1 $frame.left*-1 [800, 800] 'ch: half_turn a, b about pa, pb (x)' [a, b, pa, pb]
  a.y*1 b.y*1 [80, 80] 'ch: half_turn a, b about pa, pb (y)' [a, b, pa, pb]
  s.x*2 $frame.left*-1 [800, 800] 'ch: half_turn s, its own image, about pa, pb (x)' [s, s, pa, pb]
  s.y*2 [80, 80] 'ch: half_turn s, its own image, about pa, pb (y)' [s, s, pa, pb]
  a.x*1 s.x*1 $centre.cf.x*-2 [0, 0] 'cf: half_turn a, s about their free centre (x)' [a, s]
  a.y*1 s.y*1 $centre.cf.y*-2 [0, 0] 'cf: half_turn a, s about their free centre (y)' [a, s]
objective: 
extent: 
--
LayoutError: cm: correspondence needs pairs and a supported transform
edges:
sums:
objective: 
extent: 
--
LayoutError: : correspondence needs pairs and a supported transform
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: about must name two native pins
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: unknown counterpart a, q
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: bl and bt: a boundary's counterpart under mirror_x is a boundary on the side it mirrors to
edges:
sums:
objective: 
extent: 
--
LayoutError: cm: bl and a: a boundary's counterpart under half_turn is a boundary on the side it mirrors to
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x a, b about pa, pc (x)'
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x s, its own image, about pb, pc (x)'
edges:
sums:
objective: 
extent: 
--
ConstraintError reflection_grid 'cm: mirror_x a, b about pa, pd (x)'
edges:
sums:
objective: 
extent: "#;

/// What `reach` gives on these cases, recorded.
const REACH: &str = r#"pulls $reach.c1.ra.rb, $reach.c2.rc.p, $reach.c2.rc.p
edges:
sums:
  $reach.c1.ra.rb*1 ra.x*-1 rb.x*1 [0, None] 'c1: ra reaches toward rb (x)' [ra, rb]
  $reach.c1.ra.rb*1 ra.x*1 rb.x*-1 [0, None] 'c1: ra reaches toward rb (x)' [ra, rb]
  $reach.c2.rc.p*1 rc.y*-1 p.y*1 [0, None] 'c2: rc reaches toward p (y)' [rc, p]
  $reach.c2.rc.p*1 rc.y*1 p.y*-1 [0, None] 'c2: rc reaches toward p (y)' [rc, p]
  $reach.c2.rc.p*1 rc.y*-1 p.y*1 [0, None] 'c2: rc reaches toward p (y)' [rc, p]
  $reach.c2.rc.p*1 rc.y*1 p.y*-1 [0, None] 'c2: rc reaches toward p (y)' [rc, p]
objective: $reach.c1.ra.rb=4, $reach.c2.rc.p=2
extent: "#;

/// What `anchors` gives on these cases, recorded.
const ANCHORS: &str = r#"--
r x 833 r: at the right end of tap.rail, which c continues
r y -401 r: at the right end of tap.rail, which c continues
r x -831 r: at the left end of tap.rail, which d continues
r y -401 r: at the left end of tap.rail, which d continues
left y -400 left: a's pin at the cell's left edge, where the parameters state it, y = -0.4 um
right y 400 right: b's pin at the cell's right edge, where the parameters state it, y = 0.4 um
--
r x 833 r: at the right end of tap.rail, which c continues
r y -401 r: at the right end of tap.rail, which c continues
r x -831 r: at the left end of tap.rail, which d continues
r y -401 r: at the left end of tap.rail, which d continues
left y -400 left: a's pin at the cell's left edge, where the parameters state it, y = -0.4 um
right y 400 right: b's pin at the cell's right edge, where the parameters state it, y = 0.4 um"#;

/// What `unstacked` gives on these cases, recorded.
const UNSTACKED: &str = r#"--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
stacked
--
LayoutError: L: gf180mcuD's rules keep via2 0.26 um from via1, so this landing's via2 can't stand on v's via1, as it may anywhere along its track: a landing stands where its column does, in whichever gap between contacts, which the routing doesn't say and the lowering doesn't choose. Land the column on a contact's via instead
--
LayoutError: M: gf180mcuD's rules keep via2 0.26 um from via1, so this landing's via2 can't stand on u's via1, as it may anywhere along its track: a landing stands where its column does, in whichever gap between contacts, which the routing doesn't say and the lowering doesn't choose. Land the column on a contact's via instead
--
stacked
--
LayoutError: L: gf180mcuD's rules keep via2 0.26 um from via1, so this landing's via2 can't stand on pa's via1, as it may anywhere along its track: a landing stands where its column does, in whichever gap between contacts, which the routing doesn't say and the lowering doesn't choose. Land the column on a contact's via instead
--
stacked"#;

/// What `least_length` gives on these cases, recorded.
const LEAST_LENGTH: &str = r#"sky130A m2 True 140: 343
sky130A m2 False 140: 5
sky130A m1 True 140: 155
sky130A m3 True 300: 335
sky130A m2 True 280: 5
gf180mcuD m2 True 140: 892
gf180mcuD m2 False 140: 185
gf180mcuD m1 True 140: 590
gf180mcuD m3 True 300: 15
gf180mcuD m2 True 280: 5"#;

/// What `edges` gives on these cases, recorded.
const BOX: &str = r#"-- pads alone
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> bl.y 70 'bl within the cell\'s box\'s bottom edge' [bl] ''
  $box.bottom -> bt.y 70 'bt within the cell\'s box\'s bottom edge' [bt] ''
  $box.bottom -> x.y 200 'x within the cell\'s box\'s bottom edge' [x] ''
  $box.left -> bl.x 70 'bl within the cell\'s box\'s left edge' [bl] ''
  $box.left -> bt.x 70 'bt within the cell\'s box\'s left edge' [bt] ''
  $box.left -> x.x 100 'x within the cell\'s box\'s left edge' [x] ''
  bl.x -> $box.right 70 'bl within the cell\'s box\'s right edge' [bl] ''
  bt.x -> $box.right 70 'bt within the cell\'s box\'s right edge' [bt] ''
  x.x -> $box.right 100 'x within the cell\'s box\'s right edge' [x] ''
  bl.y -> $box.top 70 'bl within the cell\'s box\'s top edge' [bl] ''
  bt.y -> $box.top 70 'bt within the cell\'s box\'s top edge' [bt] ''
  x.y -> $box.top 200 'x within the cell\'s box\'s top edge' [x] ''
-- pads by option
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> bl.y 70 'bl within the cell\'s box\'s bottom edge' [bl] ''
  $box.bottom -> bt.y 70 'bt within the cell\'s box\'s bottom edge' [bt] ''
  $box.left -> bl.x 70 'bl within the cell\'s box\'s left edge' [bl] ''
  $box.left -> bt.x 70 'bt within the cell\'s box\'s left edge' [bt] ''
  bl.x -> $box.right 70 'bl within the cell\'s box\'s right edge' [bl] ''
  bt.x -> $box.right 70 'bt within the cell\'s box\'s right edge' [bt] ''
  bl.y -> $box.top 70 'bl within the cell\'s box\'s top edge' [bl] ''
  bt.y -> $box.top 70 'bt within the cell\'s box\'s top edge' [bt] ''
option x 0: $box.bottom -> x.y 100 'x within the cell\'s box\'s bottom edge' [x]
option x 1: $box.bottom -> x.y 300 'x within the cell\'s box\'s bottom edge' [x]
option x 0: $box.left -> x.x 150 'x within the cell\'s box\'s left edge' [x]
option x 1: $box.left -> x.x 50 'x within the cell\'s box\'s left edge' [x]
option x 0: x.x -> $box.right 150 'x within the cell\'s box\'s right edge' [x]
option x 1: x.x -> $box.right 50 'x within the cell\'s box\'s right edge' [x]
option x 0: x.y -> $box.top 100 'x within the cell\'s box\'s top edge' [x]
option x 1: x.y -> $box.top 300 'x within the cell\'s box\'s top edge' [x]
-- beyond the reached edges, abutting there
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> bl.y 70 'bl within the cell\'s box\'s bottom edge' [bl] ''
  $box.bottom -> bt.y 70 'bt within the cell\'s box\'s bottom edge' [bt] ''
  $box.bottom -> x.y 200 'x within the cell\'s box\'s bottom edge' [x] ''
  $box.bottom -> $row.upper 70 'shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.left -> $left 0 'the cell\'s box\'s left edge beyond the cell\'s' [] ''
  $box.left -> bl.x 70 'bl within the cell\'s box\'s left edge' [bl] ''
  $box.left -> bt.x 70 'bt within the cell\'s box\'s left edge' [bt] ''
  $box.left -> x.x 100 'x within the cell\'s box\'s left edge' [x] ''
  $box.left -> $zero 700 'shapes drawn before within the cell\'s box\'s left edge' [] ''
  bl.x -> $box.right 70 'bl within the cell\'s box\'s right edge' [bl] ''
  bt.x -> $box.right 70 'bt within the cell\'s box\'s right edge' [bt] ''
  x.x -> $box.right 100 'x within the cell\'s box\'s right edge' [x] ''
  $zero -> $box.right 700 'shapes drawn before within the cell\'s box\'s right edge' [] ''
  $top -> $box.top 0 'the cell\'s box\'s top edge beyond the cell\'s' [] ''
  bl.y -> $box.top 70 'bl within the cell\'s box\'s top edge' [bl] ''
  bt.y -> $box.top 70 'bt within the cell\'s box\'s top edge' [bt] ''
  x.y -> $box.top 200 'x within the cell\'s box\'s top edge' [x] ''
  $row.upper -> $box.top 830 'shapes drawn before within the cell\'s box\'s top edge' [] ''
-- frames
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> bl.y 70 'bl within the cell\'s box\'s bottom edge' [bl] ''
  $box.bottom -> bt.y 70 'bt within the cell\'s box\'s bottom edge' [bt] ''
  $box.bottom -> x.y 200 'x within the cell\'s box\'s bottom edge' [x] ''
  $box.bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.left -> bl.x 70 'bl within the cell\'s box\'s left edge' [bl] ''
  $box.left -> bt.x 70 'bt within the cell\'s box\'s left edge' [bt] ''
  $box.left -> x.x 100 'x within the cell\'s box\'s left edge' [x] ''
  $box.left -> $frame.left -3300 'frame left\'s shapes drawn before within the cell\'s box\'s left edge' [] ''
  $box.left -> $frame.right 5500 'frame right\'s shapes drawn before within the cell\'s box\'s left edge' [] ''
  bl.x -> $box.right 70 'bl within the cell\'s box\'s right edge' [bl] ''
  bt.x -> $box.right 70 'bt within the cell\'s box\'s right edge' [bt] ''
  x.x -> $box.right 100 'x within the cell\'s box\'s right edge' [x] ''
  $frame.left -> $box.right 4700 'frame left\'s shapes drawn before within the cell\'s box\'s right edge' [] ''
  $frame.right -> $box.right 500 'frame right\'s shapes drawn before within the cell\'s box\'s right edge' [] ''
  bl.y -> $box.top 70 'bl within the cell\'s box\'s top edge' [bl] ''
  bt.y -> $box.top 70 'bt within the cell\'s box\'s top edge' [bt] ''
  x.y -> $box.top 200 'x within the cell\'s box\'s top edge' [x] ''
  $row.upper -> $box.top 830 'frame left\'s shapes drawn before within the cell\'s box\'s top edge' [] ''
  $row.cc -> $box.top 90 'frame right\'s shapes drawn before within the cell\'s box\'s top edge' [] ''
-- frames undrawn
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.left -> $frame.left -3300 'frame left\'s shapes drawn before within the cell\'s box\'s left edge' [] ''
  $box.left -> $frame.right 5500 'frame right\'s shapes drawn before within the cell\'s box\'s left edge' [] ''
  $frame.left -> $box.right 4700 'frame left\'s shapes drawn before within the cell\'s box\'s right edge' [] ''
  $frame.right -> $box.right 500 'frame right\'s shapes drawn before within the cell\'s box\'s right edge' [] ''
  $row.upper -> $box.top 830 'frame left\'s shapes drawn before within the cell\'s box\'s top edge' [] ''
  $row.cc -> $box.top 90 'frame right\'s shapes drawn before within the cell\'s box\'s top edge' [] ''
-- drawn alone
cell_box: $box.bottom=-1, $box.left=-1, $box.right=1, $box.top=1
  $box.bottom -> $zero -50 'shapes drawn before within the cell\'s box\'s bottom edge' [] ''
  $box.left -> $zero 700 'shapes drawn before within the cell\'s box\'s left edge' [] ''
  $zero -> $box.right 700 'shapes drawn before within the cell\'s box\'s right edge' [] ''
  $zero -> $box.top 950 'shapes drawn before within the cell\'s box\'s top edge' [] ''
-- nothing
cell_box: 
-- not boxed
cell_box: "#;

const EDGES: &str = r#"--
edges:
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  x.x -> $right 100 'x within the cell\'s right edge' [x] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
  $zero -> $top 1585 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $right=1, $top=1
extent: $right=1, $top=1
--
edges:
  $left -> bb.x 140 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 140 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 140 'bt within the cell\'s left edge' [bt] ''
  $left -> $zero 1335 'shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $zero -> $top 1585 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $left=-1, $right=1, $top=1
extent: $left=-1, $right=1, $top=1
option x 0: $left -> x.x 220 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 120 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 170 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 370 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'shapes drawn before within the cell\'s bottom edge' [] ''
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1465 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $bottom=-1, $top=1
extent: $bottom=-1, $top=1
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> $row.upper 70 'shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 70 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 70 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 70 'bt within the cell\'s left edge' [bt] ''
  $left -> $zero 700 'shapes drawn before within the cell\'s left edge' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 70 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 70 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 70 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $row.upper -> $top 830 'shapes drawn before within the cell\'s top edge' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
option x 0: $bottom -> x.y 100 'x within the cell\'s bottom edge' [x]
option x 1: $bottom -> x.y 300 'x within the cell\'s bottom edge' [x]
option x 0: $left -> x.x 150 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 50 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 100 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 300 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 140 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 140 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 140 'bt within the cell\'s left edge' [bt] ''
  $left -> x.x 170 'x within the cell\'s left edge' [x] ''
  $left -> $frame.left -2665 'frame left\'s shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  $left -> $frame.right 5650 'frame right\'s shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  x.x -> $right 100 'x within the cell\'s right edge' [x] ''
  $frame.left -> $right 4700 'frame left\'s shapes drawn before within the cell\'s right edge' [] ''
  $frame.right -> $right 500 'frame right\'s shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1465 'frame left\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
  $row.cc -> $top 240 'frame right\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 70 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 70 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 70 'bt within the cell\'s left edge' [bt] ''
  $left -> $frame.left -3300 'frame left\'s shapes drawn before within the cell\'s left edge' [] ''
  $left -> $frame.right 5500 'frame right\'s shapes drawn before within the cell\'s left edge' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $frame.left -> $right 4700 'frame left\'s shapes drawn before within the cell\'s right edge' [] ''
  $frame.right -> $right 500 'frame right\'s shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 70 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 70 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 70 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $row.upper -> $top 830 'frame left\'s shapes drawn before within the cell\'s top edge' [] ''
  $row.cc -> $top 90 'frame right\'s shapes drawn before within the cell\'s top edge' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
option x 0: $bottom -> x.y 100 'x within the cell\'s bottom edge' [x]
option x 1: $bottom -> x.y 300 'x within the cell\'s bottom edge' [x]
option x 0: $left -> x.x 150 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 50 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 100 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 300 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
sums:
objective: $top=1
extent: $top=1
--
LayoutError: the request gives an extent of the shapes drawn before the routing but no shape, whose margins the cell's top edge keeps, as the cell abuts there
edges:
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
sums:
objective: $top=1
extent: $top=1
--
LayoutError: frame empty holds no row, where the cell's edges move with each frame's top and bottom rows
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
sums:
objective: $bottom=-1
extent: $bottom=-1
--
LayoutError: frame right: none of its shapes is among those drawn before the routing, whose margins the cell's top edge keeps, as the cell abuts there
edges:
  bb.y -> $top 140 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 140 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 140 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 270 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1465 'frame left\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $top=1
extent: $top=1
--
edges:
sums:
objective: 
extent: 
--
edges:
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  x.x -> $right 100 'x within the cell\'s right edge' [x] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
  $zero -> $top 1650 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $right=1, $top=1
extent: $right=1, $top=1
--
edges:
  $left -> bb.x 225 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 225 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 225 'bt within the cell\'s left edge' [bt] ''
  $left -> $zero 1400 'shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $zero -> $top 1650 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $left=-1, $right=1, $top=1
extent: $left=-1, $right=1, $top=1
option x 0: $left -> x.x 280 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 205 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 230 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 455 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'shapes drawn before within the cell\'s bottom edge' [] ''
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1530 'shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $bottom=-1, $top=1
extent: $bottom=-1, $top=1
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> $row.upper 70 'shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 70 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 70 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 70 'bt within the cell\'s left edge' [bt] ''
  $left -> $zero 700 'shapes drawn before within the cell\'s left edge' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $zero -> $right 700 'shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 70 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 70 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 70 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $row.upper -> $top 830 'shapes drawn before within the cell\'s top edge' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
option x 0: $bottom -> x.y 100 'x within the cell\'s bottom edge' [x]
option x 1: $bottom -> x.y 300 'x within the cell\'s bottom edge' [x]
option x 0: $left -> x.x 150 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 50 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 100 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 300 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 225 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 225 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 225 'bt within the cell\'s left edge' [bt] ''
  $left -> x.x 230 'x within the cell\'s left edge' [x] ''
  $left -> $frame.left -2600 'frame left\'s shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  $left -> $frame.right 5655 'frame right\'s shapes drawn before within the cell\'s left edge, by their margins, as the cell abuts there' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  x.x -> $right 100 'x within the cell\'s right edge' [x] ''
  $frame.left -> $right 4700 'frame left\'s shapes drawn before within the cell\'s right edge' [] ''
  $frame.right -> $right 500 'frame right\'s shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1530 'frame left\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
  $row.cc -> $top 245 'frame right\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
--
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $left -> bb.x 70 'bb within the cell\'s left edge' [bb] ''
  bl.x -> $left -70 'bl within the cell\'s left edge' [bl] ''
  $left -> bl.x 70 'bl within the cell\'s left edge' [bl] ''
  $left -> br.x 70 'br within the cell\'s left edge' [br] ''
  $left -> bt.x 70 'bt within the cell\'s left edge' [bt] ''
  $left -> $frame.left -3300 'frame left\'s shapes drawn before within the cell\'s left edge' [] ''
  $left -> $frame.right 5500 'frame right\'s shapes drawn before within the cell\'s left edge' [] ''
  bb.x -> $right 70 'bb within the cell\'s right edge' [bb] ''
  bl.x -> $right 70 'bl within the cell\'s right edge' [bl] ''
  br.x -> $right 70 'br within the cell\'s right edge' [br] ''
  $right -> br.x -70 'br within the cell\'s right edge' [br] ''
  bt.x -> $right 70 'bt within the cell\'s right edge' [bt] ''
  $frame.left -> $right 4700 'frame left\'s shapes drawn before within the cell\'s right edge' [] ''
  $frame.right -> $right 500 'frame right\'s shapes drawn before within the cell\'s right edge' [] ''
  bb.y -> $top 70 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 70 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 70 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  $row.upper -> $top 830 'frame left\'s shapes drawn before within the cell\'s top edge' [] ''
  $row.cc -> $top 90 'frame right\'s shapes drawn before within the cell\'s top edge' [] ''
sums:
objective: $bottom=-1, $left=-1, $right=1, $top=1
extent: $bottom=-1, $left=-1, $right=1, $top=1
option x 0: $bottom -> x.y 100 'x within the cell\'s bottom edge' [x]
option x 1: $bottom -> x.y 300 'x within the cell\'s bottom edge' [x]
option x 0: $left -> x.x 150 'x within the cell\'s left edge' [x]
option x 1: $left -> x.x 50 'x within the cell\'s left edge' [x]
option x 0: x.x -> $right 150 'x within the cell\'s right edge' [x]
option x 1: x.x -> $right 50 'x within the cell\'s right edge' [x]
option x 0: x.y -> $top 100 'x within the cell\'s top edge' [x]
option x 1: x.y -> $top 300 'x within the cell\'s top edge' [x]
--
edges:
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
sums:
objective: $top=1
extent: $top=1
--
LayoutError: the request gives an extent of the shapes drawn before the routing but no shape, whose margins the cell's top edge keeps, as the cell abuts there
edges:
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
sums:
objective: $top=1
extent: $top=1
--
LayoutError: frame empty holds no row, where the cell's edges move with each frame's top and bottom rows
edges:
  bb.y -> $bottom -70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bb.y 70 'bb within the cell\'s bottom edge' [bb] ''
  $bottom -> bl.y 70 'bl within the cell\'s bottom edge' [bl] ''
  $bottom -> br.y 70 'br within the cell\'s bottom edge' [br] ''
  $bottom -> bt.y 70 'bt within the cell\'s bottom edge' [bt] ''
  $bottom -> x.y 200 'x within the cell\'s bottom edge' [x] ''
  $bottom -> $row.upper 70 'frame left\'s shapes drawn before within the cell\'s bottom edge' [] ''
  $bottom -> $row.cc 1960 'frame right\'s shapes drawn before within the cell\'s bottom edge' [] ''
sums:
objective: $bottom=-1
extent: $bottom=-1
--
LayoutError: frame right: none of its shapes is among those drawn before the routing, whose margins the cell's top edge keeps, as the cell abuts there
edges:
  bb.y -> $top 225 'bb within the cell\'s top edge' [bb] ''
  bl.y -> $top 225 'bl within the cell\'s top edge' [bl] ''
  br.y -> $top 225 'br within the cell\'s top edge' [br] ''
  bt.y -> $top 70 'bt within the cell\'s top edge' [bt] ''
  $top -> bt.y -70 'bt within the cell\'s top edge' [bt] ''
  x.y -> $top 355 'x within the cell\'s top edge' [x] ''
  $row.upper -> $top 1530 'frame left\'s shapes drawn before within the cell\'s top edge, by their margins, as the cell abuts there' [] ''
sums:
objective: $top=1
extent: $top=1
--
edges:
sums:
objective: 
extent: "#;

/// What `access_bounds` gives on these cases, recorded.
const ACCESS_BOUNDS: &str = r#"--
$zero -> L.y -860 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1260 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -860
bound acc m1 w (-1150, 1600, -950, 1700) below 1260
--
$zero -> L.y -860 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1260 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -860
bound acc m1 w (-1150, 1600, -950, 1700) below 1260
--
--
$zero -> L.y -760 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1160 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -760
bound acc m1 w (-1150, 1600, -950, 1700) below 1160
--
--
LayoutError: acc: access needs a native pin, via and vertical side
--
LayoutError: acc: access needs a native pin, via and vertical side
--
LayoutError: acc: native access window is not covered by existing same-net metal
--
LayoutError: acc: missing selected straight native escape
--
LayoutError: acc: native access window is narrower than its escape pad
--
LayoutError: acc: access envelope needs via references
--
LayoutError: acc: access envelope vias must share the collector track
--
UnspecifiedGeometry: acc: native m1 (y) (-1.15, 0)-(-1.1, 0.1) um obstructs the selected access lane alongside its window; select another native window
--
$zero -> L.y -745 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1145 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -745
bound acc m1 w (-1150, 1600, -950, 1700) below 1145
--
$zero -> L.y -745 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1145 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -745
bound acc m1 w (-1150, 1600, -950, 1700) below 1145
--
--
$zero -> L.y -645 'acc: access above native m1 (x) (-1.105, -1.3)-(-1.05, -1.2) um' [acc]
L.y -> $zero -1045 'acc: access below native m1 (w) (-1.15, 1.6)-(-0.95, 1.7) um' [acc]
bound acc m1 x (-1105, -1300, -1050, -1200) above -645
bound acc m1 w (-1150, 1600, -950, 1700) below 1045
--
--
LayoutError: acc: access needs a native pin, via and vertical side
--
LayoutError: acc: access needs a native pin, via and vertical side
--
LayoutError: acc: native access window is not covered by existing same-net metal
--
LayoutError: acc: missing selected straight native escape
--
LayoutError: acc: native access window is narrower than its escape pad
--
LayoutError: acc: access envelope needs via references
--
LayoutError: acc: access envelope vias must share the collector track
--
UnspecifiedGeometry: acc: native m1 (y) (-1.15, 0)-(-1.1, 0.1) um obstructs the selected access lane alongside its window; select another native window"#;

/// What `access_bounds` gives of a wide window's access, recorded.
const WIDE_ACCESS_BOUNDS: &str = r#"-- sky130A: nothing beside
-- sky130A: left
$zero -> L.x 190 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 190
-- sky130A: right
L.x -> $zero -1810 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 z (2100, 100, 2300, 300) left 1810
-- sky130A: both
$zero -> L.x 190 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
L.x -> $zero -1810 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 190
bound acc m1 z (2100, 100, 2300, 300) left 1810
-- sky130A: both, the other order
$zero -> L.x 190 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
L.x -> $zero -1810 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 190
bound acc m1 z (2100, 100, 2300, 300) left 1810
-- sky130A: below, alone
$zero -> L.y -210 'acc: access above native m1 (q) (2.15, -0.8)-(2.4, -0.5) um' [acc]
bound acc m1 q (2150, -800, 2400, -500) above -210
-- sky130A: below, past the right
L.x -> $zero -1810 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 z (2100, 100, 2300, 300) left 1810
-- sky130A: closed
UnspecifiedGeometry: acc: native m1 (y) (-0.3, 0.1)-(0.9, 0.3) um and native m1 (z) (1.1, 0.1)-(2.3, 0.3) um leave the selected access lane alongside its window no room between them; select another native window
-- sky130A: split
UnspecifiedGeometry: acc: native m1 (y) (0.8, 0.1)-(1, 0.3) um splits the selected access lane alongside its window in two; select another native window
-- sky130A: across
UnspecifiedGeometry: acc: native m1 (y) (-0.1, 0.1)-(2.1, 0.3) um obstructs the selected access lane alongside its window; select another native window
-- sky130A: own, joined everywhere
-- sky130A: own, joined by less somewhere
$zero -> L.y -210 'acc: access above native m1 (x) (-0.2, -0.8)-(0.4, -0.5) um' [acc]
bound acc m1 x (-200, -800, 400, -500) above -210
-- sky130A: own, a fixed lane joined
-- sky130A: own, a fixed lane joined by less
$zero -> L.y -210 'acc: access above native m1 (x) (-0.2, -0.8)-(0, -0.5) um' [acc]
bound acc m1 x (-200, -800, 0, -500) above -210
-- gf180mcuD: nothing beside
-- gf180mcuD: left
$zero -> L.x 305 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 305
-- gf180mcuD: right
L.x -> $zero -1695 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 z (2100, 100, 2300, 300) left 1695
-- gf180mcuD: both
$zero -> L.x 305 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
L.x -> $zero -1695 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 305
bound acc m1 z (2100, 100, 2300, 300) left 1695
-- gf180mcuD: both, the other order
$zero -> L.x 305 'acc: access right of native m1 (y) (-0.3, 0.1)-(-0.1, 0.3) um' [acc]
L.x -> $zero -1695 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 y (-300, 100, -100, 300) right 305
bound acc m1 z (2100, 100, 2300, 300) left 1695
-- gf180mcuD: below, alone
$zero -> L.y -95 'acc: access above native m1 (q) (2.15, -0.8)-(2.4, -0.5) um' [acc]
bound acc m1 q (2150, -800, 2400, -500) above -95
-- gf180mcuD: below, past the right
L.x -> $zero -1695 'acc: access left of native m1 (z) (2.1, 0.1)-(2.3, 0.3) um' [acc]
bound acc m1 z (2100, 100, 2300, 300) left 1695
-- gf180mcuD: closed
UnspecifiedGeometry: acc: native m1 (y) (-0.3, 0.1)-(0.9, 0.3) um and native m1 (z) (1.1, 0.1)-(2.3, 0.3) um leave the selected access lane alongside its window no room between them; select another native window
-- gf180mcuD: split
UnspecifiedGeometry: acc: native m1 (y) (0.8, 0.1)-(1, 0.3) um splits the selected access lane alongside its window in two; select another native window
-- gf180mcuD: across
UnspecifiedGeometry: acc: native m1 (y) (-0.1, 0.1)-(2.1, 0.3) um obstructs the selected access lane alongside its window; select another native window
-- gf180mcuD: own, joined everywhere
-- gf180mcuD: own, joined by less somewhere
$zero -> L.y -95 'acc: access above native m1 (x) (-0.2, -0.8)-(0.4, -0.5) um' [acc]
bound acc m1 x (-200, -800, 400, -500) above -95
-- gf180mcuD: own, a fixed lane joined
-- gf180mcuD: own, a fixed lane joined by less
$zero -> L.y -95 'acc: access above native m1 (x) (-0.2, -0.8)-(0, -0.5) um' [acc]
bound acc m1 x (-200, -800, 0, -500) above -95"#;

// ---------------------------------------------------------------------------
// Values past 64 bits, refused where a 64-bit type takes them, each on both
// sides of its boundary: restrictions of the input
// (decisions/routing.md, "The lowering's requests and its results,
// ... are messages ...").

const MOST: i128 = i64::MAX as i128;
const LEAST: i128 = i64::MIN as i128;

/// A fixed footprint from `x0, y0` to `x1, y1` from the origin.
fn fixed_box(owner: &str, layer: &str, net: &str, r: (i128, i128, i128, i128)) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0: Expr::new("$zero", r.0),
        y0: Expr::new("$zero", r.1),
        x1: Expr::new("$zero", r.2),
        y1: Expr::new("$zero", r.3),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

#[test]
fn the_reviews_orders_of_objects_at_either_end_of_64_bits_are_refused() {
    // Two fixed, layerless objects, A at the low end of 64 bits and B at the
    // high, ordered either way, kept the grid's space apart (no segment, so
    // the layerless space is the grid's): the order that holds whatever the
    // coordinates and the one that can't hold, each refused where the
    // Constraints would hold it, before they hold or drop it.
    let tech = tech("sky130A");
    let objects = ordered(vec![
        (
            "A".to_string(),
            Object::of(Rect::new(i64::MIN + 1000, 0, i64::MIN + 2000, 100)),
        ),
        (
            "B".to_string(),
            Object::of(Rect::new(i64::MAX - 1999, 0, i64::MAX - 999, 100)),
        ),
    ]);
    let extents = ordered(vec![
        (
            "A".to_string(),
            vec![fixed_box("A", "", "", (LEAST + 1000, 0, LEAST + 2000, 100))],
        ),
        (
            "B".to_string(),
            vec![fixed_box("B", "", "", (MOST - 1999, 0, MOST - 999, 100))],
        ),
    ]);
    let widened_by = Ordered::new();
    let spaced = spacings::Asked::default();
    let spaces = OrderSpaces {
        tech: &tech,
        extents,
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &widened_by,
        objects: &objects,
        default_space: tech.grid(),
        spaced: &spaced,
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
    };
    for (items, distance) in [
        (["A", "B"], (LEAST + 2000) + 5 - (MOST - 1999)),
        (["B", "A"], (MOST - 999) + 5 - (LEAST + 1000)),
    ] {
        let graph = Graph {
            orders: vec![SpatialOrder {
                direction: EnumValue::from(Towards::LEFT_TO_RIGHT),
                items: items.iter().map(|i| i.to_string()).collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut cs = constraints(&[]);
        let rounded = -floor_div_wide(-distance, 5) * 5;
        assert_eq!(
            graph_orders(&mut cs, &graph, &spaces, &[]),
            Err(Error::Layout(format!(
                "orders[0]: {} left of {}: $zero - $zero >= {rounded} nm, past the 64 bits in \
                 which the solve holds a difference",
                items[0], items[1]
            )))
        );
    }
}

#[test]
fn a_width_that_the_rules_take_is_held_in_64_bits() {
    let tech = tech("sky130A");
    assert_eq!(
        wide_space(&tech, "m1", MOST, "metal"),
        Ok(tech.wide_space("m1", i64::MAX).expect("a space"))
    );
    assert_eq!(
        wide_space(&tech, "m1", MOST + 1, "metal"),
        Err(Error::Layout(format!(
            "metal: {} nm wide, past the 64 bits in which the rules take a width",
            MOST + 1
        )))
    );
    // An order's wide metal, a footprint whose narrower side passes 64 bits
    // by one, and one at them.
    let other = fixed_box("o", "m1", "b", (0, 0, 100, 100));
    let objects = Ordered::new();
    let widened_by = Ordered::new();
    let spaced = spacings::Asked::default();
    let order = SpatialOrder {
        direction: EnumValue::from(Towards::LEFT_TO_RIGHT),
        items: vec!["o".into(), "w".into()],
        ..Default::default()
    };
    for (low, refused) in [(-1, true), (0, false)] {
        let spaces = OrderSpaces {
            tech: &tech,
            extents: ordered(vec![
                (
                    "w".to_string(),
                    vec![fixed_box("w", "m1", "a", (low, low, MOST, MOST))],
                ),
                ("o".to_string(), vec![other.clone()]),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &widened_by,
            objects: &objects,
            default_space: tech.grid(),
            spaced: &spaced,
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let found = order_differences(&spaces, &order, "order");
        if refused {
            assert_eq!(
                found,
                Err(Error::Layout(format!(
                    "order: w's m1: {} nm wide, past the 64 bits in which the rules take a width",
                    MOST + 1
                )))
            );
        } else {
            assert_eq!(found.map(|d| d.len()), Ok(1));
        }
    }
}

#[test]
fn a_vertical_orders_reason_says_which_item_stands_above() {
    // `edges` give a vertical pair the lower first whichever way its order
    // runs: a reason says it as the order does, the upper `above` the lower
    // in a top-to-bottom order, the lower `below` the upper in a
    // bottom-to-top one, each pair once.
    let tech = tech("sky130A");
    let objects = Ordered::new();
    let widened_by = Ordered::new();
    let spaced = spacings::Asked::default();
    let spaces = OrderSpaces {
        tech: &tech,
        extents: ordered(vec![
            (
                "high".to_string(),
                vec![fixed_box("high", "m1", "a", (0, 1000, 100, 1100))],
            ),
            (
                "low".to_string(),
                vec![fixed_box("low", "m1", "b", (0, 0, 100, 100))],
            ),
        ]),
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &widened_by,
        objects: &objects,
        default_space: tech.grid(),
        spaced: &spaced,
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
    };
    for (direction, items, said) in [
        (
            Towards::TOP_TO_BOTTOM,
            ["high", "low"],
            "order: high above low",
        ),
        (
            Towards::BOTTOM_TO_TOP,
            ["low", "high"],
            "order: low below high",
        ),
    ] {
        let order = SpatialOrder {
            direction: EnumValue::from(direction),
            items: items.iter().map(|i| i.to_string()).collect(),
            ..Default::default()
        };
        let found = order_differences(&spaces, &order, "order").expect("differences");
        assert_eq!(found.len(), 1, "{said}");
        assert!(found[0].reason.starts_with(said), "{}", found[0].reason);
        // The lower stands below the upper, as the reason says.
        assert_eq!(found[0].names, ["low", "high"], "{said}");
    }
}

#[test]
fn an_accesss_bound_is_held_in_64_bits() {
    let access = NativeAccess {
        name: "acc".into(),
        pin: "p".into(),
        landing: "v".into(),
        ..Default::default()
    };
    let obstacle = shape("m1", (0, 0, 10, 10), "n");
    assert_eq!(limit_of(&access, &obstacle, "above", MOST), Ok(i64::MAX));
    assert_eq!(
        limit_of(&access, &obstacle, "above", MOST + 1),
        Err(Error::Layout(format!(
            "acc: a bound of {} nm above native m1 (n) {}, past the 64 bits in which its \
             message holds it",
            MOST + 1,
            obstacle.rect
        )))
    );
}

#[test]
fn a_runs_rectangles_for_its_area_are_held_in_64_bits() {
    // A run 10 nm wide, the first length that its area tries, and a pad at
    // its end whose edge that length takes past 64 bits by one, and one to
    // them.
    let tech = tech("sky130A");
    let run = seg("s", "m1", "a", "b", RIGHT, 10);
    let grid = i128::from(tech.grid());
    let need = i128::from(tech.area("m1").expect("an area"));
    let alone = grid.max(-floor_div_wide(-need, 10) - 10);
    let tried = -floor_div_wide(-alone, grid) * grid - grid;
    for (edge, refused) in [(MOST - tried + 1, true), (MOST - tried, false)] {
        let edge = i64::try_from(edge).expect("an edge");
        let pad = shape("m1", (-5, -5, edge, 5), "a");
        let found = least_length(&tech, &run, &[], &[pad], 10);
        if refused {
            assert_eq!(
                found,
                Err(Error::Layout(format!(
                    "run of s: its m1 {tried} nm long with its ends' pads, past the 64 bits in \
                     which the rules take a rectangle"
                )))
            );
        } else {
            assert_eq!(found, Ok(grid));
        }
    }
}

#[test]
fn an_accesss_lane_and_its_landings_pad_hold_their_widths_in_64_bits() {
    // The wide metal's space of native metal of another net in an access's
    // lane, and of its landing's own pad, each the widest that 64 bits
    // hold, which a proof of the landing clear of it reads.
    let tech = tech("sky130A");
    let window = shape("m1", (-1200, -800, -800, 1200), "x");
    let graph = Graph {
        nodes: vec![pin("pa", "pa"), via_node("L", "m1", "m2")],
        segments: vec![seg("e", "m1", "pa", "L", UP, 0)],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "L".into(),
            side: EnumValue::from(AccessSide::UP),
            ..Default::default()
        }],
        ..Default::default()
    };
    let nodes = nodes_of_graph(&graph);
    let huge = (i64::MIN, i64::MIN, i64::MAX, i64::MAX);
    let small = (-1150, 1600, -950, 1700);
    let none = Ordered::new();
    let spaced = Asked::default();
    let placed = vec![shape("m1", (-1300, -900, -700, 1300), "x")];
    for (pad, native, words) in [
        (
            (-100, -100, 100, 100),
            huge,
            format!(
                "acc: native m1 (q) {}: {} nm wide",
                Rect::new(huge.0, huge.1, huge.2, huge.3),
                u64::MAX
            ),
        ),
        (
            huge,
            small,
            format!(
                "acc: its landing's m1 pad {}: {} nm wide",
                Rect::new(huge.0, huge.1, huge.2, huge.3),
                u64::MAX
            ),
        ),
    ] {
        let lanes = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: ordered(vec![
                (
                    "pa".to_string(),
                    vec![shape("m1", (-200, -70, 200, 70), "x")],
                ),
                ("L".to_string(), vec![shape("m1", pad, "x")]),
            ]),
            access_choice: Ordered::new(),
            placed_shapes: &placed,
            placed_terminals: ordered(vec![("pa".to_string(), window.clone())]),
            pin_sites: Ordered::new(),
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m1".to_string(), vec![shape("m1", native, "q")])]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        assert_eq!(
            access_bounds(&lanes, &mut constraints(&[]), None, None),
            Err(Error::Layout(format!(
                "{words}, past the 64 bits in which the rules take a width"
            )))
        );
    }
}

fn nodes_of_graph(graph: &Graph) -> Ordered<String, Node> {
    ordered(
        graph
            .nodes
            .iter()
            .map(|n| (proofs::name(n).to_string(), n.clone()))
            .collect(),
    )
}

#[test]
fn an_accesss_bounds_above_and_below_are_held_in_64_bits() {
    // Native metal of another net below the access's window and above it,
    // and a landing whose pad stands at the top of 64 bits, or at their
    // bottom: the landing's bound above the metal below, and below the metal
    // above, each past them by the pad's reach.
    let tech = tech("sky130A");
    let window = shape("m1", (-1200, -800, -800, 1200), "x");
    let graph = Graph {
        nodes: vec![pin("pa", "pa"), via_node("L", "m1", "m2")],
        segments: vec![seg("e", "m1", "pa", "L", UP, 0)],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "L".into(),
            side: EnumValue::from(AccessSide::UP),
            ..Default::default()
        }],
        ..Default::default()
    };
    let nodes = nodes_of_graph(&graph);
    let none = Ordered::new();
    let spaced = Asked::default();
    let placed = vec![shape("m1", (-1300, -900, -700, 1300), "x")];
    for (pad, native, side) in [
        (
            (-100, i64::MAX - 10, 100, i64::MAX),
            (-1150, -2000, -950, -1500),
            "above",
        ),
        (
            (-100, i64::MIN, 100, i64::MIN + 10),
            (-1150, 1600, -950, 1700),
            "below",
        ),
    ] {
        let m1_space = i128::from(
            tech.drawn_space("m1", None, LeastRows::default())
                .expect("m1 drawn space"),
        );
        let limit = if side == "above" {
            i128::from(native.3) + m1_space - i128::from(pad.1)
        } else {
            i128::from(native.1) - m1_space - i128::from(pad.3)
        };
        let obstacle = shape("m1", native, "q");
        let lanes = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: ordered(vec![
                (
                    "pa".to_string(),
                    vec![shape("m1", (-200, -70, 200, 70), "x")],
                ),
                ("L".to_string(), vec![shape("m1", pad, "x")]),
            ]),
            access_choice: Ordered::new(),
            placed_shapes: &placed,
            placed_terminals: ordered(vec![("pa".to_string(), window.clone())]),
            pin_sites: Ordered::new(),
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m1".to_string(), vec![obstacle.clone()])]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        assert_eq!(
            access_bounds(&lanes, &mut constraints(&[]), None, None),
            Err(Error::Layout(format!(
                "acc: a bound of {limit} nm {side} native m1 (q) {}, past the 64 bits in which \
                 its message holds it",
                obstacle.rect
            ))),
            "{side}"
        );
    }
}

fn scoped(direction: Towards, items: [&str; 2], layer: &str, own: bool) -> SpatialOrder {
    SpatialOrder {
        direction: direction.into(),
        items: items.map(String::from).to_vec(),
        layers: vec![layer.into()],
        own,
        ..Default::default()
    }
}

fn solve_order(
    spaces: &OrderSpaces,
    order: SpatialOrder,
    pinned: &[(&str, i64)],
) -> placing::Coordinates {
    let graph = Graph {
        orders: vec![order],
        ..Default::default()
    };
    let mut cs = constraints(pinned);
    graph_orders(&mut cs, &graph, spaces, &[]).unwrap();
    cs.solve()
        .unwrap()
        .into_iter()
        .chain(pinned.iter().map(|(n, v)| (n.to_string(), i128::from(*v))))
        .collect()
}

fn extent(owner: &str, r: (i64, i64, i64, i64), net: &str) -> Footprint {
    at(owner, owner, &shape("m2", r, net), BTreeSet::new())
}

#[test]
fn a_completed_order_separates_the_wire_without_moving_its_end_pad() {
    let t = tech("sky130A");
    let wire = extent("w", (0, 0, 2000, 140), "a");
    let pad = extent("n", (1800, -100, 2200, 400), "a");
    let via = extent("v", (0, 0, 400, 400), "b");
    let none = Ordered::new();
    let spaces = OrderSpaces {
        tech: &t,
        extents: ordered(vec![
            ("w".into(), vec![wire.clone(), pad.clone()]),
            ("n".into(), vec![pad.clone()]),
            ("v".into(), vec![via.clone()]),
        ]),
        own: ordered(vec![("w".into(), vec![wire.clone()])]),
        rooms: Ordered::new(),
        widened_by: &none,
        objects: &Ordered::new(),
        default_space: 0,
        spaced: &Asked::default(),
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
    };
    for own in [false, true] {
        let gap = t.space("m2", None).unwrap();
        for (direction, items) in [
            (Towards::BOTTOM_TO_TOP, ["w", "v"]),
            (Towards::TOP_TO_BOTTOM, ["v", "w"]),
        ] {
            for on_layer in [false, true] {
                let mut order = scoped(direction, items, "m2", own);
                if !on_layer {
                    order.layers.clear();
                }
                let points = solve_order(
                    &spaces,
                    order,
                    &[("w.x", 0), ("w.y", 0), ("n.x", 0), ("n.y", 0), ("v.x", 0)],
                );
                let drawn_via = via.shape(&points).unwrap().rect;
                // Stated: v.y >= pad.top+gap = 400+gap. Completed own:
                // v.y >= wire.top+gap = 140+gap; the end pad stays at its
                // pin, with either vertical direction and scope spelling.
                assert_eq!(drawn_via.y0, if own { 140 + gap } else { 400 + gap });
                assert!(drawn_via.y0 - wire.shape(&points).unwrap().rect.y1 >= gap);
                assert_eq!(
                    pad.shape(&points).unwrap().rect,
                    Rect::new(1800, -100, 2200, 400)
                );
            }
        }
        // A node has no separate end pads: own cannot change the bound
        // n.x+2200+gap <= v.x or its resulting geometry.
        let points = solve_order(
            &spaces,
            scoped(Towards::LEFT_TO_RIGHT, ["n", "v"], "m2", own),
            &[("n.x", 0), ("n.y", 0), ("v.y", 0)],
        );
        assert_eq!(via.shape(&points).unwrap().rect.x0, 2200 + gap);
    }
}

#[test]
fn scoped_object_orders_take_the_larger_requested_spacing_and_refuse_empty_scopes() {
    for pdk in ["sky130A", "gf180mcuD"] {
        let t = tech(pdk);
        let f = extent("w", (0, 0, 400, 400), "a");
        let rule = |name: &str, times: i64| Spacing {
            name: name.into(),
            a: vec!["a".into()],
            b: vec!["b".into()],
            times,
            ..Default::default()
        };
        let spaced = spacings::spaces_asked(&t, &[rule("near", 2), rule("far", 3)], &[]).unwrap();
        let none = Ordered::new();
        // Layerless objects keep their own space, including explicit zero:
        // zero overrides ordinary spacing AND the one-grid-step minimum.
        // Physical metal reads max(2*space,3*space) from the net rules.
        for (layer, own_space, required) in [
            ("", 0, 0),
            ("", 500, 500),
            ("m2", 500, 3 * t.space("m2", None).unwrap()),
        ] {
            let objects = ordered(vec![(
                "o".into(),
                Object {
                    layers: vec!["m2".into()],
                    net: "b".into(),
                    spaces: ordered(vec![("m2".into(), own_space)]),
                    ..Object::of(Rect::new(2000, 0, 2400, 400))
                },
            )]);
            let object = placing::fixed("o", &shape(layer, (2000, 0, 2400, 400), "b"));
            let spaces = OrderSpaces {
                tech: &t,
                extents: ordered(vec![
                    ("w".into(), vec![f.clone()]),
                    ("o".into(), vec![object]),
                ]),
                own: Ordered::new(),
                rooms: Ordered::new(),
                widened_by: &none,
                objects: &objects,
                default_space: 0,
                spaced: &spaced,
                clustered: Clusters::default(),
                gaps: Default::default(),
                wide: Default::default(),
                widths: Default::default(),
            };
            for own in [false, true] {
                let points = solve_order(
                    &spaces,
                    scoped(Towards::LEFT_TO_RIGHT, ["o", "w"], "m2", own),
                    &[("w.y", 0)],
                );
                assert_eq!(f.shape(&points).unwrap().rect.x0, 2400 + required);
            }
            // o stands only for m2. A scope on m3 separates nothing.
            let graph = Graph {
                orders: vec![scoped(Towards::LEFT_TO_RIGHT, ["o", "w"], "m3", false)],
                ..Default::default()
            };
            assert!(
                matches!(graph_orders(&mut constraints(&[]), &graph, &spaces, &[]),
                Err(Error::Layout(text)) if text == "orders[0]: o has no shape on m3")
            );
        }
    }
}

#[test]
fn an_order_keeps_nothing_from_an_object_that_stands_for_no_layer() {
    // An object that stands for no layer, as a row of cells' bound of no
    // layer would (rows/instances.rs's `bound_layers`): a wire ordered
    // right of it may still cross it, where it pins the wire at x = 2100,
    // across the bound; an object of every layer keeps it the graph's
    // largest space to its right.
    let t = tech("sky130A");
    let wire = extent("w", (0, 0, 400, 400), "a");
    let none = Ordered::new();
    for no_layers in [true, false] {
        let objects = ordered(vec![(
            "o".into(),
            Object {
                no_layers,
                ..Object::of(Rect::new(2000, 0, 2400, 400))
            },
        )]);
        let object = placing::fixed("o", &shape("", (2000, 0, 2400, 400), ""));
        let spaces = OrderSpaces {
            tech: &t,
            extents: ordered(vec![
                ("w".into(), vec![wire.clone()]),
                ("o".into(), vec![object]),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: 300,
            spaced: &Asked::default(),
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let order = SpatialOrder {
            direction: Towards::LEFT_TO_RIGHT.into(),
            items: vec!["o".into(), "w".into()],
            ..Default::default()
        };
        let found = order_differences(&spaces, &order, "orders[0]").expect("differences");
        assert_eq!(found.is_empty(), no_layers);
        let graph = Graph {
            orders: vec![order],
            ..Default::default()
        };
        let mut cs = constraints(&[("w.x", 2100), ("w.y", 0)]);
        graph_orders(&mut cs, &graph, &spaces, &[]).expect("the order");
        assert_eq!(cs.solve().is_ok(), no_layers, "{no_layers}");
    }
}

#[test]
fn an_order_keeps_a_wide_wires_space_from_a_cells_shape_and_a_bound_and_their_own() {
    // The row of cells' shapes on m3 (testdata/cells.txtpb): X1's 0.3 um wide, its own space m3's, 0.3
    // um, and X2's 3.2 um wide, past sky130A's wide width on m3, 3.000 um,
    // its own space the wide metal's, 0.4 um. A wire on m3 ordered right of
    // one, pinned `gap` from its right edge, `half` either side of its
    // point: a wire 3.2 um wide keeps its wide metal's space, 0.4 um, from
    // X1's shape, as from a shape of its own layer, which an object of no
    // layer of its own would not ask of it; one 0.3 um wide keeps 0.3 um
    // from it, and 0.4 from X2's, by X2's own.
    //
    // And a row of cells' bound that stands for m1, m2 and m3, which its
    // cells fill, a 3.2 um wide m3 shape flush with its right edge: the
    // placement gives it that shape's space on m3, 0.4 um
    // (rows/instances.rs, `bound_spaces`), which a narrow wire keeps; a
    // bound that asks no space of its own still keeps a wide wire's, as it
    // stands for m3.
    let t = tech("sky130A");
    let mut m = first("sky130A");
    request_testing::with_cells(&mut m);
    let mut objects = request(&m).objects.expect("the objects");
    for (name, spaces) in [("row.filled", vec![("m3", 400)]), ("row.plain", vec![])] {
        let mut bound = Object::of(Rect::new(-6000, 0, -1000, 4000));
        bound.layers = ["m1", "m2", "m3"].map(String::from).to_vec();
        for (layer, nm) in spaces {
            bound.spaces.insert(layer.to_string(), nm);
        }
        objects.insert(name.to_string(), bound);
    }
    let none = Ordered::new();
    let holds = |object: &str, half: i64, gap: i64| -> bool {
        let rect = objects.get(object).expect("the cell's shape").rect;
        let wire = at(
            "w",
            "w",
            &shape("m3", (-half, -half, half, half), "vss"),
            BTreeSet::new(),
        );
        let spaces = OrderSpaces {
            tech: &t,
            extents: ordered(vec![
                ("w".into(), vec![wire]),
                (
                    object.to_string(),
                    vec![placing::fixed(object, &Shape::new("", rect, ""))],
                ),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: 300,
            spaced: &Asked::default(),
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let graph = Graph {
            orders: vec![SpatialOrder {
                direction: Towards::LEFT_TO_RIGHT.into(),
                items: vec![object.into(), "w".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut cs = constraints(&[("w.x", rect.x1 + gap + half), ("w.y", 3300)]);
        graph_orders(&mut cs, &graph, &spaces, &[]).expect("the order");
        cs.solve().is_ok()
    };
    for (object, half, gap, held) in [
        ("metal.cells.X1.0", 1600, 350, false),
        ("metal.cells.X1.0", 1600, 400, true),
        ("metal.cells.X1.0", 150, 300, true),
        ("metal.cells.X2.0", 150, 350, false),
        ("metal.cells.X2.0", 150, 400, true),
        ("metal.cells.X2.0", 1600, 400, true),
        ("row.filled", 150, 350, false),
        ("row.filled", 150, 400, true),
        ("row.plain", 150, 300, true),
        ("row.plain", 1600, 350, false),
        ("row.plain", 1600, 400, true),
    ] {
        assert_eq!(holds(object, half, gap), held, "{object} {half} {gap}");
    }
}

#[test]
fn an_order_keeps_a_stub_of_a_wide_plate_at_the_plates_space_where_the_decks_read_pieces() {
    // gf180mcuD: a via's pad on m5, 0.5 um square, ordered right of an
    // object that stands for m5, a row of cells' bound whose cell's narrow
    // m5 at its edge asks m5's drawn space, 0.51 um. Alone, the pad keeps
    // that; as the end of a stub of a 12 um m5 plate, as the graph joins
    // them (`placing::PieceWidths`), it keeps MT.2b's 0.6 um, which the
    // decks hold the plate's merged metal to, a stub too
    // (`Layer.wide_stubs: WHOLE`). On m4, whose decks space the opened wide
    // region alone, a stub of a plate keeps its own width's space.
    let t = tech("gf180mcuD");
    let none = Ordered::new();
    let mut objects: Ordered<String, Object> = Ordered::new();
    for layer in ["m4", "m5"] {
        let mut bound = Object::of(Rect::new(-6000, 0, -1000, 4000));
        bound.layers = vec![layer.to_string()];
        bound.spaces.insert(layer.to_string(), 510);
        objects.insert(format!("row.{layer}"), bound);
    }
    let holds = |layer: &str, plate: bool, gap: i64| -> bool {
        let object = format!("row.{layer}");
        let rect = objects.get(object.as_str()).expect("the bound").rect;
        let pad = at(
            "v",
            "v",
            &shape(layer, (-250, -250, 250, 250), "x"),
            BTreeSet::new(),
        );
        let wide = placing::fixed(
            "plate",
            &Shape::new(layer, Rect::new(10_000, -6000, 30_000, 6000), "x"),
        );
        let stub = placing::fixed(
            "stub",
            &Shape::new(layer, Rect::new(0, -500, 10_000, 500), "x"),
        );
        let widths = if plate {
            PieceWidths::new(
                &t,
                [("plate", "p", "q", layer), ("stub", "q", "v", layer)],
                [&wide, &stub, &pad],
            )
            .expect("the rules")
        } else {
            PieceWidths::default()
        };
        let spaces = OrderSpaces {
            tech: &t,
            extents: ordered(vec![
                ("v".into(), vec![pad]),
                (
                    object.clone(),
                    vec![placing::fixed(&object, &Shape::new("", rect, ""))],
                ),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: 300,
            spaced: &Asked::default(),
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths,
        };
        let graph = Graph {
            orders: vec![SpatialOrder {
                direction: Towards::LEFT_TO_RIGHT.into(),
                items: vec![object.clone(), "v".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut cs = constraints(&[("v.x", rect.x1 + gap + 250), ("v.y", 2000)]);
        graph_orders(&mut cs, &graph, &spaces, &[]).expect("the order");
        cs.solve().is_ok()
    };
    for (layer, plate, gap, held) in [
        ("m5", false, 510, true),
        ("m5", true, 510, false),
        ("m5", true, 595, false),
        ("m5", true, 600, true),
        ("m4", true, 510, true),
    ] {
        assert_eq!(holds(layer, plate, gap), held, "{layer} {plate} {gap}");
    }
}

#[test]
fn order_construction_refuses_each_malformed_direction_list_and_extent() {
    let t = tech("sky130A");
    let none = Ordered::new();
    let spaces = OrderSpaces {
        tech: &t,
        extents: ordered(vec![
            ("a".into(), vec![extent("a", (0, 0, 400, 400), "a")]),
            ("b".into(), vec![extent("b", (0, 0, 400, 400), "b")]),
            ("empty".into(), vec![]),
        ]),
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &none,
        objects: &Ordered::new(),
        default_space: 0,
        spaced: &Asked::default(),
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
    };
    let valid = scoped(Towards::LEFT_TO_RIGHT, ["a", "b"], "m2", false);
    // The request rule permits only three directions, a nonempty list of
    // distinct items, and an extent with at least one shape for every item.
    // Labels identify the failing order; missing and present-but-empty
    // extents deliberately exercise different sides of the extent rule.
    let cases = [
        (
            SpatialOrder {
                direction: EnumValue::Unknown(9),
                ..valid.clone()
            },
            "unsupported direction",
        ),
        (
            SpatialOrder {
                items: vec![],
                ..valid.clone()
            },
            "list must be nonempty without repeated objects",
        ),
        (
            scoped(Towards::LEFT_TO_RIGHT, ["a", "a"], "m2", false),
            "list must be nonempty without repeated objects",
        ),
        (
            scoped(Towards::LEFT_TO_RIGHT, ["a", "missing"], "m2", false),
            "unknown or empty object missing",
        ),
        (
            SpatialOrder {
                name: "empty_extent".into(),
                ..scoped(Towards::LEFT_TO_RIGHT, ["a", "empty"], "m2", false)
            },
            "unknown or empty object empty",
        ),
    ];
    for (order, rule) in cases {
        let label = if order.name.is_empty() {
            "orders[0]"
        } else {
            "order empty_extent"
        };
        let graph = Graph {
            orders: vec![order],
            ..Default::default()
        };
        assert!(
            matches!(
                graph_orders(&mut constraints(&[]), &graph, &spaces, &[]),
                Err(Error::Layout(text)) if text == format!("{label}: {rule}")
            ),
            "{rule}"
        );
    }
    // A held order contributes no new bound even if its label differs:
    // coincident a and b remain feasible; without the hold they separate.
    for held in [false, true] {
        let mut cs = constraints(&[("a.x", 0), ("a.y", 0), ("b.y", 0)]);
        cs.add("$zero", "b.x", 0, "anchor", &[], "").unwrap();
        let graph = Graph {
            orders: vec![valid.clone()],
            ..Default::default()
        };
        let same = SpatialOrder {
            label: "another label".into(),
            ..valid.clone()
        };
        graph_orders(
            &mut cs,
            &graph,
            &spaces,
            if held {
                std::slice::from_ref(&same)
            } else {
                &[]
            },
        )
        .unwrap();
        let points: placing::Coordinates = cs.solve().unwrap().into_iter().collect();
        assert_eq!(
            points["b.x"],
            if held {
                0
            } else {
                400 + i128::from(t.space("m2", None).unwrap())
            }
        );
    }
}

#[test]
fn an_unscoped_cut_order_keeps_the_array_clearance_in_its_solved_geometry() {
    let t = tech("gf180mcuD");
    let cut = t
        .pdk()
        .layout
        .cuts
        .iter()
        .find(|c| c.name == "via1")
        .unwrap();
    // GF's V1.2b requires 360 nm between cuts of selected arrays,
    // stronger than the ordinary V1.2a cut space of 260 nm.
    let required = cut.array_space_nm;
    assert_eq!(required, 360);
    assert!(required > cut.space_nm);
    let a = at(
        "a",
        "a",
        &shape("via1", (0, 0, cut.size_nm, cut.size_nm), "a"),
        BTreeSet::new(),
    );
    let b = at(
        "b",
        "b",
        &shape("via1", (0, 0, cut.size_nm, cut.size_nm), "b"),
        BTreeSet::new(),
    );
    let none = Ordered::new();
    for array in [false, true] {
        let mut clustered = Clusters::default();
        if array {
            clustered
                .pairs
                .insert(("via1".into(), BTreeSet::from(["a".into(), "b".into()])));
            clustered.gaps.insert(
                "via1".into(),
                (required, i128::from(cut.array_reach_nm + t.grid())),
            );
        }
        let spaces = OrderSpaces {
            tech: &t,
            extents: ordered(vec![
                ("a".into(), vec![a.clone()]),
                ("b".into(), vec![b.clone()]),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &Ordered::new(),
            default_space: 0,
            spaced: &Asked::default(),
            clustered,
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let order = SpatialOrder {
            layers: vec![],
            ..scoped(Towards::LEFT_TO_RIGHT, ["a", "b"], "via1", false)
        };
        let points = solve_order(&spaces, order, &[("a.x", 0), ("a.y", 0), ("b.y", 0)]);
        assert_eq!(
            b.shape(&points).unwrap().rect.x0 - a.shape(&points).unwrap().rect.x1,
            if array { required } else { cut.space_nm }
        );
    }
}

#[test]
fn a_layerless_order_keeps_each_adjacent_gap_and_disjoint_scopes_add_none() {
    let t = tech("sky130A");
    let none = Ordered::new();
    let objects = ordered(vec![(
        "c".into(),
        Object {
            layers: vec!["m1".into()],
            spaces: ordered(vec![("m1".into(), 500)]),
            ..Object::of(Rect::new(0, 0, 400, 400))
        },
    )]);
    let spaces = OrderSpaces {
        tech: &t,
        extents: ordered(
            ["a", "b", "c"]
                .into_iter()
                .map(|name| {
                    (
                        name.into(),
                        vec![at(
                            name,
                            name,
                            &shape(if name == "b" { "m1" } else { "" }, (0, 0, 400, 400), ""),
                            BTreeSet::new(),
                        )],
                    )
                })
                .collect(),
        ),
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &none,
        objects: &objects,
        default_space: 280,
        spaced: &Asked::default(),
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
    };
    // a-b uses m1's drawn space (140 nm on sky130A), not the 280 nm default;
    // c's declared 500 nm on b's physical m1 holds b-c. A three-item order
    // must keep BOTH adjacent gaps, in either vertical direction.
    for (direction, items) in [
        (
            Towards::BOTTOM_TO_TOP,
            vec!["a".into(), "b".into(), "c".into()],
        ),
        (
            Towards::TOP_TO_BOTTOM,
            vec!["c".into(), "b".into(), "a".into()],
        ),
    ] {
        let order = SpatialOrder {
            direction: direction.into(),
            items,
            name: "stack".into(),
            ..Default::default()
        };
        let points = solve_order(
            &spaces,
            order,
            &[("a.x", 0), ("a.y", 0), ("b.x", 0), ("c.x", 0)],
        );
        assert_eq!(points["b.y"], 400 + 140);
        assert_eq!(points["c.y"], 400 + 140 + 400 + 500);
    }
    // Two layerless objects on an unscoped order still take `default_space`.
    let d_fp = at("d", "d", &shape("", (0, 0, 400, 400), ""), BTreeSet::new());
    let both_layerless = OrderSpaces {
        extents: ordered(vec![
            ("a".into(), spaces.extents.get("a").unwrap().clone()),
            ("d".into(), vec![d_fp]),
        ]),
        own: Ordered::new(),
        rooms: Ordered::new(),
        widened_by: &none,
        objects: &objects,
        default_space: 280,
        spaced: &Asked::default(),
        clustered: Clusters::default(),
        gaps: Default::default(),
        wide: Default::default(),
        widths: Default::default(),
        tech: &t,
    };
    let pair = SpatialOrder {
        direction: Towards::BOTTOM_TO_TOP.into(),
        items: vec!["a".into(), "d".into()],
        name: "layerless".into(),
        ..Default::default()
    };
    let pair_points = solve_order(&both_layerless, pair, &[("a.x", 0), ("a.y", 0), ("d.x", 0)]);
    assert_eq!(pair_points["d.y"], 400 + 280);
    let a = at(
        "a",
        "a",
        &shape("m1", (0, 0, 400, 400), "a"),
        BTreeSet::new(),
    );
    let b = extent("b", (0, 0, 400, 400), "b");
    let disjoint = OrderSpaces {
        extents: ordered(vec![("a".into(), vec![a]), ("b".into(), vec![b])]),
        ..spaces
    };
    for layers in [vec!["m3".into()], vec!["m1".into(), "m3".into()]] {
        // Neither scope contains a layer on which BOTH shapes face.
        // Difference construction adds no clearance in either case;
        // graph_orders separately refuses an item absent from the scope.
        let order = SpatialOrder {
            layers,
            ..scoped(Towards::LEFT_TO_RIGHT, ["a", "b"], "m1", false)
        };
        assert!(
            order_differences(&disjoint, &order, "scope")
                .unwrap()
                .is_empty()
        );
    }
}

#[test]
fn an_m1_order_against_a_layerless_rail_keeps_m1_spacing_unaffected_by_m5_and_m3() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        let m1_drawn = tech.drawn_space("m1", None, LeastRows::default()).unwrap();
        let m1_least = tech.space("m1", None).unwrap();
        let m2_drawn = tech.drawn_space("m2", None, LeastRows::default()).unwrap();
        let m5_drawn = tech.drawn_space("m5", None, LeastRows::default()).unwrap();
        let m3_drawn = tech.drawn_space("m3", None, LeastRows::default()).unwrap();
        assert!(m5_drawn > m1_drawn, "{pdk}");
        let rail = Object {
            net: "vss".into(),
            ..Object::of(Rect::new(0, 0, 1000, 400))
        };
        let objects = ordered(vec![("native.taps.rail".into(), rail)]);
        let rail_fp = at(
            "native.taps.rail",
            "native.taps.rail",
            &shape("", (0, 0, 1000, 400), ""),
            BTreeSet::new(),
        );
        let via_of = |net: &str| {
            vec![
                at(
                    "v",
                    "v",
                    &shape("m1", (0, 0, 200, 200), net),
                    BTreeSet::new(),
                ),
                at(
                    "v",
                    "v",
                    &shape("via1", (50, 50, 150, 150), net),
                    BTreeSet::new(),
                ),
                at(
                    "v",
                    "v",
                    &shape("m2", (-50, -50, 250, 250), net),
                    BTreeSet::new(),
                ),
            ]
        };
        let m2_room = at(
            "v",
            "v",
            &shape("m2", (-100, -100, 300, 300), "d"),
            BTreeSet::new(),
        );
        let none = Ordered::new();
        let spaced = spacings::spaces_asked(&tech, &[], &[]).unwrap();
        let unrelaxed = Asked::default();

        // Scoped `on m1` against a layerless rail: only `v`'s m1 footprint is
        // separated (not via1, m2, or m2's end-pad room), at `m1_drawn`,
        // regardless of whether `default_space` came from m3 or m5.
        for default_space in [m1_drawn, m3_drawn, m5_drawn] {
            let spaces = OrderSpaces {
                tech: &tech,
                extents: ordered(vec![
                    ("native.taps.rail".into(), vec![rail_fp.clone()]),
                    ("v".into(), via_of("d")),
                ]),
                own: Ordered::new(),
                rooms: ordered(vec![("v".into(), vec![m2_room.clone()])]),
                widened_by: &none,
                objects: &objects,
                default_space,
                spaced: &spaced,
                clustered: Clusters::default(),
                gaps: Default::default(),
                wide: Default::default(),
                widths: Default::default(),
            };
            let order = scoped(
                Towards::BOTTOM_TO_TOP,
                ["native.taps.rail", "v"],
                "m1",
                false,
            );
            let diffs = order_differences(&spaces, &order, "rail_m1").unwrap();
            assert_eq!(diffs.len(), 1, "{pdk} default={default_space}: {diffs:?}");
            assert_eq!(diffs[0].distance, i128::from(400 + m1_drawn), "{pdk}");
        }

        // Without relaxed drawn space (or on the same net `vss`), the scoped
        // `on m1` order takes `m1_least` (`layer_space("m1", "m1")`).
        for (net, asked) in [("d", &unrelaxed), ("vss", &spaced)] {
            let spaces = OrderSpaces {
                tech: &tech,
                extents: ordered(vec![
                    ("native.taps.rail".into(), vec![rail_fp.clone()]),
                    ("v".into(), via_of(net)),
                ]),
                own: Ordered::new(),
                rooms: Ordered::new(),
                widened_by: &none,
                objects: &objects,
                default_space: m5_drawn,
                spaced: asked,
                clustered: Clusters::default(),
                gaps: Default::default(),
                wide: Default::default(),
                widths: Default::default(),
            };
            let order = scoped(
                Towards::BOTTOM_TO_TOP,
                ["native.taps.rail", "v"],
                "m1",
                false,
            );
            let diffs = order_differences(&spaces, &order, "rail_m1").unwrap();
            assert_eq!(diffs.len(), 1, "{pdk} net={net}");
            assert_eq!(diffs[0].distance, i128::from(400 + m1_least), "{pdk}");
        }

        // Unscoped order against the rail: every selected footprint of the
        // layered item keeps the largest `drawn_layer_space` across that
        // layered item's selected footprints, never `default_space` (`m5_drawn`).
        let via1_least = spacing::layer_space(&tech, "via1", "via1").unwrap();
        let via_most = m1_drawn.max(via1_least).max(m2_drawn);
        let spaces = OrderSpaces {
            tech: &tech,
            extents: ordered(vec![
                ("native.taps.rail".into(), vec![rail_fp.clone()]),
                ("v".into(), via_of("d")),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: m5_drawn,
            spaced: &spaced,
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let unscoped = SpatialOrder {
            direction: Towards::BOTTOM_TO_TOP.into(),
            items: vec!["native.taps.rail".into(), "v".into()],
            name: "rail_all".into(),
            ..Default::default()
        };
        let points = solve_order(
            &spaces,
            unscoped.clone(),
            &[
                ("native.taps.rail.x", 0),
                ("native.taps.rail.y", 0),
                ("v.x", 0),
            ],
        );
        // v's m2 footprint starts at y = -50, so it binds v.y >= 400 + 50 + via_most.
        assert_eq!(points["v.y"], i128::from(400 + 50 + via_most), "{pdk}");

        // Where a smaller-spacing pad (m1, y0 = -200) protrudes farther toward
        // the rail than a larger-spacing pad (m3, y0 = 0), an unscoped order
        // still keeps the layered item's largest drawn space (m3_drawn, not
        // m1_drawn and not m5_drawn), in both item orders; while an `own`
        // order selecting only the m1 footprint keeps m1_drawn.
        let protruding_m1 = vec![
            at(
                "v",
                "v",
                &shape("m1", (-100, -200, 300, 200), "d"),
                BTreeSet::new(),
            ),
            at(
                "v",
                "v",
                &shape("m3", (0, 0, 200, 200), "d"),
                BTreeSet::new(),
            ),
        ];
        let spaces = OrderSpaces {
            tech: &tech,
            extents: ordered(vec![
                ("native.taps.rail".into(), vec![rail_fp.clone()]),
                ("v".into(), protruding_m1.clone()),
            ]),
            own: ordered(vec![("v".into(), vec![protruding_m1[0].clone()])]),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: m5_drawn,
            spaced: &spaced,
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let points = solve_order(
            &spaces,
            unscoped,
            &[
                ("native.taps.rail.x", 0),
                ("native.taps.rail.y", 0),
                ("v.x", 0),
            ],
        );
        assert_eq!(points["v.y"], i128::from(400 + 200 + m3_drawn), "{pdk}");

        // Reversed (layered item below layerless rail): m1 protrudes to y1 = 200
        // (same as m3), or let m1 protrude to y1 = 300 so m1 sets the gap.
        let protruding_m1_up = vec![
            at(
                "v",
                "v",
                &shape("m1", (-100, 0, 300, 300), "d"),
                BTreeSet::new(),
            ),
            at(
                "v",
                "v",
                &shape("m3", (0, 0, 200, 200), "d"),
                BTreeSet::new(),
            ),
        ];
        let spaces_rev = OrderSpaces {
            tech: &tech,
            extents: ordered(vec![
                ("native.taps.rail".into(), vec![rail_fp]),
                ("v".into(), protruding_m1_up),
            ]),
            own: Ordered::new(),
            rooms: Ordered::new(),
            widened_by: &none,
            objects: &objects,
            default_space: m5_drawn,
            spaced: &spaced,
            clustered: Clusters::default(),
            gaps: Default::default(),
            wide: Default::default(),
            widths: Default::default(),
        };
        let unscoped_rev = SpatialOrder {
            direction: Towards::BOTTOM_TO_TOP.into(),
            items: vec!["v".into(), "native.taps.rail".into()],
            name: "v_below_rail".into(),
            ..Default::default()
        };
        let points_rev = solve_order(
            &spaces_rev,
            unscoped_rev,
            &[("v.x", 0), ("v.y", 0), ("native.taps.rail.x", 0)],
        );
        assert_eq!(
            points_rev["native.taps.rail.y"],
            i128::from(300 + m3_drawn),
            "{pdk}"
        );

        // With `own: true`, only `v`'s selected `own` footprint (m1) enters
        // the unscoped order, so `m1_drawn` applies (not `m3_drawn`).
        let unscoped_own = SpatialOrder {
            direction: Towards::BOTTOM_TO_TOP.into(),
            items: vec!["native.taps.rail".into(), "v".into()],
            name: "rail_own".into(),
            own: true,
            ..Default::default()
        };
        let points_own = solve_order(
            &spaces,
            unscoped_own,
            &[
                ("native.taps.rail.x", 0),
                ("native.taps.rail.y", 0),
                ("v.x", 0),
            ],
        );
        assert_eq!(points_own["v.y"], i128::from(400 + 200 + m1_drawn), "{pdk}");
    }
}

#[test]
fn a_runs_area_rule_sets_length_and_no_area_leaves_one_grid_step() {
    let run = seg("run", "m2", "a", "b", RIGHT, 0);
    let pads = [s("m2", -190, -140, 190, 140)];
    for area in [0, 144400] {
        let mut pdk = descriptor("gf180mcuD");
        pdk.layout
            .get_or_insert_default()
            .layers
            .iter_mut()
            .find(|l| l.name == "m2")
            .unwrap()
            .min_area_nm2 = area;
        let tech = Tech::new(pdk).unwrap();
        let length = least_length(&tech, &run, &pads, &pads, 280).unwrap();
        // The overlapping 380-by-280 pads and the wire form a rectangle
        // (length+380)*280. At 135 it is 144200, at 140 it is 145600.
        // With no area rule the directed run needs just one 5 nm step.
        assert_eq!(length, if area == 0 { 5 } else { 140 });
    }
}

// ---------------------------------------------------------------------------
// The withins' differences.

/// A within of `item` in `object`, at `end`, on `layers`, named `c`.
fn within(item: &str, object: &str, end: End, layers: &[&str]) -> Within {
    Within {
        name: "c".into(),
        item: item.into(),
        object: object.into(),
        end: EnumValue::from(end),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        ..Default::default()
    }
}

/// A shape of `owner` on `layer` whose left and right edges stand at
/// `variable` plus `x0` and plus `x1`.
fn edged(owner: &str, layer: &str, variable: &str, x0: i128, x1: i128) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: if layer.is_empty() { "" } else { "n" }.into(),
        x0: Expr::new(variable, x0),
        y0: Expr::new("$zero", 0),
        x1: Expr::new(variable, x1),
        y1: Expr::new("$zero", 100),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// A via `v`'s pads about its point: on m1 260 nm wide, on m2 320.
fn via_pads() -> Vec<Footprint> {
    vec![
        edged("v", "m1", "v.x", -130, 130),
        edged("v", "m2", "v.x", -160, 160),
    ]
}

/// The differences that `w` states of `held` in `object`, labelled `c`.
fn within_rows(w: &Within, held: &[Footprint], object: &Footprint) -> Result<Vec<String>, Error> {
    let rows = within_differences(w, held, object, "c", &Ordered::new(), 5)?;
    Ok(rows.iter().map(w_text).collect())
}

fn w_text(d: &Wide) -> String {
    w(d)
}

#[test]
fn a_within_holds_the_outermost_of_its_items_shapes_between_the_objects_edges() {
    // A band from 1000 to 2000 nm of frame f's variable; the via's pads
    // about v.x, m1's 130 nm either side and m2's 160. Each side's row
    // reads the outermost offset of the variable that both pads' edges
    // stand at: v.x - 160 >= f + 1000, so v.x >= f + 1160, and
    // v.x + 160 <= f + 2000, so f >= v.x - 1840. Of m1 alone, 130: 1130
    // and -1870. A row from the first pad alone, m1's, would give 1130
    // where both are held, and one from the innermost too.
    let band = edged("band", "", "$frame.f", 1000, 2000);
    let both = within("v", "band", End::NEITHER, &[]);
    assert_eq!(
        within_rows(&both, &via_pads(), &band).unwrap(),
        [
            "$frame.f -> v.x 1160 'c: v within band, at or right of its left end' [v, band]",
            "v.x -> $frame.f -1840 'c: v within band, at or left of its right end' [v, band]",
        ]
    );
    let m1 = within("v", "band", End::NEITHER, &["m1"]);
    assert_eq!(
        within_rows(&m1, &via_pads(), &band).unwrap(),
        [
            "$frame.f -> v.x 1130 'c: v within band, at or right of its left end on m1' [v, band]",
            "v.x -> $frame.f -1870 'c: v within band, at or left of its right end on m1' [v, band]",
        ]
    );
    // A segment's wire, 140 nm wide, from a.x to b.x: its left edge at
    // a.x - 70, its right at b.x + 70, each of its own variable, and its
    // ends' pads (not given: an order of its own shapes leaves them out).
    let wire = [Footprint {
        x1: Expr::new("b.x", 70),
        ..edged("s", "m2", "a.x", -70, 70)
    }];
    assert_eq!(
        within_rows(&within("s", "band", End::NEITHER, &[]), &wire, &band).unwrap(),
        [
            "$frame.f -> a.x 1070 'c: s within band, at or right of its left end' [s, band]",
            "b.x -> $frame.f -1930 'c: s within band, at or left of its right end' [s, band]",
        ]
    );
    // An item's sizes, where something widens it, end each reason, as an
    // order's do.
    let mut widened = Ordered::new();
    widened.insert("v".to_string(), "its pads 0.32 um across".to_string());
    let rows = within_differences(&m1, &via_pads(), &band, "c", &widened, 5).unwrap();
    assert_eq!(
        rows[0].reason,
        "c: v within band, at or right of its left end on m1, v its pads 0.32 um across"
    );
}

#[test]
fn an_end_holds_the_edge_flush_or_less_than_a_grid_step_inside() {
    // On the 5 nm grid, the via's point and the frame's offset are
    // multiples of 5, so the pad's edge v.x +- 130 is too: an object's edge
    // off the grid can't be met exactly. At the right end, the right edge
    // of m1's pad stands at the greatest multiple of 5 at or left of the
    // band's, here -997: v.x - f = floor((-997 - 130) / 5) * 5 = -1130, so
    // the pad's edge stands at -1000, 3 nm inside. Truncating toward 0
    // gives -1125, and rounding up too, the pad's edge at -995, outside.
    let right = edged("band", "", "$frame.f", -3000, -997);
    let at_right = within("v", "band", End::RIGHT, &["m1"]);
    assert_eq!(
        within_rows(&at_right, &via_pads(), &right).unwrap(),
        [
            "$frame.f -> v.x -2870 'c: v within band, at or right of its left end on m1' [v, band]",
            "$frame.f -> v.x -1130 'c: v at band\\'s right end on m1' [v, band]",
            "v.x -> $frame.f 1130 'c: v at band\\'s right end on m1' [v, band]",
        ]
    );
    // At the left end, the least multiple of 5 at or right of the band's
    // left edge, 1003: v.x - f = ceil((1003 + 130) / 5) * 5 = 1135, the
    // pad's left edge at 1005, 2 nm inside. Rounding down, or truncating,
    // gives 1130 and the edge at 1000, outside.
    let left = edged("band", "", "$frame.f", 1003, 3000);
    let at_left = within("v", "band", End::LEFT, &["m1"]);
    assert_eq!(
        within_rows(&at_left, &via_pads(), &left).unwrap(),
        [
            "$frame.f -> v.x 1135 'c: v at band\\'s left end on m1' [v, band]",
            "v.x -> $frame.f -1135 'c: v at band\\'s left end on m1' [v, band]",
            "v.x -> $frame.f -2870 'c: v within band, at or left of its right end on m1' [v, band]",
        ]
    );
    // Solved with the frame pinned at 400, the pads' edges stand so: the
    // equality is the only point, whatever the solve prefers.
    for (w, object, side, edge) in [
        (&at_right, &right, "right", 400 - 1000),
        (&at_left, &left, "left", 400 + 1005),
    ] {
        let mut cs = constraints(&[("$frame.f", 400)]);
        for d in within_differences(w, &via_pads(), object, "c", &Ordered::new(), 5).unwrap() {
            cs.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "c")
                .unwrap();
        }
        let points: placing::Coordinates = cs
            .solve()
            .unwrap()
            .into_iter()
            .chain([("$frame.f".to_string(), 400), ("$zero".to_string(), 0)])
            .collect();
        let pad = via_pads()[0].shape(&points).unwrap().rect;
        assert_eq!(
            if side == "right" { pad.x1 } else { pad.x0 },
            edge,
            "{side}"
        );
    }
}

#[test]
fn each_variable_keeps_its_outermost_edge_and_a_within_of_no_shape_is_refused() {
    // Shapes whose right edges stand at two variables, a pad's at a
    // variable of its own and another's at v.x, both left edges at v.x:
    // between the edges, each variable's outermost edge is held, three
    // rows, one left and two right. At the right end, on m1, the one
    // variable there, `$pad.v.m1.x1`, takes the end; a plain via's pads on
    // two layers stand at one variable, v.x, which the end takes, m2's the
    // outermost: an end that read the first shape's offset, m1's 130,
    // would hold v.x at 870. The left end reads the left edges alone.
    let band = edged("band", "", "$zero", 0, 1000);
    let chosen = [
        Footprint {
            x1: Expr::new("$pad.v.m1.x1", 0),
            ..edged("v", "m1", "v.x", -130, 130)
        },
        edged("v", "m2", "v.x", -160, 160),
    ];
    assert_eq!(
        within_rows(&within("v", "band", End::NEITHER, &[]), &chosen, &band)
            .unwrap()
            .len(),
        3
    );
    assert_eq!(
        within_rows(&within("v", "band", End::RIGHT, &["m1"]), &chosen, &band).unwrap()[1..],
        [
            "$zero -> $pad.v.m1.x1 1000 'c: v at band\\'s right end on m1' [v, band]",
            "$pad.v.m1.x1 -> $zero -1000 'c: v at band\\'s right end on m1' [v, band]",
        ]
    );
    assert_eq!(
        within_rows(&within("v", "band", End::RIGHT, &[]), &via_pads(), &band).unwrap()[1..],
        [
            "$zero -> v.x 840 'c: v at band\\'s right end' [v, band]",
            "v.x -> $zero -840 'c: v at band\\'s right end' [v, band]",
        ]
    );
    assert_eq!(
        within_rows(&within("v", "band", End::LEFT, &[]), &chosen, &band)
            .unwrap()
            .len(),
        4
    );
    assert_eq!(
        within_rows(
            &within("v", "band", End::NEITHER, &["m3"]),
            &via_pads(),
            &band
        )
        .map_err(|e| failure(&e)),
        Err("LayoutError: c: v has no shape on m3".to_string())
    );
}

#[test]
fn a_via_before_its_room_is_known_is_held_by_its_point_whatever_its_end() {
    // The single-cut pass's form: v.x at or right of the band's left edge,
    // f + 1000, and at or left of its right edge, f + 2000, at a right end
    // on m1 as within: no pad's offset, which the room that the pass
    // doesn't know decides, and no equality, which a pad of another room
    // would break.
    let band = edged("band", "", "$frame.f", 1000, 2000);
    let rows: Vec<String> = within_point_differences(
        &within("v", "band", End::RIGHT, &["m1"]),
        &["v.x".to_string()],
        &band,
        "c",
        true,
    )
    .iter()
    .map(w_text)
    .collect();
    assert_eq!(
        rows,
        [
            "$frame.f -> v.x 1000 'c: v within band, its point at or right of its left end, \
             whatever its cuts' [v, band]",
            "v.x -> $frame.f -2000 'c: v within band, its point at or left of its right end, \
             whatever its cuts' [v, band]",
        ]
    );
}

#[test]
fn a_within_by_its_points_holds_each_point_between_the_edges() {
    // A segment's two ends' points, a.x and b.x, within a band from 1003
    // to 1997 of frame f's variable: each at or right of f + 1003, then
    // each at or left of f + 1997, the edges' offsets exact, which
    // `Constraints::add` rounds up to the grid as it rounds an edge's
    // bound. A form that held the first point alone, a segment's start,
    // would leave b.x free: two rows.
    let band = edged("band", "", "$frame.f", 1003, 1997);
    let held = Within {
        points: true,
        ..within("s", "band", End::NEITHER, &[])
    };
    let rows = |points: &[&str]| -> Vec<String> {
        let points: Vec<String> = points.iter().map(|p| p.to_string()).collect();
        within_point_differences(&held, &points, &band, "c", false)
            .iter()
            .map(w_text)
            .collect()
    };
    assert_eq!(
        rows(&["a.x", "b.x"]),
        [
            "$frame.f -> a.x 1003 'c: s within band, its points at or right of its left end' [s, band]",
            "$frame.f -> b.x 1003 'c: s within band, its points at or right of its left end' [s, band]",
            "a.x -> $frame.f -1997 'c: s within band, its points at or left of its right end' [s, band]",
            "b.x -> $frame.f -1997 'c: s within band, its points at or left of its right end' [s, band]",
        ]
    );
    // A via's one point, "its point", with nothing of its cuts: by its
    // point, the via's room is no matter.
    assert_eq!(
        rows(&["v.x"]),
        [
            "$frame.f -> v.x 1003 'c: s within band, its point at or right of its left end' [s, band]",
            "v.x -> $frame.f -1997 'c: s within band, its point at or left of its right end' [s, band]",
        ]
    );
    // Held so with the frame pinned at 0, each point stands inside the
    // edges, on the grid: at or right of 1005, the least multiple of 5 at
    // or right of 1003, and at or left of 1995. At 1996, past 1995, it
    // stands nowhere; a bound rounded outward, to 2000, would take it.
    for (at, holds) in [(1995, true), (1996, false)] {
        let mut cs = constraints(&[("$frame.f", 0)]);
        for d in within_point_differences(&held, &["a.x".to_string()], &band, "c", false) {
            cs.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "c")
                .unwrap();
        }
        cs.add("$zero", "a.x", at, "at least", &[], "").unwrap();
        let solved = cs.solve();
        assert_eq!(solved.is_ok(), holds, "{at}");
        if let Ok(points) = solved {
            assert!(points.contains(&("a.x".to_string(), 1995)), "{points:?}");
        }
    }
    // Unbounded but by the band, the least point that the differences
    // allow, which their solve gives.
    let mut cs = constraints(&[("$frame.f", 0)]);
    for d in within_point_differences(&held, &["a.x".to_string()], &band, "c", false) {
        cs.add(&d.before, &d.after, d.distance, &d.reason, &d.names, "c")
            .unwrap();
    }
    let points = cs.solve().unwrap();
    assert!(points.contains(&("a.x".to_string(), 1005)), "{points:?}");
}

/// The lanes of `an_accesss_bounds_above_and_below_are_held_in_64_bits`'
/// access, its landing's pad about its point, with native metal of
/// another net below its window, `obstacle`, which moves with the row and
/// the frame whose offsets `rows_at` gives (`shape_rows`, `shape_frames`).
#[allow(clippy::too_many_arguments)]
fn held_lanes<'a>(
    tech: &'a Tech,
    graph: &'a Graph,
    nodes: &'a Ordered<String, Node>,
    placed: &'a [Shape],
    obstacle: &Shape,
    shape_rows: &'a Ordered<Shape, String>,
    shape_frames: &'a Ordered<Shape, String>,
    rows_at: &'a Ordered<String, i64>,
    spaced: &'a Asked,
) -> Lanes<'a> {
    Lanes {
        tech,
        graph,
        nodes,
        caps: ordered(vec![
            (
                "pa".to_string(),
                vec![shape("m1", (-200, -70, 200, 70), "x")],
            ),
            (
                "L".to_string(),
                vec![shape("m1", (-100, -100, 100, 100), "x")],
            ),
        ]),
        access_choice: Ordered::new(),
        placed_shapes: placed,
        placed_terminals: ordered(vec![(
            "pa".to_string(),
            shape("m1", (-1200, -800, -800, 1200), "x"),
        )]),
        pin_sites: Ordered::new(),
        pin_orient_alts: Ordered::new(),
        drawn_by_layer: ordered(vec![("m1".to_string(), vec![obstacle.clone()])]),
        spaced,
        shape_rows,
        // No shape whose top another row stands by.
        shape_tops: Box::leak(Box::new(Ordered::new())),
        shape_frames,
        pin_frames: Box::leak(Box::new(Ordered::new())),
        pin_rows: Box::leak(Box::new(Ordered::new())),
        rows_at,
    }
}

#[test]
fn a_landings_bound_as_read_is_held_moved_with_its_obstacles_row_and_frame() {
    // The decide pass reads the access's bound above the native metal below
    // its window, which moves with the row r and the frame f, with their
    // offsets there (`landing_bounds`); where the rows stand 600 nm higher
    // and the frame 200 nm right, the draw pass holds it moved as much,
    // from the row's offset by the same distance (`held_bounds`): the
    // bound and the difference that reading it again there gives, where no
    // proof sets the metal clear.
    let tech = tech("sky130A");
    let graph = Graph {
        nodes: vec![pin("pa", "pa"), via_node("L", "m1", "m2")],
        segments: vec![seg("e", "m1", "pa", "L", UP, 0)],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "L".into(),
            side: EnumValue::from(AccessSide::UP),
            ..Default::default()
        }],
        ..Default::default()
    };
    let nodes = nodes_of_graph(&graph);
    let spaced = Asked::default();
    let placed = vec![shape("m1", (-1300, -900, -700, 1300), "x")];
    let read_at = |obstacle: &Shape, row: i64, frame: i64| {
        let rows = ordered(vec![(obstacle.clone(), "$row.r".to_string())]);
        let frames = ordered(vec![(obstacle.clone(), "$frame.f".to_string())]);
        let at = ordered(vec![
            ("$row.r".to_string(), row),
            ("$frame.f".to_string(), frame),
        ]);
        (rows, frames, at)
    };
    let obstacle = shape("m1", (-1150, -2000, -950, -1500), "q");
    let (rows, frames, at) = read_at(&obstacle, 1000, 300);
    let lanes = held_lanes(
        &tech, &graph, &nodes, &placed, &obstacle, &rows, &frames, &at, &spaced,
    );
    let pinned = [("$row.r", 1000), ("$frame.f", 300)];
    let (edges, bounds) =
        access_bounds(&lanes, &mut constraints(&pinned), None, None).expect("a bound");
    let read = landing_bounds(&lanes, &bounds);
    let m1_space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1 drawn space");
    assert_eq!(m1_space, 140);
    assert_eq!(
        read,
        [LandingBound {
            bound: AccessBound {
                access: "acc".into(),
                obstacle: obstacle.clone(),
                side: BoundSide::Above,
                limit: -1500 + m1_space + 100,
            },
            row: "$row.r".into(),
            row_offset: 1000,
            frame: "$frame.f".into(),
            frame_offset: 300,
        }]
    );
    // The rows and the frame placed again: the metal moved with them.
    let moved = shape("m1", (-950, -1400, -750, -900), "q");
    let (rows, frames, at) = read_at(&moved, 1600, 500);
    let again = held_lanes(
        &tech, &graph, &nodes, &placed, &moved, &rows, &frames, &at, &spaced,
    );
    let (held_edges, held) = held_bounds(&again, &read).expect("the bound held");
    assert_eq!(
        held,
        [AccessBound {
            access: "acc".into(),
            obstacle: moved.clone(),
            side: BoundSide::Above,
            limit: -900 + m1_space + 100,
        }]
    );
    assert_eq!(
        (
            &held_edges[0].before,
            &held_edges[0].after,
            held_edges[0].distance
        ),
        (&edges[0].before, &edges[0].after, edges[0].distance)
    );
    assert_eq!(
        held_edges[0].reason,
        format!("acc: access above native m1 (q) {}", moved.rect)
    );
    // Read again there, where no proof sets the metal clear: the same bound
    // and the same difference.
    let pinned = [("$row.r", 1600), ("$frame.f", 500)];
    let (again_edges, again_bounds) =
        access_bounds(&again, &mut constraints(&pinned), None, None).expect("a bound");
    assert_eq!(again_bounds, held);
    let words = |e: &Wide| {
        (
            e.before.clone(),
            e.after.clone(),
            e.distance,
            e.reason.clone(),
        )
    };
    assert_eq!(words(&again_edges[0]), words(&held_edges[0]));
}

#[test]
fn a_held_landings_bound_of_what_the_request_lacks_is_refused() {
    // A decision's bound of an access that the graph lacks, of a variable
    // that the rows lack, or moved past 64 bits, each a LayoutError.
    let tech = tech("sky130A");
    let graph = Graph {
        nodes: vec![pin("pa", "pa"), via_node("L", "m1", "m2")],
        segments: vec![seg("e", "m1", "pa", "L", UP, 0)],
        accesses: vec![NativeAccess {
            name: "acc".into(),
            pin: "pa".into(),
            landing: "L".into(),
            side: EnumValue::from(AccessSide::UP),
            ..Default::default()
        }],
        ..Default::default()
    };
    let nodes = nodes_of_graph(&graph);
    let spaced = Asked::default();
    let placed = vec![shape("m1", (-1300, -900, -700, 1300), "x")];
    let obstacle = shape("m1", (-1150, -2000, -950, -1500), "q");
    let none: Ordered<Shape, String> = Ordered::new();
    let at = ordered(vec![("$row.r".to_string(), i64::MAX)]);
    let lanes = held_lanes(
        &tech, &graph, &nodes, &placed, &obstacle, &none, &none, &at, &spaced,
    );
    let bound = LandingBound {
        bound: AccessBound {
            access: "acc".into(),
            obstacle: obstacle.clone(),
            side: BoundSide::Above,
            limit: -1120,
        },
        row: "$row.r".into(),
        row_offset: i64::MIN,
        frame: "$zero".into(),
        frame_offset: 0,
    };
    for (edited, words) in [
        (
            LandingBound {
                bound: AccessBound {
                    access: "gone".into(),
                    ..bound.bound.clone()
                },
                ..bound.clone()
            },
            "decided bound of access 'gone': the graph has no such access".to_string(),
        ),
        (
            LandingBound {
                frame: "$frame.f".into(),
                ..bound.clone()
            },
            "decided bound of access 'acc': '$frame.f' names no row's or frame's offset"
                .to_string(),
        ),
        (
            bound.clone(),
            format!(
                "decided bound of access 'acc': moved with its obstacle's row by {} nm and its \
                 frame by 0 nm, past the 64 bits in which its message holds it",
                i128::from(i64::MAX) - i128::from(i64::MIN)
            ),
        ),
    ] {
        assert_eq!(
            held_bounds(&lanes, &[edited]),
            Err(Error::Layout(words.clone())),
            "{words}"
        );
    }
}

#[test]
fn order_differences_with_omits_room_bounds_and_records_facing_metadata() {
    // An end-pad room in `spaces.rooms` emits its own difference in `diffs`
    // (identical to `order_differences`), but `order_differences_with` omits
    // every `room.is_some()` pair from `bounds` so a room cannot falsely
    // dominate a near_sides pair. `first_faces` / `second_faces` are true when
    // facing a same-layer conductor and false against a layerless object.
    let t = tech("gf180mcuD");
    let none = Ordered::new();
    let pad = at(
        "v",
        "v",
        &shape("m1", (-130, -130, 130, 130), "a"),
        BTreeSet::new(),
    );
    let room = at(
        "v",
        "v",
        &shape("m1", (-250, -130, 250, 130), "a"),
        BTreeSet::new(),
    );
    let wire = placing::fixed("w", &shape("m1", (0, 0, 200, 200), "b"));
    let obj_fp = placing::fixed("obj", &shape("", (0, 0, 200, 200), ""));
    let zero_obj_fp = placing::fixed("zero_obj", &shape("", (0, 0, 200, 200), ""));
    let mut zero_obj = Object::of(Rect::new(0, 0, 200, 200));
    zero_obj.layers = vec!["m1".into()];
    zero_obj.spaces.insert("m1".into(), 0);
    let objects = ordered(vec![
        ("obj".to_string(), Object::of(Rect::new(0, 0, 200, 200))),
        ("zero_obj".to_string(), zero_obj),
    ]);
    let spaces = OrderSpaces {
        tech: &t,
        extents: ordered(vec![
            ("v".into(), vec![pad.clone()]),
            ("w".into(), vec![wire.clone()]),
            ("obj".into(), vec![obj_fp.clone()]),
            ("zero_obj".into(), vec![zero_obj_fp.clone()]),
        ]),
        own: Ordered::new(),
        rooms: ordered(vec![("v".into(), vec![room])]),
        objects: &objects,
        default_space: 230,
        widened_by: &none,
        spaced: &Asked::default(),
        clustered: Clusters::default(),
        widths: PieceWidths::default(),
        gaps: Default::default(),
        wide: Default::default(),
    };
    let vw = SpatialOrder {
        direction: Towards::LEFT_TO_RIGHT.into(),
        items: vec!["v".into(), "w".into()],
        layers: vec!["m1".into()],
        ..Default::default()
    };
    let plain = order_differences(&spaces, &vw, "o").expect("diffs");
    let (diffs, bounds) = order_differences_with(&spaces, &vw, "o").expect("diffs+bounds");
    assert_eq!(diffs, plain);
    assert_eq!(
        diffs.len(),
        2,
        "must emit both the pad difference and the room difference"
    );
    assert_eq!(
        bounds.len(),
        1,
        "room difference must be omitted from OrderBounds"
    );
    assert!(bounds[0].across);
    assert!(bounds[0].first_faces);
    assert!(bounds[0].second_faces);
    assert!(!bounds[0].zero_override);
    assert_eq!(
        bounds[0].kept,
        i128::from(t.space("m1", None).expect("m1 space"))
    );
    assert_eq!(bounds[0].base_kept, bounds[0].kept);
    assert_eq!(bounds[0].first_owner, "v");
    assert_eq!(bounds[0].second_owner, "w");
    assert_eq!(bounds[0].first_edges, [pad.x0, pad.y0, pad.x1, pad.y1]);
    assert_eq!(bounds[0].second_edges, [wire.x0, wire.y0, wire.x1, wire.y1]);

    // Against a layerless object (`layers = []`, `no_layers = false`),
    // `layers_of` returns None so `first_faces` is false.
    let v_obj = SpatialOrder {
        direction: Towards::BOTTOM_TO_TOP.into(),
        items: vec!["v".into(), "obj".into()],
        ..Default::default()
    };
    let (diffs_obj, bounds_obj) =
        order_differences_with(&spaces, &v_obj, "o").expect("diffs+bounds");
    assert_eq!(diffs_obj.len(), 2);
    assert_eq!(bounds_obj.len(), 1);
    assert!(!bounds_obj[0].across);
    assert!(!bounds_obj[0].first_faces);
    assert!(!bounds_obj[0].second_faces);
    assert!(!bounds_obj[0].zero_override);

    // Against an object listing m1 with explicit own_space == 0: `first_faces`
    // is true, but `zero_override` is true and `kept == 0`.
    let v_zero = SpatialOrder {
        direction: Towards::LEFT_TO_RIGHT.into(),
        items: vec!["v".into(), "zero_obj".into()],
        ..Default::default()
    };
    let (_, bounds_zero) = order_differences_with(&spaces, &v_zero, "o").expect("diffs+bounds");
    assert_eq!(bounds_zero.len(), 1);
    assert!(bounds_zero[0].first_faces);
    assert!(bounds_zero[0].zero_override);
    assert_eq!(bounds_zero[0].kept, 0);
    assert_eq!(bounds_zero[0].base_kept, 0);
}

/// Two m2 wires, `sa` from the junction `a` left to `c` and `sb` from `b`
/// right to `d`, with the correspondence `c` and the wires' far ends past
/// `a` and `b`, each on its axis and at its end of its run (`ends`), held
/// as `correspondences` holds them: its rows, or its refusal.
fn overhung_images(
    c: Correspondence,
    ends: &[(&str, &str, &'static str, bool)],
) -> Result<Vec<String>, String> {
    let mut m = first("sky130A");
    correspondence_graph(&mut m, "");
    let g = graph_of(&mut m);
    g.nodes.push(junction("c", "m2", false));
    g.nodes.push(junction("d", "m2", false));
    g.segments.push(seg("sa", "m2", "c", "a", RIGHT, 0));
    g.segments.push(seg("sb", "m2", "b", "d", RIGHT, 0));
    g.correspondences = vec![c];
    let r = request(&m);
    let overhangs: Vec<OverhangEnd> = ends
        .iter()
        .map(|&(segment, node, axis, high)| OverhangEnd {
            variable: format!("$overhang.{segment}.{}", if high { "high" } else { "low" }),
            segment: segment.into(),
            node: node.into(),
            layer: "m2".into(),
            net: "x".into(),
            axis,
            high,
            wide: 140,
        })
        .collect();
    let mut cs = constraints(&[]);
    correspondences(
        &mut cs,
        &r.graph,
        &nodes_of(&r),
        &terminals_of(&r),
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        &overhangs,
    )
    .map_err(|e| failure(&e))?;
    Ok(state(&cs))
}

fn graph_of(m: &mut Message_) -> &mut Graph {
    m.graph.get_or_insert_default()
}

#[test]
fn a_correspondence_holds_each_wire_s_far_end_with_its_image_s() {
    use Transform::{MIRROR_X, MIRROR_Y};
    let mirrored = || corr("cm", MIRROR_X, &[("a", "b")], ("pa", "pb"), &[]);
    // Mirrored left to right, sa's far end past a, its high end, is sb's
    // past b, its low end: reflected about the pins' centre, as a and b are.
    let rows = overhung_images(
        mirrored(),
        &[("sa", "a", "x", true), ("sb", "b", "x", false)],
    )
    .expect("held");
    let reflected: Vec<&String> = rows
        .iter()
        .filter(|r| r.contains("$overhang.sa.high*1") && r.contains("$overhang.sb.low*1"))
        .collect();
    assert_eq!(reflected.len(), 1, "{rows:#?}");
    assert!(
        reflected[0].contains("cm: mirror_x a, b, the far ends of their wires about pa, pb (x)"),
        "{reflected:?}"
    );
    // Its image must stand past b the other way: a high end's image as a
    // high end, or none, is refused, from either side.
    for ends in [
        vec![("sa", "a", "x", true), ("sb", "b", "x", true)],
        vec![("sa", "a", "x", true)],
    ] {
        assert_eq!(
            overhung_images(mirrored(), &ends),
            Err(
                "LayoutError: cm: mirror_x a, b: sa's wire stands past a along x, but no wire of \
                 m2 stands past b the way that mirror_x turns it"
                    .to_string()
            )
        );
    }
    assert_eq!(
        overhung_images(mirrored(), &[("sb", "b", "x", false)]),
        Err(
            "LayoutError: cm: mirror_x b, a: sb's wire stands past b along x, but no wire of m2 \
             stands past a the way that mirror_x turns it"
                .to_string()
        )
    );
    // Mirrored top to bottom, x is kept: a high end's image is a high end,
    // held alike, two differences.
    let rows = overhung_images(
        corr("cy", MIRROR_Y, &[("a", "b")], ("pa", "pb"), &[]),
        &[("sa", "a", "x", true), ("sb", "b", "x", true)],
    )
    .expect("held");
    for (from, to) in [
        ("$overhang.sa.high", "$overhang.sb.high"),
        ("$overhang.sb.high", "$overhang.sa.high"),
    ] {
        assert!(
            rows.iter()
                .any(|r| r.starts_with(&format!("  {from} -> {to} 0 "))
                    && r.contains("the far ends of their wires alike in x")),
            "{rows:#?}"
        );
    }
    // A far end along y, which no pair of a and b on x reads, is held only
    // where y is read; with none, nothing past them is held.
    let rows = overhung_images(mirrored(), &[]).expect("held");
    assert!(!rows.iter().any(|r| r.contains("$overhang")), "{rows:#?}");
}

#[test]
fn a_wire_past_its_free_end_meets_its_area_with_the_pads_outside_its_strip() {
    // gf180mcuD's m2: 280 nm wide, 144,400 nm² of area. Its wire alone
    // needs 144,400 / 280 - 280 = 235.7 nm between its ends' points, 240
    // on the grid, the most that it ever stands past its pads at an end.
    let tech = tech("gf180mcuD");
    assert_eq!(most_overhang(&tech, "m2", 280).expect("a length"), 240);
    let run = seg("s", "m2", "a", "b", RIGHT, 0);
    let up = seg("s", "m2", "a", "b", UP, 0);
    let m2 = |r| shape("m2", r, "x");
    let both = (true, true);
    let length = |run: &Segment, before: &[Shape], after: &[Shape], overhung| {
        least_overhung_length(&tech, run, before, after, 280, overhung).expect("a length")
    };
    // No pads: the wire alone, as `least_length` finds it.
    assert_eq!(length(&run, &[], &[], both), 236);
    assert_eq!(
        length(&run, &[], &[], both),
        least_length(&tech, &run, &[], &[], 280).expect("a length")
    );
    // A 300 nm square pad stands 10 nm past the wire's strip each side, 300
    // nm along it: 6,000 nm² that no place along the wire overlaps, so
    // (L + 280) × 280 ≥ 138,400 at L = 215 nm on the grid, either way round.
    let square = [m2((-150, -150, 150, 150))];
    assert_eq!(length(&run, &square, &[], both), 215);
    assert_eq!(length(&run, &[], &square, both), 215);
    assert_eq!(length(&up, &square, &square, both), 215);
    // The end that holds more outside the strip alone counts, as the two
    // may overlap: a 200 by 800 pad's 104,000 nm² outside the strip and
    // the wire meet the area a grid step long.
    let tall = [m2((-100, -400, 100, 400))];
    assert_eq!(length(&run, &square, &tall, both), 5);
    // Within the strip, past the wire's end along it, a pad counts at an
    // end that the wire doesn't stand past, where the wire ends at the
    // point: via1's 280 by 380 nm m2 pad there, 50 nm past it, 14,000 nm².
    // Where it does, the far end reaches past the pad, which then adds
    // nothing along it.
    let pad = [m2((-190, -140, 190, 140))];
    assert_eq!(length(&run, &pad, &pad, both), 236);
    assert_eq!(length(&run, &pad, &pad, (true, false)), 190);
    assert_eq!(length(&run, &pad, &pad, (false, true)), 190);
    assert_eq!(length(&run, &pad, &pad, (false, false)), 140);
    assert_eq!(
        length(&run, &pad, &pad, (false, false)),
        least_length(&tech, &run, &pad, &pad, 280).expect("a length")
    );
    // A pad of another layer counts nowhere.
    let other = [shape("m3", (-2000, -2000, 2000, 2000), "x")];
    assert_eq!(length(&run, &other, &other, (false, false)), 236);
    // How far each end's pads reach past the wire's half width along it.
    assert_eq!(pad_reach(&pad, "m2", true, true, 280), 50);
    assert_eq!(pad_reach(&pad, "m2", true, false, 280), 50);
    assert_eq!(pad_reach(&pad, "m2", false, true, 280), 0);
    assert_eq!(pad_reach(&tall, "m2", false, false, 280), 260);
    assert_eq!(pad_reach(&other, "m2", true, true, 280), 0);
    assert_eq!(pad_reach(&[], "m2", true, true, 280), 0);
}

#[test]
fn a_landing_on_its_via_s_top_stands_on_a_track_of_that_layer() {
    // m2's run, w1 then w2, from the junction j to the boundary e, past va;
    // L, from m1 to m2, lands on it between j and e, which are no vias.
    let segments = [
        seg("w1", "m2", "j", "va", RIGHT, 0),
        seg("w2", "m2", "va", "e", RIGHT, 0),
    ];
    let mut alias = Ordered::new();
    for n in ["j", "va", "e", "L", "M"] {
        alias.insert(n.to_string(), n.to_string());
    }
    let runs = straight_runs(&segments, &alias).expect("runs");
    let landing = |name: &str, layer: &str, (first, second): (&str, &str)| Via {
        name: name.into(),
        bottom: "m1".into(),
        top: "m2".into(),
        on: buffa::MessageField::some(graph::Landing {
            first: first.into(),
            second: second.into(),
            layer: layer.into(),
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut landings = Ordered::new();
    landings.insert("L".to_string(), landing("L", "m2", ("e", "j")));
    let found = tracks(&landings, &runs, &alias).expect("tracks");
    let track = found.get("L").expect("L's track");
    let run: Vec<&str> = track
        .run
        .as_ref()
        .expect("a run")
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(run, ["w1", "w2"]);
    assert_eq!(track.ends, ("j".to_string(), "e".to_string()));
    // Its pad on m2 is the track's metal: one conductor with va's, on m2,
    // and with M's, another landing on the track.
    let mut nodes: Ordered<String, Node> = Ordered::new();
    for (name, node) in [
        ("j", junction("j", "m2", false)),
        ("va", via_node("va", "m1", "m2")),
        ("e", boundary("e", "m2", BoundarySide::RIGHT)),
    ] {
        nodes.insert(name.to_string(), node);
    }
    // M names no layer: its bottom's, m1, which no run of joins j and e.
    landings.insert("M".to_string(), landing("M", "", ("j", "e")));
    assert_eq!(
        tracks(&landings, &runs, &alias).map(|_| ()),
        Err("M: lands on a track of m1 from j to e, but no straight run of m1 joins them".into())
    );
    landings.insert("M".to_string(), landing("M", "m2", ("j", "e")));
    for (name, v) in landings.iter() {
        nodes.insert(
            name.clone(),
            Node {
                kind: Some(Kind::Via(Box::new(v.clone()))),
                ..Default::default()
            },
        );
    }
    let found = tracks(&landings, &runs, &alias).expect("tracks");
    let joined: Vec<(Pair_, Vec<String>)> = joined(&nodes, &segments, &found)
        .iter()
        .map(|(p, layers)| (p.clone(), layers.iter().cloned().collect()))
        .collect();
    let of = |a: &str, b: &str| ((a.to_string(), b.to_string()), vec!["m2".to_string()]);
    assert_eq!(joined, [of("L", "va"), of("M", "va"), of("L", "M")]);
}

#[test]
fn correspondences_compare_exact_nonrectangular_site_regions() {
    use graph::correspondence::Transform;

    let mut m = first("gf180mcuD");
    let g = graph_of(&mut m);
    g.nodes.clear();
    g.segments.clear();
    g.correspondences.clear();
    let pin_node = |name: &str, source: &str| Node {
        kind: Some(Kind::Pin(Box::new(graph::Pin {
            name: name.into(),
            source: source.into(),
            native_area: buffa::EnumValue::from(graph::pin::NativeArea::OFF),
            ..Default::default()
        }))),
        ..Default::default()
    };
    g.nodes.push(pin_node("pl", "pl"));
    g.nodes.push(pin_node("pr", "pr"));
    g.nodes.push(Node {
        kind: Some(Kind::Via(Box::new(graph::Via {
            name: "vl".into(),
            bottom: "m3".into(),
            top: "m4".into(),
            at: Some("pl".into()),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(Node {
        kind: Some(Kind::Via(Box::new(graph::Via {
            name: "vr".into(),
            bottom: "m3".into(),
            top: "m4".into(),
            at: Some("pr".into()),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.correspondences.push(graph::Correspondence {
        name: "u_mirror".into(),
        transform: buffa::EnumValue::from(Transform::MIRROR_X),
        about: buffa::MessageField::some(graph::Pair {
            first: "pl".into(),
            second: "pr".into(),
            ..Default::default()
        }),
        pairs: vec![graph::Pair {
            first: "vl".into(),
            second: "vr".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    let r = request(&m);
    let nodes = nodes_of(&r);
    let mut terminals = Ordered::new();
    terminals.insert(
        "pl".into(),
        shapes::Shape::new("m3", geometry::Rect::new(-1500, 0, -500, 500), "a"),
    );
    terminals.insert(
        "pr".into(),
        shapes::Shape::new("m3", geometry::Rect::new(500, 0, 1500, 500), "b"),
    );

    // Left: inverted U on [-1500, -500] × [0, 500].
    let u_left = physical_interface::Region::from_rects([
        geometry::Rect::new(-1500, 0, -1400, 500),
        geometry::Rect::new(-600, 0, -500, 500),
        geometry::Rect::new(-1500, 400, -500, 500),
    ])
    .expect("u_left");
    // Right equivalent U built with a split crossbar.
    let u_right_split = physical_interface::Region::from_rects([
        geometry::Rect::new(500, 0, 600, 500),
        geometry::Rect::new(1400, 0, 1500, 500),
        geometry::Rect::new(500, 400, 950, 500),
        geometry::Rect::new(950, 400, 1500, 500),
    ])
    .expect("u_right_split");
    // Right missing-leg L-shape with the exact same bounding box [500, 1500] × [0, 500].
    let l_right_missing = physical_interface::Region::from_rects([
        geometry::Rect::new(500, 0, 600, 500),
        geometry::Rect::new(500, 400, 1500, 500),
    ])
    .expect("l_right_missing");

    let make_sites = |right: physical_interface::Region| {
        let mut sites = Ordered::new();
        sites.insert(
            "pl".into(),
            lowered_rows::SiteInfo {
                instance: "XL".into(),
                port: "a".into(),
                site_key: "u".into(),
                region: u_left.clone(),
            },
        );
        sites.insert(
            "pr".into(),
            lowered_rows::SiteInfo {
                instance: "XR".into(),
                port: "b".into(),
                site_key: "u".into(),
                region: right,
            },
        );
        sites
    };

    let mut cs_ok = constraints(&[]);
    correspondences(
        &mut cs_ok,
        &r.graph,
        &nodes,
        &terminals,
        &make_sites(u_right_split),
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        &[],
    )
    .expect("split-crossbar U mirror must pass");

    let mut cs_bad = constraints(&[]);
    let err = correspondences(
        &mut cs_bad,
        &r.graph,
        &nodes,
        &terminals,
        &make_sites(l_right_missing),
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        &[],
    )
    .expect_err("missing-leg L with identical bbox must be refused");
    assert!(
        matches!(err, Error::Layout(ref msg) if msg.contains("exact site regions")),
        "unexpected error: {err:?}"
    );
}

#[test]
fn nonrectangular_access_lanes_preserve_unobstructed_arms_around_cavity_obstacle() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        // Inverted-U m3 site: left leg [0, 440], right leg [1760, 2200],
        // top crossbar [0, 2200] × [1160, 1600].
        let u_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, 440, 1600),
            Rect::new(1760, 0, 2200, 1600),
            Rect::new(0, 1160, 2200, 1600),
        ])
        .expect("inverted U");
        let u_bounds = u_region.bounds().expect("u bounds");
        let terminal = shape(
            "m3",
            (u_bounds.x0, u_bounds.y0, u_bounds.x1, u_bounds.y1),
            "sig",
        );
        let placed: Vec<Shape> = u_region
            .rects()
            .into_iter()
            .map(|r| Shape::new("m3", r, "sig"))
            .collect();
        let cavity_obstacle = shape("m3", (800, -400, 1400, 900), "other");
        let graph = Graph {
            nodes: vec![pin("pa", "pa"), via_node("L", "m3", "m4")],
            segments: vec![seg("e", "m3", "pa", "L", DOWN, 0)],
            accesses: vec![NativeAccess {
                name: "acc".into(),
                pin: "pa".into(),
                landing: "L".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            }],
            ..Default::default()
        };
        let nodes = nodes_of_graph(&graph);
        let spaced = Asked::default();
        let none = Ordered::new();
        let mut pin_sites = Ordered::new();
        pin_sites.insert(
            "pa".to_string(),
            lowered_rows::SiteInfo {
                instance: "XU".into(),
                port: "a".into(),
                site_key: "u".into(),
                region: u_region.clone(),
            },
        );
        let base_caps = ordered(vec![
            (
                "pa".to_string(),
                vec![shape("m3", (-140, -140, 140, 140), "sig")],
            ),
            (
                "L".to_string(),
                vec![shape("m3", (-160, -160, 160, 160), "sig")],
            ),
        ]);

        // Foreign obstacle in the cavity must NOT split/reject the inverted-U:
        // each arm produces its own lane option in `AccessLanes::choices`.
        let mut drawn_ok = placed.clone();
        drawn_ok.push(cavity_obstacle.clone());
        let lanes_ok = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: base_caps.clone(),
            access_choice: Ordered::new(),
            placed_shapes: &placed,
            placed_terminals: ordered(vec![("pa".to_string(), terminal.clone())]),
            pin_sites: pin_sites.clone(),
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m3".to_string(), drawn_ok)]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        let found = access_lanes(&lanes_ok, &mut constraints(&[]), None, None)
            .unwrap_or_else(|e| panic!("{pdk}: cavity obstacle must not reject inverted-U: {e:?}"));
        assert_eq!(
            found.choices.len(),
            1,
            "{pdk}: expected disjunctive lane choice across inverted-U arms"
        );
        let choice = &found.choices[0];
        assert_eq!(
            choice.options.len(),
            3,
            "{pdk}: left leg, right leg, and top crossbar must all produce lane options"
        );
        // At least two leg options must have no vertical `Above` bound from the
        // cavity obstacle, while the crossbar option bounds landing above it.
        let free_vertical = choice
            .options
            .iter()
            .filter(|opt| !opt.bounds.iter().any(|b| b.side == BoundSide::Above))
            .count();
        assert_eq!(
            free_vertical, 2,
            "{pdk}: both unobstructed legs must escape downward without vertical cavity bound"
        );

        // Obstructing all three maximal rectangles alongside their windows must
        // fail cleanly with `Error::Geometry`.
        let mut drawn_blocked = placed.clone();
        drawn_blocked.push(cavity_obstacle);
        drawn_blocked.push(shape("m3", (-200, 0, 640, 1600), "block_l"));
        drawn_blocked.push(shape("m3", (1560, 0, 2400, 1600), "block_r"));
        drawn_blocked.push(shape("m3", (0, 1160, 2200, 1600), "block_t"));
        let lanes_blocked = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: base_caps,
            access_choice: Ordered::new(),
            placed_shapes: &placed,
            placed_terminals: ordered(vec![("pa".to_string(), terminal)]),
            pin_sites,
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m3".to_string(), drawn_blocked)]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        let err = access_lanes(&lanes_blocked, &mut constraints(&[]), None, None)
            .expect_err("all obstructed arms must fail");
        assert!(
            matches!(err, Error::Geometry(_)),
            "{pdk}: expected Error::Geometry when all arms are blocked, got {err:?}"
        );
    }
}

#[test]
fn nonrectangular_access_lanes_check_shared_terminal_pads_independently() {
    for pdk in ["gf180mcuD", "sky130A"] {
        let tech = tech(pdk);
        // L-shaped m3 site with 700 nm arms:
        // vertical arm [0, 700] × [0, 2000], horizontal arm [0, 2000] × [0, 700].
        // Orthogonal horizontal pad (920 × 300) fits only the horizontal arm,
        // vertical pad (300 × 920) fits only the vertical arm, and their
        // bounding box (920 × 920) fits neither arm.
        let l_region = physical_interface::Region::from_rects([
            Rect::new(0, 0, 700, 2000),
            Rect::new(0, 0, 2000, 700),
        ])
        .expect("L-shape");
        let l_bounds = l_region.bounds().expect("l bounds");
        let terminal = shape(
            "m3",
            (l_bounds.x0, l_bounds.y0, l_bounds.x1, l_bounds.y1),
            "sig",
        );
        let placed: Vec<Shape> = l_region
            .rects()
            .into_iter()
            .map(|r| Shape::new("m3", r, "sig"))
            .collect();
        let graph = Graph {
            nodes: vec![pin("pa", "pa"), via_node("L", "m3", "m4")],
            segments: vec![seg("e", "m3", "pa", "L", DOWN, 0)],
            accesses: vec![NativeAccess {
                name: "acc".into(),
                pin: "pa".into(),
                landing: "L".into(),
                side: EnumValue::from(AccessSide::DOWN),
                ..Default::default()
            }],
            ..Default::default()
        };
        let nodes = nodes_of_graph(&graph);
        let spaced = Asked::default();
        let none = Ordered::new();
        let mut pin_sites = Ordered::new();
        pin_sites.insert(
            "pa".to_string(),
            lowered_rows::SiteInfo {
                instance: "XL".into(),
                port: "y".into(),
                site_key: "l".into(),
                region: l_region.clone(),
            },
        );
        let caps = ordered(vec![
            (
                "pa".to_string(),
                vec![
                    shape("m3", (-460, -150, 460, 150), "sig"),
                    shape("m3", (-150, -460, 150, 460), "sig"),
                    shape("m3", (-140, -140, 140, 140), "sig"),
                ],
            ),
            (
                "L".to_string(),
                vec![
                    shape("m3", (-140, -140, 140, 140), "sig"),
                    shape("m3", (-160, -160, 160, 160), "sig"),
                ],
            ),
        ]);
        let lanes = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps: caps.clone(),
            access_choice: Ordered::new(),
            placed_shapes: &placed,
            placed_terminals: ordered(vec![("pa".to_string(), terminal)]),
            pin_sites,
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m3".to_string(), placed.clone())]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        let found = access_lanes(&lanes, &mut constraints(&[]), None, None).unwrap_or_else(|e| {
            panic!("{pdk}: shared-terminal orthogonal pads on L-shape must succeed: {e:?}")
        });
        // Single intersection box [460, 550] × [460, 550] emits 4 plain pin bounds.
        assert!(
            found.choices.is_empty(),
            "{pdk}: unique corner intersection needs no disjunctive lane choice"
        );
        assert!(
            found
                .edges
                .iter()
                .any(|e| e.after == "pa.x" && e.distance == 460)
                && found
                    .edges
                    .iter()
                    .any(|e| e.before == "pa.x" && e.distance == -550)
                && found
                    .edges
                    .iter()
                    .any(|e| e.after == "pa.y" && e.distance == 460)
                && found
                    .edges
                    .iter()
                    .any(|e| e.before == "pa.y" && e.distance == -550),
            "{pdk}: expected corner intersection bounds [460, 550]^2, got {:?}",
            found.edges
        );

        // Narrowing both arms to 500 nm makes the orthogonal pads unable to share
        // any contact point (460 > 500 - 150 = 350), which must be refused.
        let narrow_l = physical_interface::Region::from_rects([
            Rect::new(0, 0, 500, 2000),
            Rect::new(0, 0, 2000, 500),
        ])
        .expect("narrow L");
        let nb = narrow_l.bounds().expect("narrow bounds");
        let narrow_placed: Vec<Shape> = narrow_l
            .rects()
            .into_iter()
            .map(|r| Shape::new("m3", r, "sig"))
            .collect();
        let mut narrow_sites = Ordered::new();
        narrow_sites.insert(
            "pa".to_string(),
            lowered_rows::SiteInfo {
                instance: "XL".into(),
                port: "y".into(),
                site_key: "l".into(),
                region: narrow_l,
            },
        );
        let narrow_lanes = Lanes {
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            caps,
            access_choice: Ordered::new(),
            placed_shapes: &narrow_placed,
            placed_terminals: ordered(vec![(
                "pa".to_string(),
                shape("m3", (nb.x0, nb.y0, nb.x1, nb.y1), "sig"),
            )]),
            pin_sites: narrow_sites,
            pin_orient_alts: Ordered::new(),
            drawn_by_layer: ordered(vec![("m3".to_string(), narrow_placed.clone())]),
            spaced: &spaced,
            shape_rows: &none,
            shape_tops: &none,
            shape_frames: &none,
            pin_frames: Box::leak(Box::new(Ordered::new())),
            pin_rows: Box::leak(Box::new(Ordered::new())),
            rows_at: &Ordered::new(),
        };
        let err = access_lanes(&narrow_lanes, &mut constraints(&[]), None, None)
            .expect_err("disjoint orthogonal arm intersections must fail");
        assert!(
            matches!(err, Error::Layout(ref msg) if msg.contains("narrower than its escape pad")),
            "{pdk}: expected narrower refusal on narrow L-shape, got {err:?}"
        );
    }
}

type Pair_ = (String, String);
