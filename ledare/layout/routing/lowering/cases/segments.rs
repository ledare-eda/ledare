//! The requests of segments_test.py's cases that lowered a graph on pins
//! alone, a layout of no rows of segment_cases.py's bend's block, its shapes
//! drawn before the routing by hand (`apply_lowering` on `Layout(block,
//! pdk)`): a native area that the pin's metal qualifies or not; vias' pads
//! that a run joins, near or a spacing apart; a pad just past its native
//! metal; a run too short; and a joint inside a run. The cases on the
//! specimens themselves are the drawing's (draw/lowering_cases/segments.rs).

use buffa::MessageField;
use cell_rust_proto::ledare::{Rect, RelaxationStatement, Shape, shape::Source};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;
use tech::{LeastRows, Tech};

use crate::no_rows::{request_on, segment_block, top};
use crate::request_testing::{descriptor, junction, object, pin, rect, request_pin, segment, via};
use crate::{drawn, first, result_of};

/// The id of segments_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.segments_test.SegmentsTest.",
            $name
        )
    };
}

/// The PDKs that these cases run on, in their order.
pub const PDKS: [&str; 2] = ["sky130A", "gf180mcuD"];

/// The native area's kinds of metal at the pin, in the test's order.
pub const KINDS: [&str; 6] = [
    "missing",
    "wrong_net",
    "wrong_layer",
    "small",
    "valid",
    "blocked",
];

/// The run's directions, in the tests' order.
pub const DIRECTIONS: [Direction; 2] = [Direction::RIGHT, Direction::UP];

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let each = |f: &dyn Fn(&str) -> Vec<lowering::Request>| -> Vec<lowering::LoweringRequest> {
        PDKS.iter().flat_map(|pdk| f(pdk)).map(first).collect()
    };
    vec![
        (
            id!("test_native_area_requires_existing_qualified_metal"),
            each(&|pdk| KINDS.iter().map(|kind| native_area(pdk, kind)).collect()),
        ),
        (
            id!("test_automatic_native_area_credit_falls_back_to_sized_access"),
            each(&|pdk| [false, true].map(|q| automatic(pdk, q)).into()),
        ),
        (
            id!("test_connected_via_pads_close_only_subspacing_run_notches"),
            each(&|pdk| {
                DIRECTIONS
                    .iter()
                    .flat_map(|&d| [true, false].map(|close| connected(pdk, d, close).request))
                    .collect()
            }),
        ),
        (
            id!("test_a_runs_minimum_area_counts_the_pads_at_its_ends"),
            each(&|pdk| DIRECTIONS.map(|d| joined(pdk, d, None, true)).into()),
        ),
        (
            id!("test_vias_that_a_run_joins_merge_without_a_notch_or_a_neck"),
            each(&|pdk| {
                DIRECTIONS
                    .iter()
                    .flat_map(|&d| {
                        merge_gaps(pdk).into_iter().flat_map(move |gap| {
                            [
                                joined(pdk, d, None, false),
                                joined(pdk, d, Some(gap), false),
                            ]
                        })
                    })
                    .collect()
            }),
        ),
        (
            id!("test_a_pad_just_past_its_native_metal_closes_only_a_subspacing_notch"),
            each(&|pdk| {
                [true, false]
                    .map(|close| just_past(pdk, close).request)
                    .into()
            }),
        ),
        (
            id!("test_the_fill_joins_the_straps_on_its_native_metal"),
            each(&|pdk| vec![straps(pdk).request]),
        ),
        (
            id!("test_run_area_still_rejects_a_too_short_split_wire"),
            each(&|pdk| vec![too_short(pdk)]),
        ),
        (
            id!("test_interior_joint_keeps_branch_via_order_and_export"),
            each(&|pdk| [false, true].map(|blocked| interior(pdk, blocked)).into()),
        ),
    ]
}

/// `pdk`'s rules.
pub fn tech(pdk: &str) -> Tech {
    Tech::new(descriptor(pdk)).expect("the PDK's rules")
}

/// Half `layer`'s least width, up to the grid.
fn half(tech: &Tech, layer: &str) -> i64 {
    let grid = tech.grid();
    let width = tech.width(layer).expect("the layer's width");
    -(-width).div_euclid(2 * grid) * grid
}

