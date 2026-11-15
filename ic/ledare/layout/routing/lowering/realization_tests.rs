//! The fills of the notches that the drawing leaves, each answer the
//! Python's: fill_widths_test.py's cases, an access's join to its bar, its
//! notch to its net's metal, two pads on a run and a run's pad to its pin's
//! metal, each filled at the layer's least width across and left a grid
//! step narrower; and notch_test.py's, two pads of one conductor facing
//! along x and along y, filled at the least width and left narrower, the
//! fill naming both objects. And the paths that no recorded call reaches:
//! an access's join down to its bar, its notches to its pin's own metal,
//! covered by another net's and to metal that holds a pin, the pad of a
//! via at a run's own pin, two runs' ends and an end's edge at a tie, and
//! the joined
//! gaps of fills of one object, of pairs by their gaps, of two shapes drawn
//! before the routing and beside one. On gf180mcuD, as the Python's.

use std::collections::BTreeSet;

#[path = "request_testing.rs"]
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

/// `rect` on `layer` about its owner's point (fill_widths_test.py's `_pad`).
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
    caps: Ordered<String, Vec<Shape>>,
    runs: Vec<Vec<Segment>>,
    tracks: Ordered<String, Track>,
    continued: Ordered<String, String>,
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
            caps: Ordered::new(),
            runs: Vec::new(),
            tracks: Ordered::new(),
            continued: Ordered::new(),
            base_shapes: Vec::new(),
            joints: Vec::new(),
            coordinates,
        }
    }

    fn given(&self) -> Given<'_> {
        Given {
            request: &self.request,
            tech: &self.tech,
            graph: &self.graph,
            nodes: &self.nodes,
            alias: &self.alias,
            terminals: &self.terminals,
            caps: &self.caps,
            runs: &self.runs,
            tracks: &self.tracks,
            continued: &self.continued,
            base_shapes: &self.base_shapes,
            joints: &self.joints,
            coordinates: &self.coordinates,
        }
    }
}

// fill_widths_test.py's: a bar of n's m1, the pin p on it, an access from p
// up to its landing, whose m1 pad stands about its point.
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
/// `gap` above the bar (fill_widths_test.py's `_landing`).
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
fn two_pads_on_a_run_are_joined_no_narrower_than_m2() {
    // Two vias' m2 pads on one run along x, a grid step under m2's space
    // apart, the second offset across the run so that they overlap by m2's
    // width, or a grid step less: the first pair is filled, the second left.
    let t = tech();
    let (width, space, grid) = (
        t.width("m2").unwrap(),
        t.space("m2", None).unwrap(),
        t.grid(),
    );
    let half = width / 2;
    for across in [width, width - grid] {
        let square = Rect::new(-half, -half, half, half);
        let mut footprints = vec![
            pad("a", "m2", square),
            pad("b", "m2", square.moved(0, width - across)),
        ];
        let points = coordinates(&[
            ("a.x", 0),
            ("a.y", 0),
            ("b.x", width + space - grid),
            ("b.y", 0),
        ]);
        let mut case = Case::new(
            Graph {
                nodes: vec![via_node("a", "m1", "m2"), via_node("b", "m1", "m2")],
                ..Default::default()
            },
            points.clone(),
        );
        case.runs = vec![vec![segment("run", "m2", "a", "b", Direction::RIGHT)]];
        pad_joins(&case.given(), &mut footprints).expect("the joins");
        let fills = &footprints[2..];
        if across < width {
            assert!(fills.is_empty(), "{across}");
            continue;
        }
        let [fill] = fills else {
            panic!("one fill: {fills:?}");
        };
        assert_eq!(
            fill.shape(&points).expect("a shape").rect,
            Rect::new(half, -half, width + half - grid, half)
        );
    }
}

