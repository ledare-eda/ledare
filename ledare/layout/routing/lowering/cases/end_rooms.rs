//! The requests of end_rooms_test.py's cases that lowered a graph on pins
//! alone, a layout of no rows of segment_cases.py's bend's block, its
//! shapes drawn before the routing by hand (`apply_lowering` on
//! `Layout(block, pdk)`): a run between two vias below another net's wall
//! (`walled`), two vias joined with a branch (`branched`), stacks of vias
//! at one point (`stacked`, `chained`, `collected`), and an edge that a
//! boundary sets. Its cases on the specimens' rows are the drawing's
//! (draw/lowering_cases/end_rooms.rs).

use cell_rust_proto::ledare::{Rect, RelaxationStatement};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::boundary::Side;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Statement, TwoCuts, two_cuts as axis};

use crate::first;
use crate::no_rows::request_on;
use crate::request_testing::{boundary, junction, object, pin, rect, segment, via};
use crate::segments::{bend, drawn_before, link_pin, message, on, stack, tech};

/// The id of end_rooms_test.py's test `$name` of the class `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.end_rooms_test.",
            $class,
            ".",
            $name
        )
    };
}

/// The wall's heights above the run, on gf180mcuD, whose m2 stands 0.31 um
/// from another net's: where every room fits (`ROOMY`), and where the
/// lower via's pad at the pin, at one cut, 0.14 um past its point, does
/// and its room there, 0.23 um, the pad that G13 would draw at the run's
/// end with the 15 nm that G13 widens each edge of another net's line,
/// doesn't (`TIGHT`).
pub const ROOMY: i64 = 600;
pub const TIGHT: i64 = 500;

/// The height of `branched`'s, `stacked`'s, `chained`'s and `collected`'s
/// pins, above everything that the bend's fixture draws.
pub const BRANCHED_Y: i64 = 20000;