/// A shape of `net`'s `layer` at `at` drawn before the routing as the
/// block's own.
pub(crate) fn drawn_before(layer: &str, net: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(at),
        source: Source::BLOCK.into(),
        ..Default::default()
    }
}

/// The pin `name` of link's `layer` at `at`.
pub(crate) fn link_pin(name: &str, layer: &str, at: Rect) -> placed::Pin {
    request_pin(name, crate::request_testing::shape(layer, "link", at))
}

pub(crate) fn message(r: &geometry::Rect) -> Rect {
    rect(r.x0, r.y0, r.x1, r.y1)
}

/// The shapes of a stack of vias at the origin from `bottom` to `top` of
/// link, the conductors `landed` landed (primitives.py's `via`), and the
/// regions that its cuts fill.
pub fn stack(
    tech: &Tech,
    bottom: &str,
    top: &str,
    landed: &[&str],
    regions: Vec<(String, geometry::Rect)>,
) -> Vec<devices::Shape> {
    let stack = devices::primitives::Stack {
        landed: landed.iter().map(|&l| l.into()).collect(),
        regions,
        ..Default::default()
    };
    devices::primitives::via(tech, bottom, top, 0, 0, "link", &stack).expect("the via's shapes")
}

/// The shape of `layer` among `shapes`.
pub fn on(shapes: &[devices::Shape], layer: &str) -> geometry::Rect {
    shapes
        .iter()
        .find(|s| s.layer == layer)
        .unwrap_or_else(|| panic!("a shape on {layer}"))
        .rect
}

/// The bend's block on `pdk`, its top module.
pub(crate) fn bend(pdk: &str) -> circuit_rust_proto::ledare::Module {
    top(segment_block(pdk, "bend"))
}

