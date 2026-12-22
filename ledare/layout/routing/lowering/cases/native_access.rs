// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of native_access_test.py's `NativeAccessTest`: native
//! accesses lowered on native metal drawn by hand, on a layout of no rows
//! of segment_cases.py's bend's block, two resistors of the PDK's
//! poly_high, 6 um long (`apply_lowering`), on each PDK. Each request is
//! lowered.py's `request_of` of the layout's snapshot, as the lowering's
//! cases of no rows build it (lowering_cases' `no_rows::request_on`): its
//! circuit as `Netlist.build` names and orders it, its statements, every
//! shape drawn so far, the block's own, and their extent, the graph, and
//! the pins and objects that the test gave, the lowering free to widen and
//! its completion the IR's rule. A via's pads are the device primitives' (`via`, landed on
//! m1 and m2), as the Python's `primitives.via` drew them. A crate of its
//! own beside lowering_cases, whose helpers it uses: a test's
//! library, which no action's program links.

use buffa::MessageField;
use cell_rust_proto::ledare::{RelaxationStatement, Shape, shape::Source};
use geometry::Rect;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;
use tech::{LeastRows, Tech};

use lowering_cases::no_rows;
use lowering_cases::request_testing::{graph, object, pin, request_pin, segment, shape, via};

/// The processes, in the Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The net that every case draws.
pub const NET: &str = "link";

/// A side of an access, as the test names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Up,
    Down,
}

const SIDES: [Side; 2] = [Side::Up, Side::Down];

/// `pdk`'s rules, as the cases read their figures.
pub fn tech(pdk: &str) -> Tech {
    Tech::new(lowering_cases::request_testing::descriptor(pdk)).expect("the PDK's rules")
}

fn message(at: Rect) -> cell_rust_proto::ledare::Rect {
    lowering_cases::request_testing::rect(at.x0, at.y0, at.x1, at.y1)
}

/// A shape of `net` on `layer` at `at`, drawn before the routing as the
/// block's own (`cell_pb2.Shape.BLOCK`).
fn drawn(layer: &str, net: &str, at: Rect) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(message(at)),
        source: Source::BLOCK.into(),
        ..Default::default()
    }
}

/// The pin `name` on `layer` at `at`, of `NET`, as a test gives it.
fn given(name: &str, layer: &str, at: Rect) -> placed::Pin {
    request_pin(name, shape(layer, NET, message(at)))
}

/// The first request of `graph` on a layout of no rows on `pdk` of
/// segment_cases.py's bend's block (lowering_cases' `no_rows::request_on`
/// of its `segment_block`), its statements `stated` and its shapes
/// `shapes`, at `pins` and, where the test gave any, `objects`.
fn request_of(
    pdk: &str,
    stated: Vec<Statement>,
    shapes: Vec<Shape>,
    graph: graph::Graph,
    pins: Vec<placed::Pin>,
    objects: Option<Vec<placed::Object>>,
) -> lowering::Request {
    let block = no_rows::top(no_rows::segment_block(pdk, "bend"));
    no_rows::request_on(pdk, block, stated, shapes, graph, pins, objects)
}

/// Half m1's least width, taken up to a whole grid step.
fn half(tech: &Tech) -> i64 {
    let (width, grid) = (tech.width("m1").expect("m1's width"), tech.grid());
    (width + 2 * grid - 1) / (2 * grid) * grid
}

/// A via's m1 and m2 pads at (0, 0), each landed on a larger shape of its
/// net (`_notch_pads`).
pub fn pads(tech: &Tech) -> (Rect, Rect) {
    let stack = devices::primitives::Stack {
        landed: vec!["m1".into(), "m2".into()],
        ..Default::default()
    };
    let shapes = devices::primitives::via(tech, "m1", "m2", 0, 0, NET, &stack).expect("a via");
    let pad = |layer: &str| {
        shapes
            .iter()
            .find(|s| s.layer == layer)
            .expect("a pad")
            .rect
    };
    (pad("m1"), pad("m2"))
}