#[test]
fn pads_on_a_run_are_ordered_along_it() {
    // Two vias' m2 pads twice m2's width across a run, a grid step under
    // m2's space apart along it, the second a grid step aside across it
    // either way, along x and along y: the pads face each other along the
    // run whatever way their centres order across it. Each fill the
    // Python's (scratch/step7b/pad_order.py).
    let t = tech();
    let (width, space, grid) = (
        t.width("m2").unwrap(),
        t.space("m2", None).unwrap(),
        t.grid(),
    );
    let half = width / 2;
    let step = width + space - grid;
    let mut found = Vec::new();
    for (direction, along_x) in [(Direction::RIGHT, true), (Direction::UP, false)] {
        for by in [grid, -grid] {
            let (tall, aside) = if along_x {
                (Rect::new(-half, -width, half, width), (0, by))
            } else {
                (Rect::new(-width, -half, width, half), (by, 0))
            };
            let mut footprints = vec![
                pad("a", "m2", tall),
                pad("b", "m2", tall.moved(aside.0, aside.1)),
            ];
            let (bx, by_) = if along_x { (step, 0) } else { (0, step) };
            let points = coordinates(&[("a.x", 0), ("a.y", 0), ("b.x", bx), ("b.y", by_)]);
            let mut case = Case::new(
                Graph {
                    nodes: vec![via_node("a", "m1", "m2"), via_node("b", "m1", "m2")],
                    ..Default::default()
                },
                points.clone(),
            );
            case.runs = vec![vec![segment("run", "m2", "a", "b", direction)]];
            pad_joins(&case.given(), &mut footprints).expect("the joins");
            let fills: Vec<(String, Rect)> = footprints[2..]
                .iter()
                .map(|f| (f.owner.clone(), f.shape(&points).expect("a shape").rect))
                .collect();
            found.push((along_x, by, fills));
        }
    }
    let fill = |r: (i64, i64, i64, i64)| {
        vec![("$pad_join:run:0".to_string(), Rect::new(r.0, r.1, r.2, r.3))]
    };
    assert_eq!(
        found,
        vec![
            (true, 5, fill((140, -275, 415, 280))),
            (true, -5, fill((140, -280, 415, 275))),
            (false, 5, fill((-275, 140, 280, 415))),
            (false, -5, fill((-280, 140, 275, 415))),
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
    // notch_test.py's: two pads of one conductor facing each other along x
    // under m2's space, overlapping across by the least width, or a grid
    // step less: the first is filled across their overlap, the second left;
    // and alike along y.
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

/// A fill as the scratch run writes the Python's
/// (scratch/step7b/unreached.py): its owner, its edges, where `points` put
/// it, what it joins and the objects that it names.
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
    // first is filled, the Python's (scratch/step7b/unreached.py).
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
        let mut footprints = Vec::new();
        native_joins(&case.given(), &mut footprints).expect("the joins");
        found.push((gap, fills_text(&footprints, &points)));
    }
    let expected: &[(i64, &[&str])] = &[
        (
            225,
            &[
                "$native_join:acc | $zero-1000 land.y+130 $zero-770 $zero+0 | -1000 -225 -770 0 | \
               joins= of=land",
            ],
        ),
        (0, &[]),
        (230, &[]),
    ];
    assert_eq!(found, answers(expected));
}

#[test]
fn an_accesss_notches_are_the_pythons() {
    // The landing's pad a grid step under m1's space above the bar that
    // holds the pin: no notch to the pin's own metal. The landing's pad
    // over the bar, a strap of n above it a grid step under the space
    // (fill_widths_test.py's): the notch is filled where another net's
    // metal covers it, not where its own net's does, and where the strap
    // holds a pin, the fill joins the pin as well as what joins the
    // landing. Each the Python's (scratch/step7b/unreached.py).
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
fn the_native_ends_are_the_pythons() {
    // A run up from pin p on the bar to via v, whose m1 pad stands a grid
    // step under m1's space above the bar's right end: no fill where v
    // stands at p itself, by its alias, and one where it doesn't; two runs
    // up, from p on a bar far right to v and from q on the bar to w, each
    // filled, in the order of their fills' rectangles; and v's pad's left
    // edge at the bar's: the fill's left edge is the pad's, which follows
    // v. Each the Python's (scratch/step7b/unreached.py).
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

#[test]
fn the_joined_gaps_are_the_pythons() {
    // Two fills of one access's landing side by side along x, a grid step
    // under m2's space apart: the fill between them names the landing once.
    // b to a's right 100 nm away and c above it 200 nm away: the nearer
    // pair first, though c's fill is the lower by its rectangle. Two shapes
    // drawn before the routing as far apart, and a routed shape of their
    // net far away: nothing between the two. A routed shape beside one
    // drawn before the routing: the fill names the routed shape alone. Each
    // the Python's (scratch/step7b/unreached.py).
    let t = tech();
    let gap = t.space("m2", None).unwrap() - t.grid();
    let boxed = |owner: &str, r: (i64, i64, i64, i64), of: &[&str]| Footprint {
        of: of.iter().map(|o| o.to_string()).collect(),
        ..fixed_box(owner, NET, r)
    };
    let shape = |r: (i64, i64, i64, i64)| Shape::new("m2", Rect::new(r.0, r.1, r.2, r.3), NET);
    let cases: Vec<(&str, Vec<Footprint>, Vec<Shape>)> = vec![
        (
            "objects shared",
            vec![
                boxed("$native_notch:acc:0", (0, 0, 500, 500), &["land"]),
                boxed(
                    "$native_notch:acc:1",
                    (500 + gap, 0, 1000 + gap, 500),
                    &["land"],
                ),
            ],
            vec![],
        ),
        (
            "the nearest first",
            vec![
                boxed("a", (0, 0, 500, 500), &[]),
                boxed("b", (600, 0, 1100, 500), &[]),
                boxed("c", (0, 700, 500, 1200), &[]),
            ],
            vec![],
        ),
        (
            "two drawn before",
            vec![boxed("a", (-5000, 0, -4500, 500), &[])],
            vec![
                shape((0, 0, 500, 500)),
                shape((500 + gap, 0, 1000 + gap, 500)),
            ],
        ),
        (
            "beside a shape drawn before",
            vec![boxed("a", (0, 0, 500, 500), &[])],
            vec![shape((500 + gap, 0, 1000 + gap, 500))],
        ),
    ];
    let points = coordinates(&[("$zero", 0)]);
    let mut found = Vec::new();
    for (name, footprints, base) in cases {
        let mut case = Case::new(Graph::default(), points.clone());
        case.joints = base
            .iter()
            .map(|_| BTreeSet::from(["j".to_string()]))
            .collect();
        case.base_shapes = base;
        let fills = joined_gaps(&case.given(), &footprints, &|_, _| true).expect("the fills");
        found.push((name, fills_text(&fills, &points)));
    }
    let expected: &[(&str, &[&str])] = &[
        (
            "objects shared",
            &[
                "$pad_join:$native_notch:acc:0:$native_notch:acc:1:0 | $zero+500 $zero+0 $zero+775 \
               $zero+500 | 500 0 775 500 | joins=j of=land",
            ],
        ),
        (
            "the nearest first",
            &[
                "$pad_join:a:b:0 | $zero+500 $zero+0 $zero+600 $zero+500 | 500 0 600 500 | joins=j \
                 of=a,b",
                "$pad_join:a:c:1 | $zero+0 $zero+500 $zero+500 $zero+700 | 0 500 500 700 | joins=j \
                 of=a,c",
            ],
        ),
        ("two drawn before", &[]),
        (
            "beside a shape drawn before",
            &[
                "$native_fill:a:0 | $zero+500 $zero+0 $zero+775 $zero+500 | 500 0 775 500 | joins=j \
               of=a",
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
    // past_64_bits_test.py's `test_the_fills_widths`: a routed shape 2^63
    // nm high and as wide, or a nm less, beside a small one of its net.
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
    // past_64_bits_test.py's: the bar that held the access's window, where
    // the single-cut pass moved the rows, no longer under it.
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
        let mut footprints = Vec::new();
        assert_eq!(
            refusal(native_joins(&case.given(), &mut footprints)),
            said,
            "{bar:?}"
        );
    }
}