/// link's end pads' rooms released, the test's subject the pads'.
fn no_end_pads() -> Statement {
    Statement {
        kind: Some(Stated::NoEndPads(Box::new(RelaxationStatement {
            nets: vec!["link".into()],
            why: "the test's subject is the pads".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// link stated at one cut, at `at` where given, the test's subject `why`.
fn single_cuts(at: &[&str], why: &str) -> Statement {
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["link".into()],
                why: Some(why.into()),
                at: at.iter().map(|&a| a.into()).collect(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn order(direction: Order, items: &[&str], layers: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        layers: layers.iter().map(|&l| l.into()).collect(),
        ..Default::default()
    }
}

/// An m2 escape from pin a, its native area required, to pin b two grid
/// steps right, on the bend's block, the metal at a of `kind`: none, of
/// another net, on another layer, as small as the pin, large, or large with
/// another net's metal at b (the test's).
pub fn native_area(pdk: &str, kind: &str) -> lowering::Request {
    let tech = tech(pdk);
    let half = half(&tech, "m2");
    let gap = 2 * tech.grid();
    let a = rect(-half, -half, half, half);
    let b = rect(gap - half, -half, gap + half, half);
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::REQUIRED),
            pin("b", "b", NativeArea::OFF),
        ],
        segments: vec![segment(
            "short_escape",
            "m2",
            "a",
            "b",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    };
    let mut shapes = Vec::new();
    if kind != "missing" {
        let layer = if kind == "wrong_layer" { "m3" } else { "m2" };
        let at = if kind == "small" {
            a.clone()
        } else {
            rect(-2000, -2000, half, 2000)
        };
        let net = if kind == "wrong_net" { "b0" } else { "link" };
        shapes.push(drawn_before(layer, net, at));
    }
    if kind == "blocked" {
        shapes.push(drawn_before("m2", "b0", b.clone()));
    }
    request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        shapes,
        graph,
        vec![link_pin("a", "m2", a), link_pin("b", "m2", b)],
        None,
    )
}

/// An m2 escape from pin a, its native area automatic, to a junction, the
/// metal at a large enough to qualify, where `qualified`, else the pin's
/// own.
pub fn automatic(pdk: &str, qualified: bool) -> lowering::Request {
    let tech = tech(pdk);
    let half = half(&tech, "m2");
    let a = rect(-half, -half, half, half);
    let graph = graph::Graph {
        nodes: vec![pin("a", "a", NativeArea::AUTO), junction("b", "m2", false)],
        segments: vec![segment(
            "escape",
            "m2",
            "a",
            "b",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    };
    let metal = if qualified {
        rect(-2000, -2000, half, 2000)
    } else {
        a.clone()
    };
    request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        vec![drawn_before("m2", "link", metal)],
        graph,
        vec![link_pin("a", "m2", a)],
        None,
    )
}

/// segments_test.py's connected pads' case and what its test reads: the
/// request, the via's m2 pad as primitives.py draws it, and the gap
/// between the pads.
pub struct Connected {
    pub request: lowering::Request,
    pub upper: geometry::Rect,
    pub gap: i64,
}

/// Two vias from m1 pins up to m2, each pin a via1's landed m1 pad, on one
/// m1 plate, an m2 bridge and an m1 one between them, the vias' m2 pads
/// `close`, a grid step within m2's space, else a grid step past it, along
/// `direction`.
pub fn connected(pdk: &str, direction: Direction, close: bool) -> Connected {
    let tech = tech(pdk);
    let pads = stack(&tech, "m1", "m2", &["m1", "m2"], Vec::new());
    let (native, upper) = (on(&pads, "m1"), on(&pads, "m2"));
    let space = tech.space("m2", None).expect("m2's space");
    let gap = if close {
        space - tech.grid()
    } else {
        space + tech.grid()
    };
    let right = direction == Direction::RIGHT;
    let distance = if right { upper.width() } else { upper.height() } + gap;
    let (dx, dy) = if right { (distance, 0) } else { (0, distance) };
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::REQUIRED),
            pin("b", "b", NativeArea::REQUIRED),
            via("va", "m1", "m2", Some("a"), None),
            via("vb", "m1", "m2", Some("b"), None),
        ],
        segments: vec![
            segment("bridge", "m2", "va", "vb", direction, 0, false),
            segment("native_bridge", "m1", "va", "vb", direction, 0, false),
        ],
        ..Default::default()
    };
    let request = request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        vec![drawn_before("m1", "link", rect(-2000, -2000, 4000, 4000))],
        graph,
        vec![
            link_pin("a", "m1", message(&native)),
            link_pin("b", "m1", message(&native.moved(dx, dy))),
        ],
        None,
    );
    Connected {
        request,
        upper,
        gap,
    }
}

/// The gaps at which the merging vias' m2 pads face each other on `pdk`, in
/// the test's order: overlapping, touching, a grid step within m2's space,
/// a space apart.
pub fn merge_gaps(pdk: &str) -> [i64; 4] {
    let tech = tech(pdk);
    let space = tech.space("m2", None).expect("m2's space");
    [-tech.grid(), 0, space - tech.grid(), space]
}

/// An m2 run, `direction` from a via at an m1 pin at the origin, m1 to m2,
/// to a via from m2 to m3 that only the run holds; or, with `gap`, that a
/// wall holds so far off that their m2 pads' facing edges are `gap` apart,
/// as the via stands where only the run holds it (that run lowered first,
/// as the test lowered it); with `single`, link's single cuts stated
/// (segments_test.py's `_joined_vias`).
pub fn joined(
    pdk: &str,
    direction: Direction,
    gap: Option<i64>,
    single: bool,
) -> lowering::Request {
    let tech = tech(pdk);
    let mut stated = vec![no_end_pads()];
    if single {
        stated.push(single_cuts(&[], "the test's subject is the pads' area"));
    }
    let low = stack(&tech, "m1", "m2", &["m1", "m2"], Vec::new());
    let mut orders = Vec::new();
    let mut objects = Vec::new();
    if let Some(gap) = gap {
        let free = result_of(&first(joined(pdk, direction, None, false)));
        let free = drawn(&free);
        let at = free
            .points
            .iter()
            .find(|p| p.name == "vb")
            .expect("vb's point");
        let high: Vec<geometry::Rect> = free
            .shapes
            .iter()
            .filter(|o| o.owner == "vb")
            .filter_map(|o| o.shape.as_option())
            .map(|s| {
                let r = s.rect.as_option().expect("a rect");
                geometry::Rect::new(r.x0, r.y0, r.x1, r.y1).moved(-at.x, -at.y)
            })
            .collect();
        let high_m2 = free
            .shapes
            .iter()
            .filter(|o| o.owner == "vb")
            .filter_map(|o| o.shape.as_option())
            .position(|s| s.layer == "m2")
            .map(|k| high[k])
            .expect("vb's m2 pad");
        let a = on(&low, "m2");
        let horizontal = direction == Direction::RIGHT;
        let nearest = high
            .iter()
            .map(|r| if horizontal { r.x0 } else { r.y0 })
            .min()
            .expect("vb's shapes");
        let at = if horizontal {
            a.x1 - high_m2.x0
        } else {
            a.y1 - high_m2.y0
        } + gap;
        let edge = at + nearest
            - tech
                .drawn_space("m2", None, LeastRows::default())
                .expect("m2's drawn space");
        if horizontal {
            objects.push(object("wall", rect(-6000, 2000, edge, 2400)));
            orders.push(order(Order::LEFT_TO_RIGHT, &["wall", "vb"], &[]));
        } else {
            objects.push(object("wall", rect(2000, -6000, 2400, edge)));
            orders.push(order(Order::BOTTOM_TO_TOP, &["wall", "vb"], &[]));
        }
    }
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            via("va", "m1", "m2", Some("a"), None),
            via("vb", "m2", "m3", None, None),
        ],
        segments: vec![segment("link", "m2", "va", "vb", direction, 0, false)],
        orders,
        ..Default::default()
    };
    request_on(
        pdk,
        bend(pdk),
        stated,
        Vec::new(),
        graph,
        vec![link_pin("a", "m1", message(&on(&low, "m1")))],
        Some(objects),
    )
}