/// Why the test's statement releases every room.
pub const RELEASED: &str = "the test's subject is the room that it releases";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let firsts = |requests: Vec<lowering::Request>| requests.into_iter().map(first).collect();
    let gf = "gf180mcuD";
    let wall = |above: i64, stated: Vec<Statement>| walled(gf, above, stated).request;
    let crossed = || {
        vec![
            two_cuts(&["vl"], axis::Axis::Y),
            two_cuts(&["vu"], axis::Axis::X),
        ]
    };
    let chain = || {
        vec![
            two_cuts(&["v1"], axis::Axis::Y),
            two_cuts(&["v2"], axis::Axis::Y),
            two_cuts(&["v3"], axis::Axis::X),
        ]
    };
    let and = |mut stated: Vec<Statement>, more: Statement| {
        stated.push(more);
        stated
    };
    vec![
        (
            id!(
                "EndRoomsTest",
                "test_the_rooms_keep_the_drawn_space_and_are_drawn_by_none"
            ),
            firsts(vec![wall(ROOMY, vec![])]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_where_no_room_fits_the_conflict_names_no_end_pads"
            ),
            firsts(vec![wall(TIGHT, vec![]), wall(TIGHT, vec![released()])]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_no_end_pads_releases_the_rooms_of_its_nets_and_metals"
            ),
            firsts(vec![
                wall(ROOMY, vec![]),
                wall(ROOMY, vec![released()]),
                wall(ROOMY, vec![no_end_pads(&[], &["m3"], &[], "its m3")]),
                wall(ROOMY, vec![no_end_pads(&["b0"], &[], &[], "another net")]),
            ]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_no_end_pads_at_a_via_releases_its_rooms_alone"
            ),
            firsts(vec![
                wall(
                    ROOMY,
                    vec![no_end_pads(&["link"], &[], &["vb"], "the test's via")],
                ),
                wall(ROOMY, vec![no_end_pads(&["link"], &[], &["a"], "a pin")]),
            ]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_sky130A_keeps_no_room_and_draws_as_before"
            ),
            firsts(vec![
                walled_on("sky130A", TIGHT, vec![]),
                walled_on("sky130A", TIGHT, vec![released()]),
            ]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_every_pad_that_g13_proposes_lies_within_the_room"
            ),
            firsts(vec![wall(ROOMY, vec![])]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_a_branch_at_the_far_station_stands_within_the_room"
            ),
            firsts(vec![branched(gf, None), branched(gf, Some(540))]),
        ),
        (
            id!(
                "EndRoomsTest",
                "test_an_edge_that_a_boundary_sets_holds_the_rooms"
            ),
            firsts(vec![edge(gf)]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_the_room_keeps_a_stack_from_crossing"
            ),
            firsts(vec![
                stacked(
                    gf,
                    vec![no_end_pads(&["link"], &["m2"], &["vl"], "the cross")],
                ),
                stacked(gf, vec![]),
            ]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_no_end_pads_releases_it_at_every_via_that_keeps_a_room"
            ),
            firsts(vec![
                stacked(
                    gf,
                    vec![no_end_pads(&["link"], &["m2"], &["vu"], "the landing")],
                ),
                stacked(gf, vec![no_end_pads(&["link"], &["m2"], &[], "the net")]),
                stacked(gf, vec![no_end_pads(&["link"], &["m3"], &[], "its m3")]),
            ]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_a_cross_that_statements_give_names_the_release"
            ),
            firsts(vec![
                stacked(gf, crossed()),
                stacked(
                    gf,
                    and(
                        crossed(),
                        no_end_pads(&["link"], &["m2"], &["vl"], "the cross"),
                    ),
                ),
            ]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_sky130A_keeps_no_room_and_draws_the_stack_as_before"
            ),
            firsts(vec![
                stacked("sky130A", vec![]),
                stacked("sky130A", vec![released()]),
            ]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_a_chain_of_landings_stands_at_its_first_vias_point"
            ),
            firsts(vec![
                chained(gf, vec![]),
                chained(gf, chain()),
                chained(
                    gf,
                    and(
                        chain(),
                        no_end_pads(&["link"], &["m3"], &["v2"], "the cross"),
                    ),
                ),
            ]),
        ),
        (
            id!(
                "CrossedStacksTest",
                "test_a_stack_on_a_landing_between_contacts_is_held"
            ),
            firsts(vec![
                collected(gf, vec![]),
                collected(gf, crossed()),
                collected(
                    gf,
                    and(
                        crossed(),
                        no_end_pads(&["link"], &["m3"], &["vl"], "the cross"),
                    ),
                ),
            ]),
        ),
    ]
}

fn sorted(names: &[&str]) -> Vec<String> {
    let mut found: Vec<String> = names.iter().map(|&n| n.into()).collect();
    found.sort();
    found.dedup();
    found
}