/// The graph of an access from the pin native, the bar's, to a via,
/// landing, at the pin anchor, its escape on m1 from native to landing on
/// `side`.
fn access_graph(side: Side) -> graph::Graph {
    let (direction, access) = match side {
        Side::Up => (
            graph::segment::Direction::UP,
            graph::native_access::Side::UP,
        ),
        Side::Down => (
            graph::segment::Direction::DOWN,
            graph::native_access::Side::DOWN,
        ),
    };
    graph::Graph {
        nodes: vec![
            pin("native", "native", graph::pin::NativeArea::REQUIRED),
            pin("anchor", "anchor", graph::pin::NativeArea::OFF),
            via("landing", "m1", "m2", Some("anchor"), None),
        ],
        segments: vec![segment(
            "escape", "m1", "native", "landing", direction, 0, false,
        )],
        accesses: vec![graph::NativeAccess {
            name: "access".into(),
            pin: "native".into(),
            landing: "landing".into(),
            side: access.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The bar of native m1 that each access leaves, and its pin.
pub const BAR: Rect = Rect {
    x0: -1000,
    y0: 0,
    x1: 1000,
    y1: 400,
};

/// A case of a join (test_native_join_closes_only_subspacing_necks_on_both_sides):
/// its request, and what its test reads.
pub struct Join {
    pub pdk: &'static str,
    pub side: Side,
    pub gap: i64,
    pub space: i64,
    /// The landing's m1 pad, where the lowering stands it.
    pub pad: Rect,
    pub request: lowering::Request,
}

/// An access from the bar, its landing's pad `gap` beyond the bar on
/// `side`, at 0, a grid step and m1's space, on each PDK.
pub fn joins() -> Vec<Join> {
    let mut found = Vec::new();
    for pdk in PDKS {
        let tech = tech(pdk);
        let space = tech.space("m1", None).expect("m1's space");
        let (m1, m2) = pads(&tech);
        for side in SIDES {
            for gap in [0, tech.grid(), space] {
                let y = match side {
                    Side::Down => -m1.y1 - gap,
                    Side::Up => BAR.y1 - m1.y0 + gap,
                };
                let h = half(&tech);
                let request = request_of(
                    pdk,
                    Vec::new(),
                    vec![drawn("m1", NET, BAR)],
                    access_graph(side),
                    vec![
                        given("native", "m1", Rect::new(-h, 0, h, 400)),
                        given("anchor", "m2", m2.moved(0, y)),
                    ],
                    None,
                );
                found.push(Join {
                    pdk,
                    side,
                    gap,
                    space,
                    pad: m1.moved(0, y),
                    request,
                });
            }
        }
    }
    found
}

/// A case of a notch (`_notch`): its request, and what its test reads.
pub struct Notch {
    pub pdk: &'static str,
    pub side: Side,
    pub gap: i64,
    pub space: i64,
    /// m1's least width.
    pub width: i64,
    /// The landing's m1 pad, where the lowering stands it.
    pub pad: Rect,
    /// The strap of the landing's net beyond the pad.
    pub strap: Rect,
    pub request: lowering::Request,
}

/// An access from the bar, whose landing's pad overhangs the bar on `side`
/// towards a strap of its net `gap` beyond the pad, which overlaps the pad
/// across the lane by `overlap`, else wholly (`_notch`).
fn notch(pdk: &'static str, side: Side, gap: i64, overlap: i64) -> Notch {
    let tech = tech(pdk);
    let (m1, m2) = pads(&tech);
    let x0 = if overlap != 0 { m1.x1 - overlap } else { -1000 };
    let (y, strap) = match side {
        Side::Up => {
            let y = 300 - m1.y0;
            (
                y,
                Rect::new(x0, y + m1.y1 + gap, 1000, y + m1.y1 + gap + 400),
            )
        }
        Side::Down => {
            let y = 100 - m1.y1;
            (
                y,
                Rect::new(x0, y + m1.y0 - gap - 400, 1000, y + m1.y0 - gap),
            )
        }
    };
    let h = half(&tech);
    let request = request_of(
        pdk,
        Vec::new(),
        vec![drawn("m1", NET, BAR), drawn("m1", NET, strap)],
        access_graph(side),
        vec![
            given("native", "m1", Rect::new(-h, 0, h, 400)),
            given("anchor", "m2", m2.moved(0, y)),
        ],
        None,
    );
    Notch {
        pdk,
        side,
        gap,
        space: tech.space("m1", None).expect("m1's space"),
        width: tech.width("m1").expect("m1's width"),
        pad: m1.moved(0, y),
        strap,
        request,
    }
}

/// The notches of test_native_notch_closes_a_landings_gap_to_other_metal_of_its_net,
/// on each PDK: each side's at a gap of 0, a grid step, a grid step under
/// m1's space and m1's space, then the one whose strap overlaps the pad
/// across the lane by a grid step under m1's least width, up, a grid step
/// beyond it (`narrow`).
pub fn notches() -> Vec<Notch> {
    let mut found = Vec::new();
    for pdk in PDKS {
        let tech = tech(pdk);
        let space = tech.space("m1", None).expect("m1's space");
        let grid = tech.grid();
        for side in SIDES {
            for gap in [0, grid, space - grid, space] {
                found.push(notch(pdk, side, gap, 0));
            }
        }
        let narrow = tech.width("m1").expect("m1's width") - grid;
        found.push(notch(pdk, Side::Up, grid, narrow));
    }
    found
}

/// A case of test_a_narrow_notch_beside_a_landing_is_lacked: its request,
/// and what its test reads.
pub struct NarrowNotch {
    /// How far the strap overlaps the pad across the lane.
    pub across: i64,
    pub width: i64,
    pub pad: Rect,
    pub strap: Rect,
    pub request: lowering::Request,
}

/// On gf180mcuD, a strap of the landing's net beside its pad along x, a
/// grid step under m1's space from it, across their common extent of m1's
/// least width, and of a grid step less.
pub fn narrow_notches() -> Vec<NarrowNotch> {
    let pdk = "gf180mcuD";
    let tech = tech(pdk);
    let (m1, m2) = pads(&tech);
    let y = 300 - m1.y0;
    let pad = m1.moved(0, y);
    let grid = tech.grid();
    let gap = tech.space("m1", None).expect("m1's space") - grid;
    let width = tech.width("m1").expect("m1's width");
    let h = half(&tech);
    [width, width - grid]
        .into_iter()
        .map(|across| {
            let strap = Rect::new(pad.x1 + gap, 200, pad.x1 + gap + 400, pad.y0 + across);
            NarrowNotch {
                across,
                width,
                pad,
                strap,
                request: request_of(
                    pdk,
                    Vec::new(),
                    vec![drawn("m1", NET, BAR), drawn("m1", NET, strap)],
                    access_graph(Side::Up),
                    vec![
                        given("native", "m1", Rect::new(-h, 0, h, 400)),
                        given("anchor", "m2", m2.moved(0, y)),
                    ],
                    None,
                ),
            }
        })
        .collect()
}

/// The graph of the terminals a and b collected on one track (the
/// testdata's native_*.txtpb): its vias, `<prefix>.via0` and `.via1`, from
/// m1 up to `top`, a's escape on m1 and b's on the sides given, its bus,
/// `<prefix>.bus0`, on `top`, and each terminal's access, enveloped by both
/// vias.
pub fn collected(prefix: &str, top: &str, sides: [Side; 2]) -> graph::Graph {
    let named = |what: &str| format!("{prefix}.{what}");
    let vias = [named("via0"), named("via1")];
    let mut segments = Vec::new();
    let mut accesses = Vec::new();
    for (k, (terminal, side)) in ["a", "b"].into_iter().zip(sides).enumerate() {
        let (direction, access) = match side {
            Side::Up => (
                graph::segment::Direction::UP,
                graph::native_access::Side::UP,
            ),
            Side::Down => (
                graph::segment::Direction::DOWN,
                graph::native_access::Side::DOWN,
            ),
        };
        segments.push(segment(
            &named(&format!("escape{k}")),
            "m1",
            terminal,
            &vias[k],
            direction,
            0,
            false,
        ));
        accesses.push(graph::NativeAccess {
            name: named(&format!("access{k}")),
            pin: terminal.into(),
            landing: vias[k].clone(),
            side: access.into(),
            envelope: vias.to_vec(),
            ..Default::default()
        });
    }
    segments.push(segment(
        &named("bus0"),
        top,
        &vias[0],
        &vias[1],
        graph::segment::Direction::RIGHT,
        0,
        false,
    ));
    graph::Graph {
        nodes: vec![
            pin("a", "a", graph::pin::NativeArea::AUTO),
            pin("b", "b", graph::pin::NativeArea::AUTO),
            via(&vias[0], "m1", top, None, None),
            via(&vias[1], "m1", top, None, None),
        ],
        segments,
        accesses,
        ..Default::default()
    }
}

fn bounds_released() -> Statement {
    Statement {
        kind: Some(Stated::NoEndPads(Box::new(RelaxationStatement {
            why: "the test's subject is the bounds".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The collector's case on one PDK
/// (test_collector_bounds_equal_explicit_orders_and_follow_moved_native_metal),
/// its requests in the Python's order, and what its test reads.
pub struct Collector {
    pub pdk: &'static str,
    /// The floor, another net's native metal below the pins, as each of
    /// the first two requests draws it: at offset 0, and 500 nm lower.
    pub floors: [Rect; 2],
    /// a and b collected on m2, the floor at offset 0 (`drawn`).
    pub actual: lowering::Request,
    /// The same with its accesses dropped and the floor below each via by
    /// orders, the floor an object (`old`).
    pub explicit: lowering::Request,
    /// The same as `actual`, its shapes drawn in reverse and its accesses in
    /// reverse (`reverse_drawn`).
    pub reversed: lowering::Request,
    /// `actual`, the floor 500 nm lower.
    pub lowered: lowering::Request,
    /// The pins with another net's metal across a's lane, `obstacle`, which
    /// obstructs a's access (`blocked`).
    pub blocked: lowering::Request,
    pub obstacle: Rect,
    /// a and b collected on a track named bus on m2, then m3 (the layer
    /// edit).
    pub edits: [(&'static str, lowering::Request); 2],
}

impl Collector {
    /// Its requests, in the Python's order.
    pub fn requests(self) -> Vec<lowering::Request> {
        let mut found = vec![
            self.actual,
            self.explicit,
            self.reversed,
            self.lowered,
            self.blocked,
        ];
        found.extend(self.edits.into_iter().map(|(_, request)| request));
        found
    }
}

/// A case of a collector of two pins wider across than the escapes' ends
/// (proposals/done/lowering_construction_choices.md, "Step 5, family 2"): its
/// request, and what its test reads.
pub struct WideCollector {
    pub pdk: &'static str,
    /// a's and b's windows, each as wide as its native metal.
    pub windows: [Rect; 2],
    /// Another net's native metal beside a's window, right of it by m1's
    /// space, in a's lane.
    pub obstacle: Rect,
    pub request: lowering::Request,
}

/// a and b collected on m2 as the collector's case collects them, each
/// pin's window 1.2 um wide, as its native metal is, and another net's
/// metal beside a's, right of it, which bounds a's landing left of it, on
/// each PDK: where the fixed lane refused them, each landing stands where
/// the part of its window that the metal leaves clear holds it.
pub fn wide_collectors() -> Vec<WideCollector> {
    PDKS.into_iter()
        .map(|pdk| {
            let tech = tech(pdk);
            let windows = [
                Rect::new(-600, 0, 600, 2000),
                Rect::new(3400, 0, 4600, 2000),
            ];
            let m1_space = tech.space("m1", None).expect("m1's space");
            let obstacle = Rect::new(600 + m1_space, 500, 1100 + m1_space, 1500);
            let mut shapes: Vec<Shape> = windows.iter().map(|w| drawn("m1", NET, *w)).collect();
            shapes.push(drawn("m1", "b0", obstacle));
            let request = request_of(
                pdk,
                Vec::new(),
                shapes,
                collected("collector", "m2", [Side::Up, Side::Up]),
                vec![given("a", "m1", windows[0]), given("b", "m1", windows[1])],
                None,
            );
            WideCollector {
                pdk,
                windows,
                obstacle,
                request,
            }
        })
        .collect()
}

/// The collector's case on each PDK.
pub fn collectors() -> Vec<Collector> {
    PDKS.into_iter().map(collector).collect()
}

fn collector(pdk: &'static str) -> Collector {
    let tech = tech(pdk);
    let h = half(&tech);
    let pins = || {
        vec![
            given("a", "m1", Rect::new(-h, 0, h, 2000)),
            given("b", "m1", Rect::new(4000 - h, 0, 4000 + h, 2000)),
        ]
    };
    let pin_shapes = || {
        vec![
            drawn("m1", NET, Rect::new(-h, 0, h, 2000)),
            drawn("m1", NET, Rect::new(4000 - h, 0, 4000 + h, 2000)),
        ]
    };
    // Another net's native metal below the pins, as far below them as the
    // layout draws two nets' metal apart.
    let space = tech
        .drawn_space("m1", None, LeastRows::default())
        .expect("m1's drawn space");
    let floor = Rect::new(-2000, -space - 200, 6000, -space);
    let floors = [floor, floor.moved(0, -500)];
    let graph = || collected("collector", "m2", [Side::Up, Side::Up]);
    let with_floor = |at: Rect| {
        let mut shapes = pin_shapes();
        shapes.push(drawn("m1", "b0", at));
        shapes
    };
    let actual = request_of(
        pdk,
        vec![bounds_released()],
        with_floor(floors[0]),
        graph(),
        pins(),
        None,
    );
    let mut manual = graph();
    manual.accesses.clear();
    manual.orders = ["collector.via0", "collector.via1"]
        .into_iter()
        .map(|tap| graph::SpatialOrder {
            direction: graph::spatial_order::Direction::BOTTOM_TO_TOP.into(),
            items: vec!["floor".into(), tap.into()],
            ..Default::default()
        })
        .collect();
    let mut floor_object = object("floor", message(floors[0]));
    floor_object.layers = vec!["m1".into()];
    floor_object.spaces = vec![placed::Space {
        layer: "m1".into(),
        nm: space,
        ..Default::default()
    }];
    let explicit = request_of(
        pdk,
        vec![bounds_released()],
        with_floor(floors[0]),
        manual,
        pins(),
        Some(vec![floor_object]),
    );
    let mut reverse_graph = graph();
    reverse_graph.accesses.reverse();
    let mut reverse_shapes = with_floor(floors[0]);
    reverse_shapes.reverse();
    let reversed = request_of(pdk, Vec::new(), reverse_shapes, reverse_graph, pins(), None);
    let lowered = request_of(
        pdk,
        vec![bounds_released()],
        with_floor(floors[1]),
        graph(),
        pins(),
        None,
    );
    let mut blocking = pin_shapes();
    let m1_space = tech.space("m1", None).expect("m1's space");
    let obstacle = Rect::new(h + m1_space, 500, 1000, 1500);
    blocking.push(drawn("m1", "b0", obstacle));
    let blocked = request_of(pdk, Vec::new(), blocking, graph(), pins(), None);
    let edits = ["m2", "m3"].map(|layer| {
        (
            layer,
            request_of(
                pdk,
                Vec::new(),
                pin_shapes(),
                collected("bus", layer, [Side::Up, Side::Up]),
                pins(),
                None,
            ),
        )
    });
    Collector {
        pdk,
        floors,
        actual,
        explicit,
        reversed,
        lowered,
        blocked,
        obstacle,
        edits,
    }
}

/// The case of test_a_collector_between_two_rows_takes_each_contact_from_its_side
/// on one PDK: its request, and what its test reads.
pub struct Between {
    pub pdk: &'static str,
    /// a's pin, below the track, and b's, above it.
    pub a: Rect,
    pub b: Rect,
    /// The bars of another net: over a's lane, and under b's.
    pub over_a: Rect,
    pub under_b: Rect,
    pub request: lowering::Request,
}

/// One track for a below it, whose escape rises to it, and b above it,
/// whose escape falls, each access bounded by the bar of another net in its
/// own lane, on each PDK.
pub fn betweens() -> Vec<Between> {
    PDKS.into_iter()
        .map(|pdk| {
            let tech = tech(pdk);
            let h = half(&tech);
            let (a, b) = (
                Rect::new(-h, 0, h, 2000),
                Rect::new(4000 - h, 7000, 4000 + h, 9000),
            );
            let (over_a, under_b) = (
                Rect::new(-1000, 5000, 1000, 5400),
                Rect::new(3000, 3000, 5000, 3400),
            );
            let request = request_of(
                pdk,
                Vec::new(),
                vec![
                    drawn("m1", NET, a),
                    drawn("m1", NET, b),
                    drawn("m1", "b0", over_a),
                    drawn("m1", "b0", under_b),
                ],
                collected("track", "m2", [Side::Up, Side::Down]),
                vec![given("a", "m1", a), given("b", "m1", b)],
                None,
            );
            Between {
                pdk,
                a,
                b,
                over_a,
                under_b,
                request,
            }
        })
        .collect()
}

/// An `m1` collector lowered without and with an unrelated `m5` segment
/// elsewhere in the graph (`m5_independent`): `lane_metal` and `lane_bounds`
/// use `m1`'s drawn space (`terminal.layer`), never the graph's widest
/// segment's (`m5`).
pub struct M5Independent {
    pub pdk: &'static str,
    pub without_m5: lowering::Request,
    pub with_m5: lowering::Request,
}

/// On each PDK, an `m1` collector with native `m1` metal below (`floor`)
/// and beside `a`'s window (`side`, strictly outside `m1`'s drawn space
/// from the lane and strictly within `m5`'s), lowered with and without an
/// unrelated `m5` segment elsewhere in the graph.
pub fn m5_independent() -> Vec<M5Independent> {
    PDKS.into_iter()
        .map(|pdk| {
            let tech = tech(pdk);
            let h = half(&tech);
            let (m1_pad, m2_pad) = pads(&tech);
            let lane_x1 = m1_pad.x1.max(m2_pad.x1);
            let m1_space = tech
                .drawn_space("m1", None, LeastRows::default())
                .expect("m1's drawn space");
            let m5_space = tech
                .drawn_space("m5", None, LeastRows::default())
                .expect("m5's drawn space");
            assert!(m5_space > m1_space, "{pdk}: m5 space must exceed m1 space");
            let pins = || {
                vec![
                    given("a", "m1", Rect::new(-h, 0, h, 2000)),
                    given("b", "m1", Rect::new(4000 - h, 0, 4000 + h, 2000)),
                ]
            };
            let floor = Rect::new(-2000, -m1_space - 200, 6000, -m1_space);
            // Place `side` strictly outside `lane_x1 + m1_space` (safe for m1)
            // yet strictly inside `lane_x1 + m5_space` (would obstruct `a`'s
            // lane if `lane_metal` read `m5`'s drawn space).
            let side_x0 = lane_x1 + m1_space;
            assert!(side_x0 < lane_x1 + m5_space, "{pdk}");
            let side = Rect::new(side_x0, 500, side_x0 + 400, 1500);
            let base_shapes = || {
                vec![
                    drawn("m1", NET, Rect::new(-h, 0, h, 2000)),
                    drawn("m1", NET, Rect::new(4000 - h, 0, 4000 + h, 2000)),
                    drawn("m1", "b0", floor),
                    drawn("m1", "b1", side),
                ]
            };
            let without_m5 = request_of(
                pdk,
                vec![bounds_released()],
                base_shapes(),
                collected("collector", "m2", [Side::Up, Side::Up]),
                pins(),
                None,
            );
            let mut g_with_m5 = collected("collector", "m2", [Side::Up, Side::Up]);
            let m5_w = tech.width("m5").expect("m5's width").max(1000);
            let m5_a = Rect::new(10_000, 10_000, 10_000 + m5_w, 10_000 + m5_w);
            let m5_b = Rect::new(14_000, 10_000, 14_000 + m5_w, 10_000 + m5_w);
            g_with_m5
                .nodes
                .push(pin("m5_a", "m5_a", graph::pin::NativeArea::OFF));
            g_with_m5
                .nodes
                .push(pin("m5_b", "m5_b", graph::pin::NativeArea::OFF));
            g_with_m5.segments.push(segment(
                "m5_run",
                "m5",
                "m5_a",
                "m5_b",
                graph::segment::Direction::RIGHT,
                0,
                false,
            ));
            let mut shapes_with_m5 = base_shapes();
            shapes_with_m5.push(drawn("m5", "vss", m5_a));
            shapes_with_m5.push(drawn("m5", "vss", m5_b));
            let mut pins_with_m5 = pins();
            pins_with_m5.push(request_pin("m5_a", shape("m5", "vss", message(m5_a))));
            pins_with_m5.push(request_pin("m5_b", shape("m5", "vss", message(m5_b))));
            let with_m5 = request_of(
                pdk,
                vec![bounds_released()],
                shapes_with_m5,
                g_with_m5,
                pins_with_m5,
                None,
            );
            M5Independent {
                pdk,
                without_m5,
                with_m5,
            }
        })
        .collect()
}

/// An `m1` order against a layerless tap rail (`native.taps.rail`) lowered
/// without and with unrelated `m3` and `m5` segments elsewhere in the graph
/// (`RailOrderIndependent`).
pub struct RailOrderIndependent {
    pub pdk: &'static str,
    pub rail_y1: i64,
    pub m1_drawn_space: i64,
    pub without_upper: lowering::Request,
    pub with_m3_and_m5: lowering::Request,
}

/// On each PDK, an `m1 -> m2` via `v` pulled down toward an `m2` pin below
/// `native.taps.rail` (`layers=[]`, `net="vss"`, `role=RAIL`) and stopped by
/// an `on m1` order `native.taps.rail below v`, lowered with and without
/// unrelated `m3` and `m5` segments elsewhere in the graph.
pub fn rail_order_m5_m3_independent() -> Vec<RailOrderIndependent> {
    PDKS.into_iter()
        .map(|pdk| {
            let tech = tech(pdk);
            let h1 = half(&tech);
            let grid = tech.grid();
            let w2 = tech.width("m2").expect("m2's width");
            let h2 = -(-w2).div_euclid(2 * grid) * grid;
            let m1_drawn_space = tech
                .drawn_space("m1", None, LeastRows::default())
                .expect("m1's drawn space");
            let m3_drawn = tech
                .drawn_space("m3", None, LeastRows::default())
                .expect("m3's drawn space");
            let m5_drawn = tech
                .drawn_space("m5", None, LeastRows::default())
                .expect("m5's drawn space");
            assert!(m5_drawn > m1_drawn_space, "{pdk}");
            assert!(m3_drawn > m1_drawn_space, "{pdk}");

            let rail = Rect::new(-2000, -400, 2000, 0);
            let p_rect = Rect::new(3000 - h1, -1000, 3000 + h1, 3000);
            let q_rect = Rect::new(-h2, -2000, h2, -1600);
            let mut rail_obj = object("native.taps.rail", message(rail));
            rail_obj.net = "vss".into();
            rail_obj.role = placed::object::Role::RAIL.into();

            let base_graph = || graph_rust_proto::ledare::routing::Graph {
                nodes: vec![
                    pin("p", "p", graph::pin::NativeArea::OFF),
                    pin("q", "q", graph::pin::NativeArea::OFF),
                    via("v", "m1", "m2", None, None),
                ],
                segments: vec![
                    segment(
                        "arm",
                        "m1",
                        "p",
                        "v",
                        graph::segment::Direction::LEFT,
                        0,
                        false,
                    ),
                    segment(
                        "drop",
                        "m2",
                        "v",
                        "q",
                        graph::segment::Direction::DOWN,
                        0,
                        false,
                    ),
                ],
                orders: vec![
                    graph_rust_proto::ledare::routing::SpatialOrder {
                        direction:
                            graph_rust_proto::ledare::routing::spatial_order::Direction::BOTTOM_TO_TOP
                                .into(),
                        items: vec!["native.taps.rail".into(), "v".into()],
                        layers: vec!["m1".into()],
                        name: "above_rail".into(),
                        ..Default::default()
                    },
                    graph_rust_proto::ledare::routing::SpatialOrder {
                        direction:
                            graph_rust_proto::ledare::routing::spatial_order::Direction::BOTTOM_TO_TOP
                                .into(),
                        items: vec!["native.taps.rail".into(), "arm".into()],
                        layers: vec!["m1".into()],
                        name: "arm_above_rail".into(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            };
            let base_shapes = || {
                vec![
                    drawn("m1", "vss", rail),
                    drawn("m1", NET, p_rect),
                    drawn("m2", NET, q_rect),
                ]
            };
            let base_pins = || vec![given("p", "m1", p_rect), given("q", "m2", q_rect)];

            let without_upper = request_of(
                pdk,
                Vec::new(),
                base_shapes(),
                base_graph(),
                base_pins(),
                Some(vec![rail_obj.clone()]),
            );

            let mut g_upper = base_graph();
            let mut shapes_upper = base_shapes();
            let mut pins_upper = base_pins();
            for (layer, net, y) in [("m3", "b0", 10_000), ("m5", "b1", 14_000)] {
                let w = tech.width(layer).expect("width").max(1000);
                let a = Rect::new(10_000, y, 10_000 + w, y + w);
                let b = Rect::new(14_000, y, 14_000 + w, y + w);
                let pa = format!("{layer}_a");
                let pb = format!("{layer}_b");
                g_upper
                    .nodes
                    .push(pin(&pa, &pa, graph::pin::NativeArea::OFF));
                g_upper
                    .nodes
                    .push(pin(&pb, &pb, graph::pin::NativeArea::OFF));
                g_upper.segments.push(segment(
                    &format!("{layer}_run"),
                    layer,
                    &pa,
                    &pb,
                    graph::segment::Direction::RIGHT,
                    0,
                    false,
                ));
                shapes_upper.push(drawn(layer, net, a));
                shapes_upper.push(drawn(layer, net, b));
                pins_upper.push(request_pin(&pa, shape(layer, net, message(a))));
                pins_upper.push(request_pin(&pb, shape(layer, net, message(b))));
            }
            let with_m3_and_m5 = request_of(
                pdk,
                Vec::new(),
                shapes_upper,
                g_upper,
                pins_upper,
                Some(vec![rail_obj]),
            );
            RailOrderIndependent {
                pdk,
                rail_y1: rail.y1,
                m1_drawn_space,
                without_upper,
                with_m3_and_m5,
            }
        })
        .collect()
}