/// segments_test.py's pad just past its native metal and what its test
/// reads: the request, the rail, and the gap at which the via's m1 pad
/// stands past it.
pub struct JustPast {
    pub request: lowering::Request,
    pub rail: geometry::Rect,
    pub gap: i64,
}

/// An m1 wire from a rail's pin lifting to m2 past the rail's end, as far
/// past it as an order against a wall puts the via, `close`, a grid step
/// within m1's space, else a grid step past it; link's end pads' rooms
/// released.
pub fn just_past(pdk: &str, close: bool) -> JustPast {
    let tech = tech(pdk);
    let space = tech.space("m1", None).expect("m1's space");
    let rail = geometry::Rect::new(-4000, 0, 0, 400);
    let regions = devices::primitives::row_regions(&tech, "m1", "m2", 2, "x", &Vec::new())
        .expect("the regions of two cuts");
    let pads = stack(&tech, "m1", "m2", &["m1"], regions);
    let behind = on(&pads, "m1").x0 - pads.iter().map(|p| p.rect.x0).min().expect("pads");
    let gap = if close {
        space - tech.grid()
    } else {
        space + tech.grid()
    };
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            via("v", "m1", "m2", None, None),
        ],
        segments: vec![segment(
            "extension",
            "m1",
            "a",
            "v",
            Direction::RIGHT,
            0,
            false,
        )],
        orders: vec![order(Order::LEFT_TO_RIGHT, &["wall", "v"], &[])],
        ..Default::default()
    };
    let drawn_space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1's drawn space");
    let wall = rect(-6000, 2000, rail.x1 + gap - drawn_space - behind, 2400);
    let request = request_on(
        pdk,
        bend(pdk),
        vec![no_end_pads()],
        vec![drawn_before("m1", "link", message(&rail))],
        graph,
        vec![link_pin("a", "m1", message(&rail))],
        Some(vec![object("wall", wall)]),
    );
    JustPast { request, rail, gap }
}

/// segments_test.py's fill beside the straps and what its test reads: the
/// request, the strap's top, and m1's space.
pub struct Straps {
    pub request: lowering::Request,
    pub top: i64,
    pub space: i64,
}