/// The statement that `nets`, on `layers`, at the routing's vias `at`,
/// omit G13's end pads, and that the lowering keeps no room for them, for
/// `why`: empty for every net, layer or via, each sorted as statements.py's
/// `no_end_pads` sorts them.
pub fn no_end_pads(nets: &[&str], layers: &[&str], at: &[&str], why: &str) -> Statement {
    let mut vias: Vec<String> = at.iter().map(|&a| a.into()).collect();
    vias.sort();
    Statement {
        kind: Some(Stated::NoEndPads(Box::new(RelaxationStatement {
            nets: sorted(nets),
            layers: sorted(layers),
            why: why.into(),
            at: vias,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// Every room released, the test's subject the room that it releases (the
/// test's `_RELEASED`).
pub fn released() -> Statement {
    no_end_pads(&[], &[], &[], RELEASED)
}

/// The statement that the vias `at` take their two cuts `along` the axis,
/// sorted as statements.py's `two_cuts` sorts them.
pub fn two_cuts(at: &[&str], along: axis::Axis) -> Statement {
    let mut vias: Vec<String> = at.iter().map(|&a| a.into()).collect();
    vias.sort();
    Statement {
        kind: Some(Stated::TwoCuts(Box::new(TwoCuts {
            at: vias,
            along: along.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `walled`'s request and the wall.
pub struct Walled {
    pub request: lowering::Request,
    pub wall: geometry::Rect,
}

/// An m2 run right from a via at an m1 pin at the origin, m1 to m2, to a
/// via from m2 to m3 that only the run holds, below another net's m2, a
/// wall that a placed object holds, whose bottom stands `above` the run
/// and which ends at x = 0.4 um, with `stated`, on `pdk` (the test's
/// `walled`): the request and the wall.
pub fn walled(pdk: &str, above: i64, stated: Vec<Statement>) -> Walled {
    let tech = tech(pdk);
    let wall = geometry::Rect::new(-3000, above, 400, above + 400);
    let low = stack(&tech, "m1", "m2", &["m1", "m2"], Vec::new());
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            via("va", "m1", "m2", Some("a"), None),
            via("vb", "m2", "m3", None, None),
        ],
        segments: vec![segment(
            "link",
            "m2",
            "va",
            "vb",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    };
    let request = request_on(
        pdk,
        bend(pdk),
        stated,
        vec![drawn_before("m2", "b0", message(&wall))],
        graph,
        vec![link_pin("a", "m1", message(&on(&low, "m1")))],
        Some(vec![object("wall", message(&wall))]),
    );
    Walled { request, wall }
}

fn walled_on(pdk: &str, above: i64, stated: Vec<Statement>) -> lowering::Request {
    walled(pdk, above, stated).request
}

/// A rectangle `width` by `height` nm centred on (`x`, `y`), as Python's
/// `Rect.centered`.
fn centered(x: i64, y: i64, width: i64, height: i64) -> Rect {
    message(&geometry::Rect::centered(x, y, width, height).expect("a rectangle"))
}

/// Two m1 pins of link 630 nm apart, at `BRANCHED_Y`, each with an m1-m2
/// via, vp and vq, joined on m2, and a branch up on m2 from vq to a
/// junction, with another net's m2 a placed object holds `wall` above the
/// pins' centre, from far left to x = 0.1 um, where given (the test's
/// `branched`).
pub fn branched(pdk: &str, wall: Option<i64>) -> lowering::Request {
    let y = BRANCHED_Y;
    let (p, q) = (centered(0, y, 380, 380), centered(630, y, 380, 380));
    let mut shapes = vec![
        drawn_before("m1", "link", p.clone()),
        drawn_before("m1", "link", q.clone()),
    ];
    let mut objects = Vec::new();
    if let Some(wall) = wall {
        let at = rect(-3000, y + wall, 100, y + wall + 400);
        shapes.push(drawn_before("m2", "b0", at.clone()));
        objects.push(object("wall", at));
    }
    let graph = graph::Graph {
        nodes: vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m1", "m2", Some("q"), None),
            junction("j", "m2", false),
        ],
        segments: vec![
            segment("link.run", "m2", "vp", "vq", Direction::RIGHT, 0, false),
            segment("link.up", "m2", "vq", "j", Direction::UP, 0, false),
        ],
        ..Default::default()
    };
    request_on(
        pdk,
        bend(pdk),
        Vec::new(),
        shapes,
        graph,
        vec![link_pin("p", "m1", p), link_pin("q", "m1", q)],
        Some(objects),
    )
}

/// `stacked`'s and `chained`'s pin: m1 of link at `BRANCHED_Y`, 1.0 um
/// wide and 1.4 um tall, drawn too; the request of `nodes` at it, of no
/// segment, stated `stated`.
fn at_the_pin(pdk: &str, nodes: Vec<graph::Node>, stated: Vec<Statement>) -> lowering::Request {
    let p = centered(0, BRANCHED_Y, 1000, 1400);
    let mut all = vec![pin("p", "p", NativeArea::OFF)];
    all.extend(nodes);
    request_on(
        pdk,
        bend(pdk),
        stated,
        vec![drawn_before("m1", "link", p.clone())],
        graph::Graph {
            nodes: all,
            ..Default::default()
        },
        vec![link_pin("p", "m1", p)],
        None,
    )
}

/// An m1 pin of link at `BRANCHED_Y`, 1.0 um wide and 1.4 um tall, with an
/// m1-m2 via at it, vl, and an m2-m3 via, vu, landing on the track of vl
/// alone, so at its point; with `stated` (the test's `stacked`).
pub fn stacked(pdk: &str, stated: Vec<Statement>) -> lowering::Request {
    at_the_pin(
        pdk,
        vec![
            via("vl", "m1", "m2", Some("p"), None),
            via("vu", "m2", "m3", None, Some(("vl", "vl"))),
        ],
        stated,
    )
}

/// `stacked`'s pin with three vias in a chain of landings, each on the
/// track of the one below alone: v1, m1-m2, at the pin, v2, m2-m3, on v1's
/// track, and v3, m3-m4, on v2's; with `stated` (the test's `chained`).
pub fn chained(pdk: &str, stated: Vec<Statement>) -> lowering::Request {
    at_the_pin(
        pdk,
        vec![
            via("v1", "m1", "m2", Some("p"), None),
            via("v2", "m2", "m3", None, Some(("v1", "v1"))),
            via("v3", "m3", "m4", None, Some(("v2", "v2"))),
        ],
        stated,
    )
}

/// Two m1 pins of link 3.4 um apart at `BRANCHED_Y`, each with an m1-m2
/// via, a and b, joined by an m2 run, a track of two vias, an m2-m3 via,
/// vl, landing on it between them, and an m3-m4 via, vu, landing on vl's
/// track alone; with `stated` (the test's `collected`).
pub fn collected(pdk: &str, stated: Vec<Statement>) -> lowering::Request {
    let y = BRANCHED_Y;
    let (p, q) = (centered(0, y, 380, 380), centered(3400, y, 380, 380));
    let graph = graph::Graph {
        nodes: vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("a", "m1", "m2", Some("p"), None),
            via("b", "m1", "m2", Some("q"), None),
            via("vl", "m2", "m3", None, Some(("a", "b"))),
            via("vu", "m3", "m4", None, Some(("vl", "vl"))),
        ],
        segments: vec![segment(
            "link.run",
            "m2",
            "a",
            "b",
            Direction::RIGHT,
            0,
            false,
        )],
        ..Default::default()
    };
    request_on(
        pdk,
        bend(pdk),
        stated,
        vec![
            drawn_before("m1", "link", p.clone()),
            drawn_before("m1", "link", q.clone()),
        ],
        graph,
        vec![link_pin("p", "m1", p), link_pin("q", "m1", q)],
        None,
    )
}

/// An m1-m2 via and an m2-m3 via at one junction, two cuts along y, the m3
/// wire up to the top edge and an m1 wire to the right edge, on `pdk`
/// (the test's `test_an_edge_that_a_boundary_sets_holds_the_rooms`).
pub fn edge(pdk: &str) -> lowering::Request {
    let (a, b) = (rect(-120, 0, 120, 2000), rect(-4000, -3000, -3000, -2760));
    let graph = graph::Graph {
        nodes: vec![
            pin("a", "a", NativeArea::OFF),
            pin("b", "b", NativeArea::OFF),
            junction("j", "m2", false),
            via("v1", "m1", "m2", Some("j"), None),
            via("v2", "m2", "m3", Some("j"), None),
            boundary("n", "m3", Side::TOP),
            boundary("e", "m1", Side::RIGHT),
        ],
        segments: vec![
            segment("rise", "m1", "a", "v1", Direction::UP, 0, false),
            segment("up", "m3", "v2", "n", Direction::UP, 0, false),
            segment("out", "m1", "b", "e", Direction::RIGHT, 0, false),
        ],
        exports: vec![graph::Export {
            net: "link".into(),
            segment: "rise".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    request_on(
        pdk,
        bend(pdk),
        vec![two_cuts(&["v1", "v2"], axis::Axis::Y)],
        vec![
            drawn_before("m1", "link", a.clone()),
            drawn_before("m1", "link", b.clone()),
        ],
        graph,
        vec![link_pin("a", "m1", a), link_pin("b", "m1", b)],
        None,
    )
}
