// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Access joins, native ends and joined-gap realization. Physical strip
//! expectations come from facing edges and minimum transverse widths.

use std::collections::BTreeSet;

#[path = "../testing/request_testing.rs"]
mod request_testing;

use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind;
use graph_rust_proto::ledare::routing::native_access::Side as AccessSide;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::{Graph, NativeAccess, Node, Pin, Segment, Via};

use super::*;

const NET: &str = "n";

fn tech() -> Tech {
    Tech::new(request_testing::descriptor("gf180mcuD")).expect("the rules")
}

fn ordered<K: Clone + Eq + std::hash::Hash, V>(entries: Vec<(K, V)>) -> Ordered<K, V> {
    let mut found = Ordered::new();
    for (k, v) in entries {
        found.insert(k, v);
    }
    found
}

fn coordinates(values: &[(&str, i64)]) -> Coordinates {
    values
        .iter()
        .map(|&(n, v)| (n.to_string(), i128::from(v)))
        .collect()
}

fn pin_node(name: &str) -> Node {
    Node {
        kind: Some(Kind::Pin(Box::new(Pin {
            name: name.into(),
            source: name.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via_node(name: &str, bottom: &str, top: &str) -> Node {
    Node {
        kind: Some(Kind::Via(Box::new(Via {
            name: name.into(),
            bottom: bottom.into(),
            top: top.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn segment(name: &str, layer: &str, start: &str, end: &str, direction: Direction) -> Segment {
    Segment {
        name: name.into(),
        layer: layer.into(),
        start: start.into(),
        end: end.into(),
        direction: buffa::EnumValue::from(direction),
        ..Default::default()
    }
}

/// `rect` on `layer` about its owner's point.
fn pad(owner: &str, layer: &str, rect: Rect) -> Footprint {
    let (x, y) = (format!("{owner}.x"), format!("{owner}.y"));
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: NET.into(),
        x0: Expr::new(&x, rect.x0.into()),
        y0: Expr::new(&y, rect.y0.into()),
        x1: Expr::new(&x, rect.x1.into()),
        y1: Expr::new(&y, rect.y1.into()),
        joins: BTreeSet::from([owner.to_string()]),
        of: Vec::new(),
    }
}

/// What the fills read, of `graph`, `nodes`, `terminals`, `caps`, `runs`,
/// `base_shapes` and `coordinates`, each node its own alias.
struct Case {
    request: request::Request,
    tech: Tech,
    graph: Graph,
    nodes: Ordered<String, Node>,
    alias: Ordered<String, String>,
    terminals: Ordered<String, Shape>,
    checked_pins: Ordered<String, lowered_rows::CheckedPin>,
    caps: Ordered<String, Vec<Shape>>,
    runs: Vec<Vec<Segment>>,
    continued: proofs::Continued,
    base_shapes: Vec<Shape>,
    joints: Vec<BTreeSet<String>>,
    coordinates: Coordinates,
}

impl Case {
    fn new(graph: Graph, coordinates: Coordinates) -> Case {
        let nodes = ordered(
            graph
                .nodes
                .iter()
                .map(|n| (proofs::name(n).to_string(), n.clone()))
                .collect(),
        );
        let alias = ordered(
            graph
                .nodes
                .iter()
                .map(|n| (proofs::name(n).to_string(), proofs::name(n).to_string()))
                .collect(),
        );
        Case {
            request: request_testing::request(&request_testing::first("gf180mcuD")),
            tech: tech(),
            graph,
            nodes,
            alias,
            terminals: Ordered::new(),
            checked_pins: Ordered::new(),
            caps: Ordered::new(),
            runs: Vec::new(),
            continued: Ordered::new(),
            base_shapes: Vec::new(),
            joints: Vec::new(),
            coordinates,
        }
    }

    /// Its shapes' joints as the proof reads them (`proofs::native_joints`),
    /// of `footprints`, the routing's own.
    fn joined(&mut self, footprints: &[Footprint]) {
        self.joints = proofs::native_joints(
            &self.tech,
            &self.graph,
            &self.terminals,
            footprints,
            &self.base_shapes,
            &BTreeSet::new(),
        )
        .expect("the joints");
    }

    fn given(&self) -> Given<'_> {
        Given {
            request: &self.request,
            tech: &self.tech,
            graph: &self.graph,
            nodes: &self.nodes,
            alias: &self.alias,
            terminals: &self.terminals,
            checked_pins: &self.checked_pins,
            caps: &self.caps,
            runs: &self.runs,
            continued: &self.continued,
            base_shapes: &self.base_shapes,
            joints: &self.joints,
            coordinates: &self.coordinates,
        }
    }
}

// A bar of n's m1, the pin p on it, an access from p up to its landing,
// whose m1 pad stands about its point.
const BAR: Rect = Rect {
    x0: -1000,
    y0: 0,
    x1: 1000,
    y1: 400,
};
const PAD: Rect = Rect {
    x0: -130,
    y0: -130,
    x1: 130,
    y1: 130,
};

fn pin_shape(width: i64) -> Shape {
    Shape::new("m1", Rect::new(-width / 2, 0, width / 2, 400), NET)
}

fn access() -> NativeAccess {
    NativeAccess {
        name: "acc".into(),
        pin: "p".into(),
        landing: "land".into(),
        side: buffa::EnumValue::from(AccessSide::UP),
        ..Default::default()
    }
}

/// The landing's point, its pad's right edge at `right` and its bottom
/// `gap` above the bar.
fn landing(right: i64, gap: i64) -> Coordinates {
    coordinates(&[
        ("$zero", 0),
        ("land.x", right - PAD.x1),
        ("land.y", BAR.y1 + gap - PAD.y0),
    ])
}

#[test]
fn an_accesss_join_to_its_bar_is_no_narrower_than_m1() {
    // The landing's pad a grid step under m1's space above the bar, its
    // right part over the bar's left end by m1's width, or a grid step
    // less: the first is filled across that overlap, the second left.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    for across in [width, width - grid] {
        let graph = Graph {
            nodes: vec![pin_node("p"), via_node("land", "m1", "m2")],
            accesses: vec![access()],
            ..Default::default()
        };
        let points = landing(BAR.x0 + across, space - grid);
        let mut case = Case::new(graph, points.clone());
        case.terminals.insert("p".into(), pin_shape(width));
        case.caps
            .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
        case.base_shapes = vec![Shape::new("m1", BAR, NET)];
        case.joined(&[]);
        let mut footprints = Vec::new();
        native_joins(&case.given(), &mut footprints).expect("the joins");
        if across < width {
            assert!(footprints.is_empty(), "{across}");
            continue;
        }
        let [fill] = &footprints[..] else {
            panic!("one fill: {footprints:?}");
        };
        assert_eq!(
            fill.shape(&points).expect("a shape").rect,
            Rect::new(BAR.x0, BAR.y1, BAR.x0 + across, BAR.y1 + space - grid)
        );
    }
}

#[test]
fn an_accesss_notch_to_its_nets_metal_is_no_narrower() {
    // The landing's pad over the bar, other metal of n above it a grid step
    // under m1's space, overlapping it across the lane by m1's width, or a
    // grid step less: the first is filled, the second left.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    let points = landing(PAD.x1, -100);
    let placed = PAD.moved(
        i64::try_from(points["land.x"]).unwrap(),
        i64::try_from(points["land.y"]).unwrap(),
    );
    for across in [width, width - grid] {
        let strap = Rect::new(
            placed.x1 - across,
            placed.y1 + space - grid,
            placed.x1 + 1000,
            placed.y1 + space - grid + 400,
        );
        let mut case = Case::new(
            Graph {
                nodes: vec![pin_node("p"), via_node("land", "m1", "m2")],
                ..Default::default()
            },
            points.clone(),
        );
        case.terminals.insert("p".into(), pin_shape(width));
        case.caps
            .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
        case.base_shapes = vec![Shape::new("m1", BAR, NET), Shape::new("m1", strap, NET)];
        let fills = native_notches(&case.given(), &access(), &[]).expect("the notches");
        if across < width {
            assert!(fills.is_empty(), "{across}");
            continue;
        }
        let [fill] = &fills[..] else {
            panic!("one fill: {fills:?}");
        };
        assert_eq!(
            fill.shape(&points).expect("a shape").rect,
            Rect::new(strap.x0, placed.y1, placed.x1, strap.y0)
        );
    }
}

#[test]
fn two_pads_on_a_run_are_filled_where_its_wire_leaves_their_gap_open() {
    // Two vias' m2 pads twice m2's width across a run, a grid step under
    // m2's space apart along it, the second a grid step aside across it
    // either way, along x and along y, each joined to the run, as the
    // lowering joins the pads at a run's points (graph_footprints/wires.rs's
    // `joins`), and the run's wire from one's centre to the other's: as
    // tall as the pads, it covers their gap, which takes no fill; m2's
    // width, it leaves the gap open either side of it, which one fill
    // closes within the pads' common extent across the run, whatever way
    // their centres order across it. Each fill a recorded value.
    let t = tech();
    let (width, space, grid) = (
        t.width("m2").unwrap(),
        t.space("m2", None).unwrap(),
        t.grid(),
    );
    let half = width / 2;
    let step = width + space - grid;
    let joined = |f: Footprint| Footprint {
        joins: BTreeSet::from([f.owner.clone(), "$run:run".to_string()]),
        ..f
    };
    let mut found = Vec::new();
    for (direction, along_x) in [(Direction::RIGHT, true), (Direction::UP, false)] {
        for by in [grid, -grid] {
            for tall_wire in [true, false] {
                let (tall, aside) = if along_x {
                    (Rect::new(-half, -width, half, width), (0, by))
                } else {
                    (Rect::new(-width, -half, width, half), (by, 0))
                };
                let across = if tall_wire { width } else { half };
                let (x0, y0, x1, y1) = if along_x {
                    (("a.x", 0), ("a.y", -across), ("b.x", 0), ("a.y", across))
                } else {
                    (("a.x", -across), ("a.y", 0), ("a.x", across), ("b.y", 0))
                };
                let edge = |(variable, offset): (&str, i64)| Expr::new(variable, offset.into());
                let wire = Footprint {
                    owner: "run".into(),
                    layer: "m2".into(),
                    net: NET.into(),
                    x0: edge(x0),
                    y0: edge(y0),
                    x1: edge(x1),
                    y1: edge(y1),
                    joins: BTreeSet::from(["a".to_string(), "b".to_string()]),
                    of: Vec::new(),
                };
                let mut footprints = vec![
                    joined(pad("a", "m2", tall)),
                    joined(pad("b", "m2", tall.moved(aside.0, aside.1))),
                    wire,
                ];
                let (bx, by_) = if along_x { (step, 0) } else { (0, step) };
                let points = coordinates(&[
                    ("$zero", 0),
                    ("a.x", 0),
                    ("a.y", 0),
                    ("b.x", bx),
                    ("b.y", by_),
                ]);
                let mut case = Case::new(
                    Graph {
                        nodes: vec![via_node("a", "m1", "m2"), via_node("b", "m1", "m2")],
                        ..Default::default()
                    },
                    points.clone(),
                );
                case.runs = vec![vec![segment("run", "m2", "a", "b", direction)]];
                filled(&case.given(), &mut footprints).expect("the fills");
                let fills: Vec<(String, Rect)> = footprints[3..]
                    .iter()
                    .map(|f| (f.owner.clone(), f.shape(&points).expect("a shape").rect))
                    .collect();
                found.push((along_x, by, tall_wire, fills));
            }
        }
    }
    let fill = |r: (i64, i64, i64, i64)| {
        vec![("$pad_join:a:b:0".to_string(), Rect::new(r.0, r.1, r.2, r.3))]
    };
    assert_eq!(
        found,
        vec![
            (true, 5, true, vec![]),
            (true, 5, false, fill((140, -275, 415, 280))),
            (true, -5, true, vec![]),
            (true, -5, false, fill((140, -280, 415, 275))),
            (false, 5, true, vec![]),
            (false, 5, false, fill((-275, 140, 280, 415))),
            (false, -5, true, vec![]),
            (false, -5, false, fill((-280, 140, 275, 415))),
        ]
    );
}

#[test]
fn a_runs_pad_is_joined_to_its_pins_metal_no_narrower() {
    // A run up from pin p on the bar to via v, whose m1 pad stands a grid
    // step under m1's space above the bar, over its right end by m1's
    // width, or a grid step less: the first is filled, the second left.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    for across in [width, width - grid] {
        let points = coordinates(&[
            ("$zero", 0),
            ("v.x", BAR.x1 - across - PAD.x0),
            ("v.y", BAR.y1 + space - grid - PAD.y0),
        ]);
        let mut case = Case::new(
            Graph {
                nodes: vec![pin_node("p"), via_node("v", "m1", "m2")],
                ..Default::default()
            },
            points.clone(),
        );
        case.runs = vec![vec![segment("run", "m1", "p", "v", Direction::UP)]];
        case.terminals.insert("p".into(), pin_shape(width));
        case.base_shapes = vec![Shape::new("m1", BAR, NET)];
        let fills = native_ends(&case.given(), &[pad("v", "m1", PAD)]).expect("the ends");
        if across < width {
            assert!(fills.is_empty(), "{across}");
            continue;
        }
        let [fill] = &fills[..] else {
            panic!("one fill: {fills:?}");
        };
        assert_eq!(
            fill.shape(&points).expect("a shape").rect,
            Rect::new(BAR.x1 - across, BAR.y1, BAR.x1, BAR.y1 + space - grid)
        );
    }
}

#[test]
fn a_fill_narrower_than_the_layers_width_is_left_open() {
    // Two pads of one conductor facing each other along x under m2's space,
    // overlapping across by the least width, or a grid step less: the first
    // is filled across their overlap, the second left; and alike along y.
    let t = tech();
    let (width, space, grid) = (
        t.width("m2").unwrap(),
        t.space("m2", None).unwrap(),
        t.grid(),
    );
    let gap = space - grid;
    for across in [width, width - grid] {
        for along_x in [true, false] {
            let low = Rect::new(0, 0, 500, 500);
            let (shift, slide) = (500 + gap, 500 - across);
            let high = if along_x {
                Rect::new(shift, slide, shift + 500, slide + 500)
            } else {
                Rect::new(slide, shift, slide + 500, shift + 500)
            };
            let boxed = |owner: &str, r: Rect| Footprint {
                net: "n".into(),
                joins: BTreeSet::new(),
                ..pad(owner, "m2", r)
            };
            let (a, b) = (boxed("a", low), boxed("b", high));
            let points = coordinates(&[("a.x", 0), ("a.y", 0), ("b.x", 0), ("b.y", 0)]);
            let case = Case::new(Graph::default(), points.clone());
            let fills = joined_gaps(&case.given(), &[a, b], &|_, _| true).expect("the fills");
            if across < width {
                assert!(fills.is_empty(), "{across} {along_x}");
                continue;
            }
            let [fill] = &fills[..] else {
                panic!("one fill: {fills:?}");
            };
            let r = fill.shape(&points).expect("a shape").rect;
            assert_eq!(
                (r.width(), r.height()),
                if along_x {
                    (gap, across)
                } else {
                    (across, gap)
                }
            );
            assert_eq!(fill.of, ["a", "b"]);
        }
    }
}

/// A fill as a line of text: its owner, its edges, where `points` put it,
/// what it joins and the objects that it names.
fn fill_text(f: &Footprint, points: &Coordinates) -> String {
    let expr = |e: &Expr| format!("{}{:+}", e.variable, e.offset);
    let r = f.shape(points).expect("a shape").rect;
    format!(
        "{} | {} {} {} {} | {} {} {} {} | joins={} of={}",
        f.owner,
        expr(&f.x0),
        expr(&f.y0),
        expr(&f.x1),
        expr(&f.y1),
        r.x0,
        r.y0,
        r.x1,
        r.y1,
        f.joins.iter().cloned().collect::<Vec<_>>().join(","),
        f.of.join(","),
    )
}

fn fills_text(fills: &[Footprint], points: &Coordinates) -> Vec<String> {
    fills.iter().map(|f| fill_text(f, points)).collect()
}

/// `expected`'s answers as `found` holds them.
fn answers<K: Copy>(expected: &[(K, &[&str])]) -> Vec<(K, Vec<String>)> {
    expected
        .iter()
        .map(|(k, fills)| (*k, fills.iter().map(|f| f.to_string()).collect()))
        .collect()
}

#[test]
fn an_accesss_join_down_to_its_bar_needs_a_gap() {
    // An access down from p on the bar to its landing, whose pad's top
    // stands a grid step under m1's space below the bar, abuts it, or
    // stands the space below it, over its left end by m1's width: only the
    // first is filled, its fill a recorded value, joining the bar's joints,
    // its pin p and the landing of the access from it, as it touches the
    // bar.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    let mut found = Vec::new();
    for gap in [space - grid, 0, space] {
        let graph = Graph {
            nodes: vec![pin_node("p"), via_node("land", "m1", "m2")],
            accesses: vec![NativeAccess {
                side: buffa::EnumValue::from(AccessSide::DOWN),
                ..access()
            }],
            ..Default::default()
        };
        let points = coordinates(&[
            ("$zero", 0),
            ("land.x", BAR.x0 + width - PAD.x1),
            ("land.y", BAR.y0 - gap - PAD.y1),
        ]);
        let mut case = Case::new(graph, points.clone());
        case.terminals.insert("p".into(), pin_shape(width));
        case.caps
            .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
        case.base_shapes = vec![Shape::new("m1", BAR, NET)];
        case.joined(&[]);
        let mut footprints = Vec::new();
        native_joins(&case.given(), &mut footprints).expect("the joins");
        found.push((gap, fills_text(&footprints, &points)));
    }
    let expected: &[(i64, &[&str])] = &[
        (
            225,
            &[
                "$native_join:acc | $zero-1000 land.y+130 $zero-770 $zero+0 | -1000 -225 -770 0 | \
               joins=land,p of=land",
            ],
        ),
        (0, &[]),
        (230, &[]),
    ];
    assert_eq!(found, answers(expected));
}

#[test]
fn an_accesss_join_to_its_bar_joins_what_stands_at_the_bars_pins() {
    // A diode's strap of n, its run from the bar's pin p to a joint j and
    // its leg from q, on other metal of n, up to j, the leg's top beside
    // the fill that joins the bar to the pad of an access from p, closer
    // than m1's space: the fill touches the bar, so it joins what the
    // bar's joints do (`proofs::native_joints`), j among them, and the
    // proof takes it and the leg as one conductor, which it joined or
    // kept apart from neither before (the qualification's cramped
    // neighbour, gf180mcuD 1125-1160 nm).
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    let graph = Graph {
        nodes: vec![
            pin_node("p"),
            pin_node("q"),
            request_testing::junction("j", "m1", false),
            via_node("land", "m1", "m2"),
        ],
        accesses: vec![access()],
        ..Default::default()
    };
    // The pad about x = -500, a grid step under m1's space above the bar.
    let right = -500 + PAD.x1;
    let points = landing(right, space - grid);
    let mut case = Case::new(graph, points.clone());
    case.terminals.insert("p".into(), pin_shape(width));
    let sd = Rect::new(right + 100, -1600, right + 100 + width, -700);
    case.terminals.insert("q".into(), Shape::new("m1", sd, NET));
    case.caps
        .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
    case.base_shapes = vec![Shape::new("m1", BAR, NET), Shape::new("m1", sd, NET)];
    let fixed = |owner: &str, r: Rect, joins: &[&str]| Footprint {
        joins: joins.iter().map(|j| j.to_string()).collect(),
        layer: "m1".into(),
        ..fixed_box(owner, NET, (r.x0, r.y0, r.x1, r.y1))
    };
    // The leg, 100 nm right of the pad and the fill, up to the fill's top.
    let leg = fixed(
        "leg",
        Rect::new(
            right + 100,
            sd.y1,
            right + 100 + width,
            BAR.y1 + space - grid,
        ),
        &["q", "j"],
    );
    let run = fixed(
        "run",
        Rect::new(-width / 2, 100, right + 100 + width, 330),
        &["p", "j"],
    );
    let mut footprints = vec![pad("land", "m1", PAD), leg.clone(), run];
    case.joined(&footprints);
    let one = filled(&case.given(), &mut footprints).expect("the fills");
    let fill = footprints
        .iter()
        .find(|f| f.owner == "$native_join:acc")
        .expect("the access's join to its bar");
    assert!(fill.joins.contains("j"), "{:?}", fill.joins);
    assert!(one.is_one(fill, &leg));
}

#[test]
fn an_accesss_join_to_its_bar_inherits_no_disconnected_bars_landing() {
    // Two disconnected same-net bars holding pins `p` and `q`, with accesses
    // landing at `lp` and `lq`. Plain `native_joints` stamps both landing IDs
    // onto both bars by net, so copying `given.joints` verbatim would let
    // `$native_join:ap` inherit `lq` and treat the fill as one conductor with
    // `lq`'s pad across a 170 nm sub-spacing gap (under gf180mcuD's 230 nm
    // m1 space). Copying only physical piece joints keeps `$native_join:ap`
    // separate from `lq`.
    let graph = Graph {
        nodes: vec![
            pin_node("p"),
            pin_node("q"),
            via_node("lp", "m1", "m2"),
            via_node("lq", "m1", "m2"),
        ],
        accesses: vec![
            NativeAccess {
                name: "ap".into(),
                pin: "p".into(),
                landing: "lp".into(),
                side: AccessSide::UP.into(),
                ..Default::default()
            },
            NativeAccess {
                name: "aq".into(),
                pin: "q".into(),
                landing: "lq".into(),
                side: AccessSide::DOWN.into(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    // `bar_p` top at y = 0; `lp` pad spans x = [0, 300], y = [225, 525] so
    // `$native_join:ap` is (0, 0, 300, 225). `lq` pad spans (470, -550, 850, -170),
    // 170 nm away on each axis (under m1's 230 nm space).
    let bar_p = Rect::new(-100, -400, 300, 0);
    let bar_q = Rect::new(470, 500, 900, 900);
    let pad_lp = Rect::new(-150, -150, 150, 150);
    let pad_lq = Rect::new(-190, -190, 190, 190);
    let points = coordinates(&[
        ("$zero", 0),
        ("lp.x", 150),
        ("lp.y", 375),
        ("lq.x", 660),
        ("lq.y", -360),
    ]);
    let mut case = Case::new(graph, points.clone());
    case.terminals.insert(
        "p".into(),
        Shape::new("m1", Rect::new(0, -300, 230, 0), NET),
    );
    case.terminals.insert(
        "q".into(),
        Shape::new("m1", Rect::new(500, 500, 730, 800), NET),
    );
    case.caps
        .insert("lp".into(), vec![Shape::new("m1", pad_lp, NET)]);
    case.caps
        .insert("lq".into(), vec![Shape::new("m1", pad_lq, NET)]);
    case.base_shapes = vec![Shape::new("m1", bar_p, NET), Shape::new("m1", bar_q, NET)];
    let mut footprints = vec![pad("lp", "m1", pad_lp), pad("lq", "m1", pad_lq)];
    case.joined(&footprints);
    // Plain `native_joints` gives `bar_p` both `lp` and `lq` by net alone.
    assert!(case.joints[0].contains("lq"), "{:?}", case.joints[0]);
    let one = filled(&case.given(), &mut footprints).expect("the fills");
    let fill = footprints
        .iter()
        .find(|f| f.owner == "$native_join:ap")
        .expect("the fill between bar_p and lp");
    assert_eq!(fill.shape(&points).unwrap().rect, Rect::new(0, 0, 300, 225));
    assert!(
        fill.joins.contains("lp") && fill.joins.contains("p"),
        "{:?}",
        fill.joins
    );
    assert!(
        !fill.joins.contains("lq"),
        "fill must not inherit disconnected bar_q's landing: {:?}",
        fill.joins
    );
    let lq_pad = footprints
        .iter()
        .find(|f| f.owner == "lq")
        .expect("lq's pad");
    assert!(!one.is_one(fill, lq_pad));
}

#[test]
fn access_notches_join_native_metal_and_keep_net_membership() {
    // The landing's pad a grid step under m1's space above the bar that
    // holds the pin: no notch to the pin's own metal. The landing's pad
    // over the bar, a strap of n above it a grid step under the space: the
    // notch is filled where another net's metal covers it, not where its
    // own net's does, and where the strap holds a pin, the fill joins the
    // pin as well as what joins the landing.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    let above = coordinates(&[
        ("$zero", 0),
        ("land.x", 0),
        ("land.y", BAR.y1 + space - grid - PAD.y0),
    ]);
    let over = coordinates(&[
        ("$zero", 0),
        ("land.x", 0),
        ("land.y", BAR.y1 - 100 - PAD.y0),
    ]);
    let placed = PAD.moved(0, BAR.y1 - 100 - PAD.y0);
    let strap = Rect::new(
        placed.x1 - width,
        placed.y1 + space - grid,
        placed.x1 + 1000,
        placed.y1 + space - grid + 400,
    );
    let cover = Rect::new(-200, 500, 200, 800);
    let q = Shape::new("m1", Rect::new(500, 900, 700, 1100), NET);
    let land_pad = Footprint {
        joins: BTreeSet::from(["land".to_string(), "w".to_string()]),
        ..pad("land", "m1", PAD)
    };
    let bar = Shape::new("m1", BAR, NET);
    let strap = Shape::new("m1", strap, NET);
    type Notches<'a> = (
        &'a str,
        &'a Coordinates,
        Vec<Shape>,
        Option<Shape>,
        Vec<Footprint>,
    );
    let cases: Vec<Notches> = vec![
        (
            "its pin's own metal",
            &above,
            vec![bar.clone()],
            None,
            vec![],
        ),
        (
            "covered by another net",
            &over,
            vec![bar.clone(), strap.clone(), Shape::new("m1", cover, "o")],
            None,
            vec![],
        ),
        (
            "covered by its net",
            &over,
            vec![bar.clone(), strap.clone(), Shape::new("m1", cover, NET)],
            None,
            vec![],
        ),
        (
            "holding a pin",
            &over,
            vec![bar.clone(), strap.clone()],
            Some(q),
            vec![land_pad],
        ),
    ];
    let mut found = Vec::new();
    for (name, points, base, held, footprints) in cases {
        let mut case = Case::new(
            Graph {
                nodes: vec![pin_node("p"), pin_node("q"), via_node("land", "m1", "m2")],
                ..Default::default()
            },
            points.clone(),
        );
        case.terminals.insert("p".into(), pin_shape(width));
        if let Some(q) = held {
            case.terminals.insert("q".into(), q);
        }
        case.caps
            .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
        case.base_shapes = base;
        let fills = native_notches(&case.given(), &access(), &footprints).expect("the notches");
        found.push((name, fills_text(&fills, points)));
    }
    // GF180 m1: width=230 (Metal1 minimum width), space=230 (M1.2a),
    // grid=5. Above the bar the gap=230-5=225, but the bar holding p
    // is already its own conductor: no notch. For over, land.y=430,
    // so PAD=[-130,130] x [300,560]. The strap starts at
    // x=130-230=-100 and y=560+225=785. Its common x extent with
    // PAD is [-100,130], exactly 230 wide; the gap is [560,785].
    // Hence x edges are fixed, y0=land.y+130, y1=$zero+785.
    // Cover [-200,200] x [500,800] contains this strip: it suppresses
    // a fill only on NET. q=[500,700] x [900,1100] lies in the strap,
    // so its joint joins land and w, sorted land,q,w; without held
    // footprints joins is empty. `of=land` records the replaced pad,
    // and acc:0 names the access's first notch. A foreign-net cover must
    // not suppress it; blindly copying the pad's joins would omit q.
    let notch = "$native_notch:acc:0 | $zero-100 land.y+130 $zero+130 $zero+785 | -100 560 130 785";
    let (covered, holding) = (
        format!("{notch} | joins= of=land"),
        format!("{notch} | joins=land,q,w of=land"),
    );
    let expected: &[(&str, &[&str])] = &[
        ("its pin's own metal", &[]),
        ("covered by another net", &[&covered]),
        ("covered by its net", &[]),
        ("holding a pin", &[&holding]),
    ];
    assert_eq!(found, answers(expected));
}

#[test]
fn native_run_ends_fill_subspacing_gaps_in_rectangle_order() {
    // A run up from pin p on the bar to via v, whose m1 pad stands a grid
    // step under m1's space above the bar's right end: no fill where v
    // stands at p itself, by its alias, and one where it doesn't; two runs
    // up, from p on a bar far right to v and from q on the bar to w, each
    // filled, in the order of their fills' rectangles; and v's pad's left
    // edge at the bar's: the fill's left edge is the pad's, which follows
    // v.
    let t = tech();
    let (width, space, grid) = (
        t.width("m1").unwrap(),
        t.space("m1", None).unwrap(),
        t.grid(),
    );
    let far = Rect::new(2000, 0, 4000, 400);
    let above = |bar: Rect, x: i64| [(x - PAD.x0), (bar.y1 + space - grid - PAD.y0)];
    let [vx, vy] = above(BAR, BAR.x1 - width);
    let v_over = coordinates(&[("$zero", 0), ("v.x", vx), ("v.y", vy)]);
    let [fx, fy] = above(far, far.x1 - width);
    let two = coordinates(&[
        ("$zero", 0),
        ("v.x", fx),
        ("v.y", fy),
        ("w.x", vx),
        ("w.y", vy),
    ]);
    let [tx, ty] = above(BAR, BAR.x0);
    let tie = coordinates(&[("$zero", 0), ("v.x", tx), ("v.y", ty)]);
    let run = || vec![segment("run", "m1", "p", "v", Direction::UP)];
    let p_far = Shape::new("m1", Rect::new(2885, 0, 3115, 400), NET);
    let bar = Shape::new("m1", BAR, NET);
    type Ends = (
        &'static str,
        Coordinates,
        Vec<Vec<Segment>>,
        bool,
        Vec<(&'static str, Shape)>,
        Vec<Shape>,
        Vec<Footprint>,
    );
    let cases: Vec<Ends> = vec![
        (
            "at its own pin",
            v_over.clone(),
            vec![run()],
            true,
            vec![("p", pin_shape(width))],
            vec![bar.clone()],
            vec![pad("v", "m1", PAD)],
        ),
        (
            "not at its pin",
            v_over,
            vec![run()],
            false,
            vec![("p", pin_shape(width))],
            vec![bar.clone()],
            vec![pad("v", "m1", PAD)],
        ),
        (
            "two runs",
            two,
            vec![run(), vec![segment("other", "m1", "q", "w", Direction::UP)]],
            false,
            vec![("p", p_far), ("q", pin_shape(width))],
            vec![Shape::new("m1", far, NET), bar.clone()],
            vec![pad("v", "m1", PAD), pad("w", "m1", PAD)],
        ),
        (
            "edges at a tie",
            tie,
            vec![run()],
            false,
            vec![("p", pin_shape(width))],
            vec![bar.clone()],
            vec![pad("v", "m1", PAD)],
        ),
    ];
    let mut found = Vec::new();
    for (name, points, runs, at_pin, terminals, base, footprints) in cases {
        let mut case = Case::new(
            Graph {
                nodes: vec![
                    pin_node("p"),
                    pin_node("q"),
                    via_node("v", "m1", "m2"),
                    via_node("w", "m1", "m2"),
                ],
                ..Default::default()
            },
            points.clone(),
        );
        if at_pin {
            case.alias.insert("v".into(), "p".into());
        }
        for (pin, terminal) in terminals {
            case.terminals.insert(pin.into(), terminal);
        }
        case.runs = runs;
        case.base_shapes = base;
        let fills = native_ends(&case.given(), &footprints).expect("the ends");
        found.push((name, fills_text(&fills, &points)));
    }
    // GF180 m1 width=230, space=230, grid=5: gap=225. PAD's bottom
    // sits at 400+225=625, so via.y=625-(-130)=755. At BAR's right,
    // via.x=1000-230-(-130)=900: the fill's x interval is
    // [max(770,-1000),min(1030,1000)]=[770,1000], y=[400,625].
    // Its low x follows via.x-130, high x is BAR.x1. For far, add 3000
    // to both x edges. For the tied left edges via.x=-870, interval
    // [-1000,-740]; both edges follow the pad (via.x +/-130).
    // Native ends sort by rectangle, so other:w at x=770 precedes run:v
    // at x=3770 despite the reverse run order. Owners name run and pad;
    // joins contain the source pin and end via, of contains the pad only.
    // An alias v=p is already a native attachment: no fill. Sorting by
    // input order, or choosing the fixed edge at an equal low x, differs.
    let expected: &[(&str, &[&str])] = &[
        ("at its own pin", &[]),
        (
            "not at its pin",
            &[
                "$native_end:run:v | v.x-130 $zero+400 $zero+1000 v.y-130 | 770 400 1000 625 | \
               joins=p,v of=v",
            ],
        ),
        (
            "two runs",
            &[
                "$native_end:other:w | w.x-130 $zero+400 $zero+1000 w.y-130 | 770 400 1000 625 | \
                 joins=q,w of=w",
                "$native_end:run:v | v.x-130 $zero+400 $zero+4000 v.y-130 | 3770 400 4000 625 | \
                 joins=p,v of=v",
            ],
        ),
        (
            "edges at a tie",
            &[
                "$native_end:run:v | v.x-130 $zero+400 v.x+130 v.y-130 | -1000 400 -740 625 | \
               joins=p,v of=v",
            ],
        ),
    ];
    assert_eq!(found, answers(expected));
}

const MOST: i64 = i64::MAX;
const LEAST: i64 = i64::MIN;

/// A footprint fixed at `r`, of `net`'s m2, joined at "j".
fn fixed_box(owner: &str, net: &str, r: (i64, i64, i64, i64)) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: "m2".into(),
        net: net.into(),
        x0: Expr::new("$zero", r.0.into()),
        y0: Expr::new("$zero", r.1.into()),
        x1: Expr::new("$zero", r.2.into()),
        y1: Expr::new("$zero", r.3.into()),
        joins: BTreeSet::from(["j".to_string()]),
        of: Vec::new(),
    }
}

/// `found`'s refusal's words, or None.
fn refusal<T>(found: Result<T, Error>) -> Option<String> {
    match found {
        Ok(_) => None,
        Err(Error::Layout(text)) => Some(text),
        Err(error) => panic!("not a refusal: {error:?}"),
    }
}

#[test]
fn the_fills_widths_past_64_bits_are_refused() {
    // A routed shape 2^63 nm high and as wide, or a nm less, beside a small
    // one of its net: past the 64 bits in which the rules take a width,
    // refused before they take it (decisions/routing.md, "The
    // lowering's requests and its results, ...").
    let points = coordinates(&[("$zero", 0)]);
    let case = Case::new(Graph::default(), points.clone());
    for (size, refused) in [(i128::from(MOST), false), (i128::from(MOST) + 1, true)] {
        let edge = |v: i128| i64::try_from(v).expect("an edge");
        let big = fixed_box(
            "big",
            "x",
            (
                LEAST,
                LEAST,
                edge(i128::from(LEAST) + size),
                edge(i128::from(LEAST) + size),
            ),
        );
        let x = edge(i128::from(LEAST) + size + 100);
        let small = fixed_box("small", "x", (x, 0, x + 500, 500));
        let found = joined_gaps(&case.given(), &[big.clone(), small], &|_, _| true);
        let said = refused.then(|| {
            format!(
                "the fills of m2 (x): big's shape {}: {size} nm wide, past the 64 bits in \
                 which the rules take a width",
                big.shape(&points).expect("a shape").rect
            )
        });
        assert_eq!(refusal(found), said, "{size}");
    }
}

#[test]
fn a_native_ends_width_past_64_bits_is_refused() {
    // The native metal that holds a run's pin 2^63 nm high and as wide, or
    // a nm less, its pad's fill a grid step under the space above it.
    let run = segment("run", "m1", "p", "v", Direction::UP);
    for (size, refused) in [(i128::from(MOST), false), (i128::from(MOST) + 1, true)] {
        let edge = |v: i128| i64::try_from(v).expect("an edge");
        let native = Rect::new(
            LEAST,
            LEAST,
            edge(i128::from(LEAST) + size),
            edge(i128::from(LEAST) + size),
        );
        let points = coordinates(&[("v.x", native.x1 - 400), ("v.y", native.y1 + 100 + 130)]);
        let case = Case::new(Graph::default(), points);
        let found = native_end(
            &case.given(),
            &run,
            &native,
            &pad("v", "m1", PAD),
            &BTreeSet::new(),
        );
        let said = refused.then(|| {
            format!(
                "the fill of run's end: native m1 (n) {native}: {size} nm wide, past the 64 \
                 bits in which the rules take a width"
            )
        });
        assert_eq!(refusal(found), said, "{size}");
    }
}

#[test]
fn an_accesss_window_that_its_bar_no_longer_covers_is_refused() {
    // The bar that held the access's window, where the single-cut pass
    // moved the rows, no longer under it.
    let graph = Graph {
        nodes: vec![pin_node("p"), via_node("land", "m1", "m2")],
        accesses: vec![access()],
        ..Default::default()
    };
    for (bar, said) in [
        (Rect::new(-1000, 0, 1000, 400), None),
        (
            Rect::new(-1000, 500, 1000, 900),
            Some(
                "acc: native access window is not covered by existing same-net metal where \
                 the single-cut pass moves the rows"
                    .to_string(),
            ),
        ),
    ] {
        let mut case = Case::new(
            graph.clone(),
            coordinates(&[("land.x", 0), ("land.y", 1000)]),
        );
        case.terminals.insert(
            "p".into(),
            Shape::new("m1", Rect::new(-100, 0, 100, 400), NET),
        );
        case.caps
            .insert("land".into(), vec![Shape::new("m1", PAD, NET)]);
        case.base_shapes = vec![Shape::new("m1", bar, NET)];
        case.joined(&[]);
        let mut footprints = Vec::new();
        assert_eq!(
            refusal(native_joins(&case.given(), &mut footprints)),
            said,
            "{bar:?}"
        );
    }
}

#[test]
fn realization_covers_the_facing_strip_even_where_the_run_covers_only_its_middle() {
    for along_x in [true, false] {
        let transpose = |r: (i64, i64, i64, i64)| if along_x { r } else { (r.1, r.0, r.3, r.2) };
        let case = Case::new(Graph::default(), coordinates(&[("$zero", 0)]));
        let mut footprints = vec![
            fixed_box("left", NET, transpose((0, 0, 500, 500))),
            fixed_box("right", NET, transpose((600, 0, 1100, 500))),
            fixed_box("run", NET, transpose((400, 110, 700, 390))),
        ];
        let strip = transpose((500, 0, 600, 500));
        let strip = Rect::new(strip.0, strip.1, strip.2, strip.3);
        // Facing edges are 600-500=100 nm apart and share [0,500]
        // across them. The 280 nm run leaves two uncovered 110 nm bands;
        // drawing the full strip closes both without extending its ends.
        filled(&case.given(), &mut footprints).unwrap();
        let fills: Vec<_> = footprints[3..]
            .iter()
            .map(|f| f.shape(&case.coordinates).unwrap().rect)
            .collect();
        assert_eq!(fills, vec![strip]);
        assert!(
            geometry::covered(
                &strip,
                footprints
                    .iter()
                    .map(|f| f.shape(&case.coordinates).map(|s| s.rect))
            )
            .unwrap()
        );
        assert!(500 >= case.tech.width("m2").unwrap()); // Transverse extent of the strip.
    }
}

#[test]
fn realization_fills_both_facing_gaps_of_one_layer_and_net() {
    let case = Case::new(Graph::default(), coordinates(&[("$zero", 0)]));
    let mut footprints = vec![
        fixed_box("a", NET, (0, 0, 500, 500)),
        fixed_box("b", NET, (600, 0, 1100, 500)),
        fixed_box("c", NET, (0, 700, 500, 1200)),
    ];
    // a-b needs [500,600] x [0,500] (100 nm); a-c needs
    // [0,500] x [500,700] (200 nm). Both gaps are under m2 space,
    // and both common extents of 500 nm exceed m2's least width.
    assert!(200 < case.tech.space("m2", None).unwrap());
    assert!(500 >= case.tech.width("m2").unwrap());
    filled(&case.given(), &mut footprints).unwrap();
    assert_eq!(
        footprints[3..]
            .iter()
            .map(|f| f.shape(&case.coordinates).unwrap())
            .collect::<Vec<_>>(),
        vec![
            Shape::new("m2", Rect::new(500, 0, 600, 500), NET),
            Shape::new("m2", Rect::new(0, 500, 500, 700), NET),
        ]
    );
}

#[test]
fn realization_leaves_a_subspacing_gap_between_two_native_shapes_alone() {
    let mut case = Case::new(Graph::default(), coordinates(&[("$zero", 0)]));
    let gap = case.tech.space("m2", None).unwrap() - case.tech.grid();
    case.base_shapes = vec![
        Shape::new("m2", Rect::new(0, 0, 500, 500), NET),
        Shape::new("m2", Rect::new(500 + gap, 0, 1000 + gap, 500), NET),
    ];
    case.joints = vec![BTreeSet::from(["j".into()]); 2];
    let mut footprints = vec![fixed_box("far", NET, (-5000, 0, -4500, 500))];
    // These native pieces face across a positive subspacing gap wide
    // enough to fill. They are not the routing's to repair: the sole
    // routed shape is more than m2 space away from either of them.
    filled(&case.given(), &mut footprints).unwrap();
    assert_eq!(footprints.len(), 1);
}

#[test]
fn a_join_between_two_fills_of_one_landing_reports_the_landing_once() {
    let case = Case::new(Graph::default(), coordinates(&[("$zero", 0)]));
    let gap = case.tech.space("m2", None).unwrap() - case.tech.grid();
    let mut footprints = vec![
        fixed_box("fill.left", NET, (0, 0, 500, 500)),
        fixed_box("fill.right", NET, (500 + gap, 0, 1000 + gap, 500)),
    ];
    for f in &mut footprints {
        f.of = vec!["land".into()];
    }
    filled(&case.given(), &mut footprints).unwrap();
    // Both original fills belong to land. The new join covers exactly
    // their facing strip and, when obstructed, reports that owner once.
    assert_eq!(footprints.len(), 3);
    let fill = &footprints[2];
    assert_eq!(
        fill.shape(&case.coordinates).unwrap(),
        Shape::new("m2", Rect::new(500, 0, 500 + gap, 500), NET)
    );
    assert_fill_reports_one_owner(&case.tech, fill, &case.coordinates, "land");
}

fn assert_fill_reports_one_owner(tech: &Tech, fill: &Footprint, points: &Coordinates, owner: &str) {
    let rect = fill.shape(points).unwrap().rect;
    let obstacle = placing::fixed("obstacle", &Shape::new(&fill.layer, rect, "other"));
    let mut cs = constraints::Constraints::new(tech.grid(), &[], metric::Native);
    let found = proofs::check_separation(
        tech,
        &mut cs,
        fill,
        &obstacle,
        &|f| f.shape(points),
        &proofs::Separation::default(),
    )
    .unwrap();
    assert_eq!(found.len(), 1);
    let lack = &found[0].0;
    assert_eq!(
        (
            lack.first.as_str(),
            lack.first_layer.as_str(),
            lack.second.as_str(),
            lack.second_layer.as_str(),
            lack.first_fill.as_str(),
            lack.second_fill.as_str()
        ),
        (
            owner,
            fill.layer.as_str(),
            "obstacle",
            fill.layer.as_str(),
            fill.owner.as_str(),
            ""
        )
    );
}

#[test]
fn only_the_native_piece_joined_to_the_run_gets_a_notch_fill() {
    let t = tech();
    let gap = t.space("m1", None).unwrap() - t.grid();
    for (x, connected) in [(1000, true), (3000, false)] {
        let mut case = Case::new(
            Graph {
                nodes: vec![pin_node("a"), via_node("w", "m1", "m2")],
                ..Default::default()
            },
            coordinates(&[("$zero", 0)]),
        );
        case.terminals.insert(
            "a".into(),
            Shape::new("m1", Rect::new(100, 100, 300, 300), NET),
        );
        case.base_shapes = vec![
            Shape::new("m1", Rect::new(0, 0, 1000, 400), NET),
            Shape::new("m1", Rect::new(x, 0, x + 400, 2000), NET),
        ];
        let mut f = fixed_box("run", NET, (x - gap - 400, 800, x - gap, 1800));
        f.layer = "m1".into();
        f.joins = BTreeSet::from(["a".into(), "w".into()]);
        let mut footprints = vec![f];
        case.joints = proofs::native_joints(
            &case.tech,
            &case.graph,
            &case.terminals,
            &footprints,
            &case.base_shapes,
            &BTreeSet::new(),
        )
        .unwrap();
        filled(&case.given(), &mut footprints).unwrap();
        if connected {
            assert_fill_reports_one_owner(&case.tech, &footprints[1], &case.coordinates, "run");
        }
        // A touches the piece at x=1000, carrying pin a to it. At
        // x=3000 it is disconnected despite sharing the net. Only the
        // connected case fills [x-gap,x] across the run's [800,1800].
        let fills: Vec<_> = footprints[1..]
            .iter()
            .map(|f| f.shape(&case.coordinates).unwrap().rect)
            .collect();
        assert_eq!(
            fills,
            if connected {
                vec![Rect::new(x - gap, 800, x, 1800)]
            } else {
                vec![]
            }
        );
    }
}

#[test]
fn an_access_draws_a_join_within_its_pin_bar_and_landing_windows() {
    let mut case = Case::new(
        Graph {
            nodes: vec![pin_node("p"), via_node("land", "m1", "m2")],
            accesses: vec![access()],
            ..Default::default()
        },
        coordinates(&[("$zero", 0), ("land.x", 0), ("land.y", 825)]),
    );
    let bar = Shape::new("m1", BAR, NET);
    case.terminals.insert("p".into(), pin_shape(400));
    case.base_shapes = vec![bar.clone()];
    let local = Rect::new(-200, -200, 200, 200);
    case.caps
        .insert("land".into(), vec![Shape::new("m1", local, NET)]);
    let mut footprints = vec![pad("land", "m1", local)];
    case.joints = proofs::native_joints(
        &case.tech,
        &case.graph,
        &case.terminals,
        &footprints,
        &case.base_shapes,
        &BTreeSet::new(),
    )
    .unwrap();
    filled(&case.given(), &mut footprints).unwrap();
    // Landing bottom is 825-200=625, 225 nm above the bar's y=400,
    // under m1's 230 nm space. Their common x window is [-200,200].
    let drawn: Vec<_> = footprints[1..]
        .iter()
        .map(|f| f.shape(&case.coordinates).unwrap())
        .collect();
    assert_eq!(
        drawn,
        vec![Shape::new("m1", Rect::new(-200, 400, 200, 625), NET)]
    );
    // The union is connected all the way from bar through join to pad,
    // and its transverse extent 400 nm exceeds m1's 230 nm width.
    let union = [
        bar.rect,
        drawn[0].rect,
        footprints[0].shape(&case.coordinates).unwrap().rect,
    ];
    assert_eq!(geometry::regions(&union).len(), 1);
    assert!(
        geometry::covered(
            &Rect::new(-200, 0, 200, 1025),
            union.into_iter().map(Ok::<_, String>)
        )
        .unwrap()
    );
}

/// The pin that an export's parts make (`one_rectangle`): the box of its
/// members' shapes where they cover it on one layer, a rail's pieces and
/// its metal end to end; refused where a gap parts them, where they make
/// an L, or where they stand on two layers, whatever the order of the
/// members.
#[test]
fn an_exports_parts_make_one_rectangle_on_one_layer_or_are_refused() {
    let export = Export {
        net: NET.into(),
        segment: "left".into(),
        parts: vec!["rail".into(), "right".into()],
        ..Default::default()
    };
    let m1 = |x0, y0, x1, y1| Shape::new("m1", Rect::new(x0, y0, x1, y1), NET);
    let refusal = "export Export(net='n', segment='left', run=False, parts=('rail', 'right')): \
                   its parts make no one rectangle on one layer, which a pin is";
    let refused = |parts: &[Shape]| match one_rectangle(&export, parts) {
        Err(Error::Layout(text)) => assert_eq!(text, refusal),
        other => panic!("{other:?}"),
    };
    // The rail, -1000 to 1000 by 0 to 340, and its pieces on to -3000 and
    // 3000, touching it end to end and overlapping it, in either order.
    let (left, rail, right) = (
        m1(-3000, 0, -900, 340),
        m1(-1000, 0, 1000, 340),
        m1(1000, 0, 3000, 340),
    );
    for parts in [
        vec![left.clone(), rail.clone(), right.clone()],
        vec![right.clone(), left.clone(), rail.clone()],
    ] {
        assert_eq!(
            one_rectangle(&export, &parts).unwrap(),
            m1(-3000, 0, 3000, 340)
        );
    }
    // A gap between the right piece and the rail, its box uncovered there.
    refused(&[left.clone(), rail.clone(), m1(1100, 0, 3000, 340)]);
    // The right piece lower than the rail, so that the box, 0 to 340
    // across the rail's, takes in metal that none of them has: an L.
    refused(&[left.clone(), rail.clone(), m1(1000, -340, 3000, 0)]);
    refused(&[left.clone(), rail.clone(), m1(1000, -200, 3000, 340)]);
    // The right piece on m2, over the rail's line: one box, two layers.
    refused(&[
        left,
        rail,
        Shape::new("m2", Rect::new(1000, 0, 3000, 340), NET),
    ]);
}

/// Exporting a continued rail terminal under a distinct pin node name resolves
/// to its underlying contact source so both left and right boundary-reaching
/// continuation wires classify as exported (`is_exported == true`), identical
/// to exporting a pin named after the source, whereas an unexported continued
/// rail stays unexported (`is_exported == false`).
#[test]
fn renamed_exported_continued_terminal_resolves_to_source_for_meeting_classification() {
    let run_case = |pin_name: &str, exports: Vec<Export>| -> Vec<(Edge, bool)> {
        let mut nodes = Ordered::new();
        let pin = Node {
            kind: Some(Kind::Pin(Box::new(Pin {
                name: pin_name.into(),
                source: "vdd.rail".into(),
                continues: true,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let pin_r = Node {
            kind: Some(Kind::Pin(Box::new(Pin {
                name: "vdd_er".into(),
                source: "vdd.rail".into(),
                continues: true,
                ..Default::default()
            }))),
            ..Default::default()
        };
        let bl = Boundary {
            name: "vdd_bl".into(),
            layer: "m1".into(),
            side: buffa::EnumValue::from(Side::LEFT),
            ..Default::default()
        };
        let br = Boundary {
            name: "vdd_br".into(),
            layer: "m1".into(),
            side: buffa::EnumValue::from(Side::RIGHT),
            ..Default::default()
        };
        nodes.insert(pin_name.to_string(), pin.clone());
        nodes.insert("vdd_er".to_string(), pin_r.clone());
        nodes.insert(
            "vdd_bl".to_string(),
            Node {
                kind: Some(Kind::Boundary(Box::new(bl.clone()))),
                ..Default::default()
            },
        );
        nodes.insert(
            "vdd_br".to_string(),
            Node {
                kind: Some(Kind::Boundary(Box::new(br.clone()))),
                ..Default::default()
            },
        );
        let seg_l = segment("vdd_to_l", "m1", pin_name, "vdd_bl", Direction::LEFT);
        let seg_r = segment("vdd_to_r", "m1", "vdd_er", "vdd_br", Direction::RIGHT);
        let graph = Graph {
            nodes: vec![
                pin,
                pin_r,
                nodes.get("vdd_bl").unwrap().clone(),
                nodes.get("vdd_br").unwrap().clone(),
            ],
            segments: vec![seg_l.clone(), seg_r.clone()],
            exports,
            ..Default::default()
        };
        let rail_shape = Shape::new("m1", Rect::new(0, 0, 1000, 400), "vdd");
        let terminals = ordered(vec![
            (pin_name.to_string(), rail_shape.clone()),
            ("vdd_er".to_string(), rail_shape),
        ]);
        let local_segments = ordered(vec![
            (
                "vdd_to_l".to_string(),
                fixed_box("vdd_to_l", "vdd", (-500, 0, 0, 400)),
            ),
            (
                "vdd_to_r".to_string(),
                fixed_box("vdd_to_r", "vdd", (1000, 0, 1500, 400)),
            ),
        ]);
        let boundaries = ordered(vec![("vdd_bl".to_string(), bl), ("vdd_br".to_string(), br)]);
        let continued = ordered(vec![
            ("vdd_to_l".to_string(), vec!["vdd.rail".to_string()]),
            ("vdd_to_r".to_string(), vec!["vdd.rail".to_string()]),
        ]);
        let runs = vec![vec![seg_l], vec![seg_r]];
        let mut request = request_testing::request(&request_testing::first("gf180mcuD"));
        request.placed.frozen = false;
        let tech = tech();
        let coords = coordinates(&[("$zero", 0)]);
        let rows_at = Ordered::new();
        let chosen = Ordered::new();
        let chosen_of = Ordered::new();
        let nets = Ordered::new();
        let drawing = Drawing {
            request: &request,
            tech: &tech,
            graph: &graph,
            nodes: &nodes,
            terminals: &terminals,
            runs: &runs,
            local_segments: &local_segments,
            boundaries: &boundaries,
            continued: &continued,
            base_shapes: &[],
            footprints: &[],
            coordinates: &coords,
            rows_at: &rows_at,
            gates: &[],
            held: &[],
            constraints: 0,
            access_bounds: &[],
            opened: &[],
            kept: &[],
            choices: &[],
            chosen: &chosen,
            chosen_of: &chosen_of,
            nets: &nets,
            end_rooms: &[],
        };
        let (_, _, meets) = at_edges(&drawing).expect("at_edges");
        meets
            .into_iter()
            .map(|(edge, _, exported)| (edge, exported))
            .collect()
    };

    let renamed = run_case(
        "vdd_el",
        vec![Export {
            net: "vdd".into(),
            segment: "vdd_el".into(),
            ..Default::default()
        }],
    );
    let source_named = run_case(
        "vdd.rail",
        vec![Export {
            net: "vdd".into(),
            segment: "vdd.rail".into(),
            ..Default::default()
        }],
    );
    assert_eq!(renamed, vec![(Edge::Left, true), (Edge::Right, true)]);
    assert_eq!(renamed, source_named);

    let unexported = run_case("vdd_el", Vec::new());
    assert_eq!(unexported, vec![(Edge::Left, false), (Edge::Right, false)]);

    let left_ext_only = run_case(
        "vdd_el",
        vec![Export {
            net: "vdd".into(),
            segment: "vdd_to_l".into(),
            ..Default::default()
        }],
    );
    assert_eq!(
        left_ext_only,
        vec![(Edge::Left, true), (Edge::Right, false)]
    );
}