/// Another strap landing on the rail at a pin of its own, a grid step in
/// from the rail's end and a space above the extension, which lifts to m2
/// past the rail's end, a grid step within m1's space; the strap stated
/// left of v on m1, v at one cut.
pub fn straps(pdk: &str) -> Straps {
    let tech = tech(pdk);
    let grid = tech.grid();
    let space = tech.space("m1", None).expect("m1's space");
    let width = tech.width("m1").expect("m1's width");
    let rail = geometry::Rect::new(-4000, 0, 0, 2000);
    let pads = stack(&tech, "m1", "m2", &["m1"], Vec::new());
    let behind = on(&pads, "m1").x0 - pads.iter().map(|p| p.rect.x0).min().expect("pads");
    let gap = space - grid;
    let top = rail.y0 + width + space;
    let strap = geometry::Rect::new(rail.x1 - grid - width, top, rail.x1 - grid, 3000);
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            pin("b", "b", NativeArea::OFF),
            pin("c", "c", NativeArea::OFF),
            via("v", "m1", "m2", None, None),
        ],
        segments: vec![
            segment("extension", "m1", "a", "v", Direction::RIGHT, 0, false),
            segment("strap", "m1", "c", "b", Direction::DOWN, 0, false),
        ],
        orders: vec![
            order(Order::LEFT_TO_RIGHT, &["wall", "v"], &[]),
            order(Order::LEFT_TO_RIGHT, &["strap", "v"], &["m1"]),
        ],
        ..Default::default()
    };
    let drawn_space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1's drawn space");
    let wall = rect(-6000, 4000, rail.x1 + gap - drawn_space - behind, 4400);
    let request = request_on(
        pdk,
        bend(pdk),
        vec![single_cuts(&["v"], "the test's subject")],
        vec![drawn_before("m1", "link", message(&rail))],
        graph,
        vec![
            link_pin("a", "m1", rect(rail.x0, rail.y0, rail.x1, rail.y0 + width)),
            link_pin("b", "m1", rect(rail.x0, top, rail.x1, top + width)),
            link_pin("c", "m1", rect(strap.x0, 3000 - width, strap.x1, 3000)),
        ],
        Some(vec![object("wall", wall)]),
    );
    Straps {
        request,
        top,
        space,
    }
}

/// Two m2 segments through a junction between pins two grid steps apart,
/// too short for m2's minimum area.
pub fn too_short(pdk: &str) -> lowering::Request {
    let tech = tech(pdk);
    let grid = tech.grid();
    let width = -(-tech.width("m2").expect("m2's width")).div_euclid(2 * grid) * 2 * grid;
    let half = width / 2;
    let gap = 2 * grid;
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            pin("b", "b", NativeArea::OFF),
            junction("joint", "m2", false),
        ],
        segments: vec![
            segment("one", "m2", "a", "joint", Direction::RIGHT, 0, false),
            segment("two", "m2", "joint", "b", Direction::RIGHT, 0, false),
        ],
        ..Default::default()
    };
    request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        Vec::new(),
        graph,
        vec![
            link_pin("a", "m2", rect(-half, -half, half, half)),
            link_pin("b", "m2", rect(gap - half, -half, gap + half, half)),
        ],
        None,
    )
}

/// Four pins about a joint inside a run on m2, a via up to m3 at the
/// joint, a branch up and a lift down from it, an order keeping the joint
/// right of an object far above, the run's second segment exported; with
/// `blocked`, another net's m2 drawn inside the run.
pub fn interior(pdk: &str, blocked: bool) -> lowering::Request {
    let tech = tech(pdk);
    let pins: Vec<placed::Pin> = [
        ("a", "m2", 0, 0),
        ("b", "m2", 4000, 0),
        ("c", "m2", 2000, 4000),
        ("d", "m3", 2000, -4000),
    ]
    .into_iter()
    .map(|(name, layer, x, y)| {
        let half = half(&tech, layer);
        link_pin(name, layer, rect(x - half, y - half, x + half, y + half))
    })
    .collect();
    let mut nodes: Vec<graph::Node> = ["a", "b", "c", "d"]
        .into_iter()
        .map(|n| pin(n, n, NativeArea::OFF))
        .collect();
    nodes.push(junction("joint", "m2", false));
    nodes.push(via("via", "m2", "m3", Some("joint"), None));
    let graph = graph::Graph {
        nodes,
        segments: vec![
            segment("one", "m2", "a", "joint", Direction::RIGHT, 0, false),
            segment("two", "m2", "via", "b", Direction::RIGHT, 0, false),
            segment("branch", "m2", "joint", "c", Direction::UP, 0, false),
            segment("lift", "m3", "via", "d", Direction::DOWN, 0, false),
        ],
        orders: vec![order(Order::LEFT_TO_RIGHT, &["limit", "joint"], &[])],
        exports: vec![graph::Export {
            net: "link".into(),
            segment: "two".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let shapes = if blocked {
        vec![drawn_before("m2", "b0", rect(900, -100, 1100, 100))]
    } else {
        Vec::new()
    };
    request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        shapes,
        graph,
        pins,
        Some(vec![object("limit", rect(0, 10000, 500, 11000))]),
    )
}
