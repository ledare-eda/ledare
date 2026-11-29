// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of requests_test.py's `RequestsTest`, the lowering's two
//! requests: where the solve moves the native rows, the first request's
//! decision, built again field by field (`decisions`), with the rows placed
//! again at its gaps as the drawing places them (draw_lowering's
//! `place_again_of`), draws through the drawing request as the drawing
//! builds it (`drawing_request_of`) what the drawing's own lowering of the
//! same first request draws (`lowered_from`), on rows, on frames, with
//! stated vias and with a matched pair's crossings; a drawing request's
//! message, edited as its records could hold it otherwise, is read and
//! drawn, and one whose decision's member names no via is refused; and
//! where the solve leaves the rows, the first request draws what the
//! drawing's own lowering draws. Each test's requests are those of its run
//! here (`asked`), in their order.

use buffa::Message;
use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::Package;
use draw_lowering::{Lowered, Said};
use expansion_rust_proto::ledare::stick::Expanded;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::request_testing::{pin, segment, via};
use lowering_cases::{Given, RowsRead, first};
use lowering_rust_proto::ledare::lowering;
use placement_rust_proto::ledare::rows::Placed as Rows;

use crate::asked::Asked;
use crate::decisions::rebuilt_decision;
use crate::declared::{
    Nmos, block, declarations_stated, exact, frame, frames_at_top, ground, inout, least,
    moderate_match, taps, transistors,
};
use crate::room_of::{request, shape};
use crate::single_cut_vias::state;
use crate::{Placed, blank_diagram, place};

/// The id of requests_test.py's test `$name` of the class `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.requests_test.",
            $class,
            ".",
            $name
        )
    };
}

/// The cases' PDK.
pub const PDK: &str = "gf180mcuD";

/// A drawing request of `d`.
pub fn drawing(d: lowering::Drawing) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(lowering::__buffa::oneof::lowering_request::Request::Drawing(Box::new(d))),
        ..Default::default()
    }
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let both = |make| both_ways(make).asked;
    vec![
        (
            id!("RequestsTest", "test_what_the_messages_take_is_drawn"),
            messages_taken().asked,
        ),
        (
            id!("RequestsTest", "test_a_member_that_names_no_via_is_refused"),
            misnamed_drawn().asked,
        ),
        (
            id!(
                "RequestsTest",
                "test_a_decision_built_again_draws_the_rows_cell"
            ),
            both(on_rows),
        ),
        (
            id!(
                "RequestsTest",
                "test_a_decision_built_again_draws_the_frames_cell"
            ),
            both(on_frames),
        ),
        (
            id!(
                "RequestsTest",
                "test_a_decision_with_stated_vias_draws_the_rows_cell"
            ),
            both(with_stated_vias),
        ),
        (
            id!(
                "RequestsTest",
                "test_a_decision_with_crossings_draws_the_pairs_cell"
            ),
            both(equal),
        ),
        (
            id!(
                "RequestsTest",
                "test_rows_that_the_solve_leaves_are_drawn_by_the_first_request"
            ),
            left_rows().asked,
        ),
    ]
}

/// ROWS on the rows at least.
pub fn on_rows() -> Lowering {
    Lowering::of(rows(None), rows_graph(), rows_pins())
}

/// FRAMES on the frames.
pub fn on_frames() -> Lowering {
    Lowering::of(frames(), frames_graph(), frames_pins())
}

/// VIAS on the rows, v stated to keep one cut.
pub fn with_stated_vias() -> Lowering {
    Lowering::of(stated_vias(), vias(), vias_pins())
}

/// M1 and M2, each a diode of two fingers, x's and y's, the block
/// `requests` (the test's `_block`).
pub fn requests_block() -> Package {
    let diode = |name, net| Nmos {
        name,
        width_nm: 2000,
        length_nm: 1000,
        fingers: 2,
        pins: [net, net, "vss", "vss"],
    };
    block(
        "requests",
        PDK,
        &[diode("M1", "x"), diode("M2", "y")],
        &[],
        &[inout("x"), inout("y"), ground("vss")],
    )
}

/// M1 above M2 and vss's tap, M1's gap to M2 pinned at `gap` nm, at least
/// where None (the test's `_rows`).
pub fn rows(gap: Option<i64>) -> Placed {
    place(
        requests_block(),
        PDK,
        declarations_stated(
            vec![
                transistors("upper", &["M1"], None, "down"),
                transistors("lower", &["M2"], None, "up"),
                taps("vss", "vss"),
            ],
            vec![gap.map_or_else(|| least(0), exact), exact(0)],
        ),
    )
}

/// M1 and its tap in a frame left of M2 and its, the gap between the
/// frames at least (the test's `_frames`).
pub fn frames() -> Placed {
    place(
        requests_block(),
        PDK,
        frames_at_top(
            vec![
                frame(
                    "one",
                    vec![
                        transistors("left", &["M1"], None, "down"),
                        taps("lt", "vss"),
                    ],
                    &[],
                ),
                frame(
                    "two",
                    vec![
                        transistors("right", &["M2"], None, "down"),
                        taps("rt", "vss"),
                    ],
                    &[],
                ),
            ],
            vec![least(0)],
        ),
    )
}

/// M1 and M2, a matched pair from the moderate preset up, diodes of two
/// fingers each, in one row, above vss's tap, above M3, a diode of one
/// finger, the pair's gap to the tap at least (the test's `_matched`).
pub fn matched() -> Placed {
    let diode = |name, net, fingers| Nmos {
        name,
        width_nm: 2000,
        length_nm: 1000,
        fingers,
        pins: [net, net, "vss", "vss"],
    };
    let package = block(
        "matched",
        PDK,
        &[
            diode("M1", "a", 2),
            diode("M2", "b", 2),
            diode("M3", "x", 1),
        ],
        &[moderate_match(&["M1", "M2"])],
        &[inout("a"), inout("b"), inout("x"), ground("vss")],
    );
    place(
        package,
        PDK,
        declarations_stated(
            vec![
                transistors("pair", &["M1", "M2"], None, "down"),
                taps("vss", "vss"),
                transistors("lower", &["M3"], None, "up"),
            ],
            vec![least(0), exact(1000)],
        ),
    )
}

fn order(direction: Order, items: &[&str]) -> graph::SpatialOrder {
    graph::SpatialOrder {
        direction: direction.into(),
        items: items.iter().map(|&i| i.into()).collect(),
        ..Default::default()
    }
}

fn wide(layer: &str) -> graph::Width {
    graph::Width {
        name: "wide".into(),
        nets: vec!["x".into()],
        nm: 4000,
        layers: vec![layer.into()],
        ..Default::default()
    }
}

/// x's m2 track w, 4 um wide, between two pins beyond the rows, which an
/// order holds between the upper row and the lower (the test's `ROWS`).
pub fn rows_graph() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("w0", "w0", NativeArea::OFF),
            pin("w1", "w1", NativeArea::OFF),
        ],
        segments: vec![segment("w", "m2", "w0", "w1", Direction::RIGHT, 0, false)],
        orders: vec![order(
            Order::TOP_TO_BOTTOM,
            &["row.upper", "w", "row.lower"],
        )],
        widths: vec![wide("m2")],
        ..Default::default()
    }
}

/// `ROWS`' pins, of m2 (the test's `ROWS_PINS`), or of m1 where `m1` (its
/// `VIAS_PINS`).
fn track_pins(layer: &str) -> Vec<(&'static str, Shape)> {
    vec![
        ("w0", shape(layer, "x", -12000, -8000, -8000, 12000)),
        ("w1", shape(layer, "x", 8000, -8000, 12000, 12000)),
    ]
}

pub fn rows_pins() -> Vec<(&'static str, Shape)> {
    track_pins("m2")
}

pub fn vias_pins() -> Vec<(&'static str, Shape)> {
    track_pins("m1")
}

/// x's m2 column w, 4 um wide, between two pins below and above the
/// frames, which an order holds between the left frame's row and the
/// right's (the test's `FRAMES`), and its pins.
pub fn frames_graph() -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("w0", "w0", NativeArea::OFF),
            pin("w1", "w1", NativeArea::OFF),
        ],
        segments: vec![segment("w", "m2", "w0", "w1", Direction::UP, 0, false)],
        orders: vec![order(Order::LEFT_TO_RIGHT, &["row.left", "w", "row.right"])],
        widths: vec![wide("m2")],
        ..Default::default()
    }
}

pub fn frames_pins() -> Vec<(&'static str, Shape)> {
    vec![
        ("w0", shape("m2", "x", -8000, -12000, 20000, -8000)),
        ("w1", shape("m2", "x", -8000, 16000, 20000, 20000)),
    ]
}

/// `ROWS` with x's track from vias at its ends, its pins m1: v, which a
/// statement keeps one cut, and u, whose cuts the solve chooses, of the
/// stack `bottom` to `top`, the track on `top` (the test's `VIAS` and
/// `STACKED`).
fn track_of_vias(top: &str) -> graph::Graph {
    graph::Graph {
        nodes: vec![
            pin("w0", "w0", NativeArea::OFF),
            pin("w1", "w1", NativeArea::OFF),
            via("v", "m1", top, Some("w0"), None),
            via("u", "m1", top, Some("w1"), None),
        ],
        segments: vec![segment("w", top, "v", "u", Direction::RIGHT, 0, false)],
        orders: vec![order(
            Order::TOP_TO_BOTTOM,
            &["row.upper", "w", "row.lower"],
        )],
        widths: vec![wide(top)],
        ..Default::default()
    }
}

pub fn vias() -> graph::Graph {
    track_of_vias("m2")
}

pub fn stacked() -> graph::Graph {
    track_of_vias("m3")
}

/// The statement that `net`'s via `at` keeps one cut, for `why`
/// (statements.py's `single_cuts`).
pub fn single_cuts_at(net: &str, at: &str, why: &str) -> statements_rust_proto::ledare::Statement {
    statements_rust_proto::ledare::Statement {
        kind: Some(
            statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(Box::new(
                parameters_rust_proto::ledare::SingleCuts {
                    nets: vec![net.into()],
                    why: Some(why.into()),
                    at: vec![at.into()],
                    ..Default::default()
                },
            )),
        ),
        ..Default::default()
    }
}

/// Why v keeps one cut in the tests of the stated vias.
pub const STATED_VIAS: &str = "a test of the stated vias";

/// The rows, v stated to keep one cut (a test of the stated vias).
pub fn stated_vias() -> Placed {
    stated_vias_at(None, STATED_VIAS)
}

/// The rows, M1's gap to M2 at `gap` as `rows` places it, v stated to keep
/// one cut, for `why`.
pub fn stated_vias_at(gap: Option<i64>, why: &str) -> Placed {
    let mut placed = rows(gap);
    state(&mut placed, vec![single_cuts_at("x", "v", why)]);
    placed
}

/// A lowering's arguments as `lower` takes them (request_checks.py's
/// `Lowering`, as `on` makes it): the layout, the graph and its pins, the
/// rows' objects its objects.
pub struct Lowering {
    pub placed: Placed,
    pub graph: graph::Graph,
    pub pins: Vec<(&'static str, Shape)>,
}

impl Lowering {
    pub fn of(placed: Placed, graph: graph::Graph, pins: Vec<(&'static str, Shape)>) -> Self {
        Lowering {
            placed,
            graph,
            pins,
        }
    }

    /// Its first request (`lowered.request_of`).
    pub fn request(&self) -> lowering::Request {
        request(&self.placed, &self.graph, &self.pins, true)
    }

    /// The rows as the placement placed them.
    pub fn rows(&self) -> Rows {
        draw_lowering::placed_of(&self.placed.drawing)
            .unwrap_or_else(|failure| panic!("the rows: {}", failure.said()))
    }

    /// The rows placed again at `decision`'s gaps, as the drawing places
    /// them (`Snapshot.widened`).
    pub fn widened(&self, decision: &lowering::Decision) -> Rows {
        draw_lowering::place_again_of(
            &self.placed.drawing,
            &self.placed.inputs,
            &self.rows(),
            &decision.gaps,
            &decision.apart,
        )
        .unwrap_or_else(|failure| panic!("the rows placed again: {}", failure.said()))
    }

    /// The drawing request of `first`, `decision` and the rows `moved`, as
    /// the drawing builds it.
    pub fn drawing(
        &self,
        first: &lowering::Request,
        decision: &lowering::Decision,
        moved: &Rows,
    ) -> lowering::Drawing {
        draw_lowering::drawing_request_of(
            &self.placed.drawing,
            &self.placed.inputs,
            first,
            decision,
            moved,
        )
        .unwrap_or_else(|refusal| panic!("the drawing request: {}", refusal.failure.said()))
    }

    /// What `result`, a request's that drew, drew applied to the layout,
    /// on the rows `moved` where its decision placed them again, as the
    /// drawing applies what its lowering drew (draw_lowering's `applied`).
    pub fn apply(&mut self, result: &lowering::Result, moved: Option<Rows>) {
        draw_lowering::applied::applied(
            &mut self.placed.drawing,
            &self.placed.inputs,
            &result.encode_to_vec(),
            moved,
            &lowering_cases::choices(result),
        )
        .unwrap_or_else(|refusal| panic!("the drawing applied: {}", refusal.failure.said()));
    }

    /// `request`, a test's own first request, lowered on the layout by the
    /// drawing's own lowering (draw_lowering's `lowered_from`), as
    /// lowered.py's `lower` lowered a test's arguments, each request that
    /// it sends the lowering's program kept in `asked`; and what it drew
    /// applied, as the drawing applies it.
    pub fn lowered(&mut self, request: &lowering::Request, asked: &mut Asked) -> Lowered {
        let block = self.placed.inputs.package.top.clone();
        let diagram = blank_diagram(&block);
        let said = Said {
            block: &block,
            name: &block,
            path: diagram.as_os_str(),
            script: false,
        };
        let placed = &mut self.placed;
        let lowered = asked
            .sent_by(|| {
                draw_lowering::lowered_from(
                    &mut placed.drawing,
                    &placed.inputs,
                    request,
                    &Expanded::default(),
                    &said,
                    &[],
                )
            })
            .unwrap_or_else(|refusal| panic!("the drawing's lowering: {}", refusal.failure.said()));
        draw_lowering::applied::applied(
            &mut self.placed.drawing,
            &self.placed.inputs,
            &lowered.result,
            lowered.moved.clone(),
            &lowered.choices,
        )
        .unwrap_or_else(|refusal| panic!("the drawing applied: {}", refusal.failure.said()));
        lowered
    }
}

/// The decision of `request`, a first request that the solve's moving the
/// rows decides, asked in `asked`.
pub fn decision_of(asked: &mut Asked, request: &lowering::Request) -> lowering::Decision {
    let result = asked.ask(first(request.clone()));
    let Some(Given::Decision(decision)) = result.result else {
        panic!("a decision: {result:?}");
    };
    *decision
}

/// A first request's decision drawn both ways (request_checks.py's
/// `assert_drawn_by_the_decision`), each on a layout of its own: the test's
/// replay, the decision built again field by field (`rebuilt`), the rows
/// placed again at its gaps (`moved`), its drawing request as the drawing
/// builds it (`built`), sent through its message and back (`through`), and
/// what that drew (`drawn`), applied (`replayed`); and the drawing's own
/// lowering of the same first request (`lowered`), applied (`production`),
/// as lowered.py's `lower` lowered the test's arguments. The requests, in
/// the order that they were sent: the first request and the drawing
/// request of the replay, then those of the drawing's lowering.
pub struct BothWays {
    pub request: lowering::Request,
    pub decision: lowering::Decision,
    pub rebuilt: lowering::Decision,
    pub moved: Rows,
    pub built: lowering::Drawing,
    pub through: lowering::Drawing,
    pub drawn: lowering::Result,
    pub replayed: Lowering,
    pub lowered: Lowered,
    pub production: Lowering,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn both_ways(make: fn() -> Lowering) -> BothWays {
    let mut asked = Asked::default();
    let mut replayed = make();
    let request = replayed.request();
    let decision = decision_of(&mut asked, &request);
    let rebuilt = rebuilt_decision(&decision);
    let moved = replayed.widened(&rebuilt);
    let built = replayed.drawing(&request, &rebuilt, &moved);
    let through =
        lowering::Drawing::decode_from_slice(&built.encode_to_vec()).expect("the drawing read");
    let drawn = asked.ask(drawing(through.clone()));
    replayed.apply(&drawn, Some(moved.clone()));
    let mut production = make();
    let lowered = production.lowered(&request, &mut asked);
    BothWays {
        request,
        decision,
        rebuilt,
        moved,
        built,
        through,
        drawn,
        replayed,
        lowered,
        production,
        asked: asked.0,
    }
}

/// The matched pair's columns under equal coverage, a's x fixed over M1's
/// first gate and b's free across M2's, and x's m2 track, 4 um wide, which
/// an order holds between the pair's row and the tap's (the test's
/// `_equal`), on the matched rows.
pub fn equal() -> Lowering {
    let placed = matched();
    let pins = equal_pins(&placed);
    let graph = graph::Graph {
        nodes: pins
            .iter()
            .map(|(name, _)| pin(name, name, NativeArea::OFF))
            .collect(),
        segments: vec![
            segment("a", "m3", "pa", "qa", Direction::UP, 0, false),
            segment("b", "m3", "pb", "qb", Direction::UP, 0, false),
            segment("w", "m2", "w0", "w1", Direction::RIGHT, 0, false),
        ],
        orders: vec![order(Order::TOP_TO_BOTTOM, &["row.pair", "w", "row.vss"])],
        widths: vec![wide("m2")],
        same_metals: vec![graph::SameMetal {
            name: "off".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::EQUAL.into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    Lowering::of(placed, graph, pins)
}

/// The pins of `equal` on the matched rows `placed`: a's and b's ends
/// within the pair's row, and w's beyond the rows.
pub fn equal_pins(placed: &Placed) -> Vec<(&'static str, Shape)> {
    let pair = placed
        .row("pair")
        .envelope
        .into_option()
        .expect("the pair's envelope");
    let (below, above) = ((pair.y0, pair.y0 + 280), (pair.y1 - 300, pair.y1));
    vec![
        ("pa", shape("m3", "x", -2500, below.0, -2220, below.1)),
        ("qa", shape("m3", "x", -2500, above.0, -2220, above.1)),
        ("pb", shape("m3", "x", 0, below.0, 3000, below.1)),
        ("qb", shape("m3", "x", 0, above.0, 3000, above.1)),
        ("w0", shape("m2", "x", -12000, -8000, -8000, 16000)),
        ("w1", shape("m2", "x", 8000, -8000, 12000, 16000)),
    ]
}

/// `given`'s drawing request as its message, its first request, the
/// decision that this returns, and the rows placed at its gaps (the test's
/// `_drawing_message`).
pub struct Written {
    pub request: lowering::Request,
    pub drawing: lowering::Drawing,
}

pub fn written(given: &Lowering, asked: &mut Asked) -> Written {
    let request = given.request();
    let decision = decision_of(asked, &request);
    let moved = given.widened(&decision);
    let drawing = given.drawing(&request, &decision, &moved);
    Written { request, drawing }
}

/// A copy of `written`, edited.
pub fn edited(written: &lowering::Drawing, edit: fn(&mut lowering::Drawing)) -> lowering::Drawing {
    let mut message = written.clone();
    edit(&mut message);
    message
}

/// The first of the decision's choices whose options take two cuts.
fn two(m: &lowering::Drawing) -> usize {
    m.decision
        .choices
        .iter()
        .position(|c| c.options[0].ways.len() == 2)
        .expect("a choice whose options take two cuts")
}

/// The first request's rows and the drawing's, each edited by `edit`.
pub fn both(m: &mut lowering::Drawing, edit: fn(&mut placed_rust_proto::ledare::rows::Rows)) {
    let first = m
        .first
        .as_option_mut()
        .and_then(|f| f.placed.as_option_mut())
        .and_then(|p| p.native_rows.as_option_mut())
        .expect("the first request's rows");
    edit(first);
    edit(m.native_rows.as_option_mut().expect("the drawing's rows"));
}

fn decision(m: &mut lowering::Drawing) -> &mut lowering::Decision {
    m.decision.as_option_mut().expect("the decision")
}

/// A row whose limit steps once, to its first reach, named none.
fn stepped(r: &mut placed_rust_proto::ledare::rows::Rows) {
    let reach = r.reaches[0].clone();
    r.stepped.push(placed_rust_proto::ledare::rows::Stepped {
        row: "gone".into(),
        steps: vec![placed_rust_proto::ledare::rows::StepReach {
            limit: reach.most,
            reach: buffa::MessageField::some(reach),
            ..Default::default()
        }],
        ..Default::default()
    });
}

/// An edit of a drawing request's message, by its name, with what it
/// changes of what the lowering's messages read of each of its rows
/// (`lowering_cases::rows_read`): nothing, where it edits the decision.
pub type Edit = (&'static str, fn(&mut lowering::Drawing), fn(&mut RowsRead));

/// What an edit of a decision changes of the rows as read: nothing.
fn unread(_: &mut RowsRead) {}

/// What `stepped` changes of the rows as read: a stepped row gone, whose
/// limit steps once, to its first reach, at that reach's most.
fn stepped_read(r: &mut RowsRead) {
    let reach = r.reaches[0].clone();
    r.stepped.push(placed::Stepped {
        row: "gone".into(),
        steps: vec![placed::StepReach {
            limit: reach.most,
            reach,
            apart: Vec::new(),
        }],
    });
}

/// What `aligned_at_gone` changes of the rows as read: the rows that the
/// alignment names, gone one more of them, or gone alone where it names
/// none.
fn aligned_read(r: &mut RowsRead) {
    match &mut r.align {
        Some(placed::Align::Named(names)) => names.push("gone".into()),
        _ => r.align = Some(placed::Align::Named(vec!["gone".into()])),
    }
}

/// The rows' alignment at the rows named, one more of them, "gone", where no
/// frames stand (the test's `r.align.rows.rows.append("gone")`).
fn aligned_at_gone(r: &mut placed_rust_proto::ledare::rows::Rows) {
    use placed_rust_proto::ledare::rows::__buffa::oneof::align::Align as Aligned;
    let align = r.align.get_or_insert_default();
    match &mut align.align {
        Some(Aligned::Rows(named)) => named.rows.push("gone".into()),
        _ => {
            align.align = Some(Aligned::Rows(Box::new(
                placed_rust_proto::ledare::rows::align::Named {
                    rows: vec!["gone".into()],
                    ..Default::default()
                },
            )))
        }
    }
}

/// The edits of a drawing request's message that its records could hold
/// otherwise and that the lowering reads as they are, each by its name, in
/// the test's order.
pub fn edits() -> Vec<Edit> {
    vec![
        (
            "an option's cuts in another order",
            |m| {
                let k = two(m);
                let options = &mut decision(m).choices[k].options;
                let mut ways = options[0].ways.clone();
                ways.reverse();
                options.push(lowering::CutOption {
                    ways,
                    ..Default::default()
                });
            },
            unread,
        ),
        (
            "ways that differ at an option's cuts",
            |m| {
                let k = two(m);
                let ways = &mut decision(m).choices[k].options[0].ways;
                let other = if ways[0].way.as_known() == Some(lowering::cut_choice::Way::X) {
                    lowering::cut_choice::Way::Y
                } else {
                    lowering::cut_choice::Way::X
                };
                ways[1].way = other.into();
            },
            unread,
        ),
        (
            "a chosen option of no choice",
            |m| {
                decision(m).chosen.push(lowering::Chosen {
                    choice: "w".into(),
                    option: 7,
                    ..Default::default()
                });
            },
            unread,
        ),
        (
            "a pair of one via",
            |m| {
                let clusters = decision(m).clusters.get_or_insert_default();
                clusters.pairs.push(lowering::ClusterPair {
                    layer: "via9".into(),
                    vias: vec!["w".into()],
                    ..Default::default()
                });
            },
            unread,
        ),
        (
            "a via held apart from no holder's cuts",
            |m| {
                let clusters = decision(m).clusters.get_or_insert_default();
                clusters.before.push(lowering::HeldBefore {
                    via: "w".into(),
                    layer: "via9".into(),
                    ..Default::default()
                });
            },
            unread,
        ),
        (
            "no gap stated",
            |m| both(m, |r| r.stated.clear()),
            |r| r.stated.clear(),
        ),
        (
            "an object's row that names none",
            |m| both(m, |r| r.objects[0].row = "gone".into()),
            |r| r.objects[0] = "gone".into(),
        ),
        (
            "a step's row that names none",
            |m| both(m, stepped),
            stepped_read,
        ),
        (
            "a row's frame where no frames stand",
            |m| {
                both(m, |r| {
                    for row in &mut r.rows {
                        row.frame = "f".into();
                    }
                })
            },
            |r| {
                for frame in &mut r.frames {
                    *frame = "f".into();
                }
            },
        ),
        (
            "an alignment where no frames stand",
            |m| both(m, aligned_at_gone),
            aligned_read,
        ),
        (
            "a member twice in its choice",
            |m| {
                let members = &mut decision(m).choices[0].members;
                members.push(members[0].clone());
            },
            unread,
        ),
        (
            "a via of two choices",
            |m| {
                let member = decision(m).choices[0].members[0].clone();
                decision(m).choices[1].members.push(member);
            },
            unread,
        ),
        (
            "a choice of no member",
            |m| decision(m).choices[0].members.clear(),
            unread,
        ),
        (
            "a via of no choice",
            |m| decision(m).choices[0].members[0].via = "u".into(),
            unread,
        ),
    ]
}

/// The two edits through the first request too, which reads each, as the
/// drawing request reads neither.
pub fn first_edits() -> Vec<Edit> {
    vec![
        (
            "a step's row that names none",
            |m| both(m, stepped),
            stepped_read,
        ),
        (
            "no gap stated",
            |m| both(m, |r| r.stated.clear()),
            |r| r.stated.clear(),
        ),
    ]
}

/// `written`, its decision's first choice's member naming `member`, which
/// is no via of the graph.
pub fn misnamed(written: &lowering::Drawing, member: &str) -> lowering::Drawing {
    let mut message = written.clone();
    decision(&mut message).choices[0].members[0].via = member.into();
    message
}

/// The rows pinned where the track fits, at the first request's decided
/// gap: the first request of the rows at least, which decides
/// (`decided`); and that of the rows pinned so (`request`), which draws
/// (`drawn`), applied (`replayed`), beside the drawing's own lowering of it
/// (`lowered`), applied (`production`), as lowered.py's `lower` lowered it.
/// The requests, in the order that they were sent.
pub struct Left {
    pub decided: lowering::Result,
    pub request: lowering::Request,
    pub drawn: lowering::Result,
    pub replayed: Lowering,
    pub lowered: Lowered,
    pub production: Lowering,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn left_rows() -> Left {
    let mut asked = Asked::default();
    let decided = asked.ask(first(on_rows().request()));
    let Some(Given::Decision(decision)) = &decided.result else {
        panic!("a decision: {decided:?}");
    };
    let pinned = || Lowering::of(rows(Some(decision.gaps[0])), rows_graph(), rows_pins());
    let mut replayed = pinned();
    let request = replayed.request();
    let drawn = asked.ask(first(request.clone()));
    replayed.apply(&drawn, None);
    let mut production = pinned();
    let lowered = production.lowered(&request, &mut asked);
    Left {
        decided,
        request,
        drawn,
        replayed,
        lowered,
        production,
        asked: asked.0,
    }
}

/// An edit by its name, the message that it edited, what that drew, and
/// what the edit changes of the rows as read.
pub type EditDrawn = (
    &'static str,
    lowering::Drawing,
    lowering::Result,
    fn(&mut RowsRead),
);

/// STACKED's drawing request on the rows, its message edited by each of
/// `edits` and drawn, and its first request edited by each of
/// `first_edits` and sent: the drawing request as written, each edit by
/// its name with its message, what it drew and what it changes of the rows
/// as read, and each first request's result by its edit's name.
pub struct Taken {
    pub written: Written,
    pub drawn: Vec<EditDrawn>,
    pub through_first: Vec<(&'static str, lowering::Result)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn messages_taken() -> Taken {
    let mut asked = Asked::default();
    let written = written(
        &Lowering::of(rows(None), stacked(), vias_pins()),
        &mut asked,
    );
    let drawn = edits()
        .into_iter()
        .map(|(name, edit, carried)| {
            let message = edited(&written.drawing, edit);
            let result = asked.ask(drawing(message.clone()));
            (name, message, result, carried)
        })
        .collect();
    let through_first = first_edits()
        .into_iter()
        .map(|(name, edit, _)| {
            let request = edited(&written.drawing, edit)
                .first
                .into_option()
                .expect("its first request");
            (name, asked.ask(first(request)))
        })
        .collect();
    Taken {
        written,
        drawn,
        through_first,
        asked: asked.0,
    }
}

/// STACKED's drawing request on the rows, its decision's first choice's
/// member naming each of absent, w0 and w, which names no via of the graph,
/// drawn: the drawing request as written, and each member with what it
/// gave.
pub struct Misnamed {
    pub written: Written,
    pub refused: Vec<(&'static str, lowering::Result)>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn misnamed_drawn() -> Misnamed {
    let mut asked = Asked::default();
    let written = written(
        &Lowering::of(rows(None), stacked(), vias_pins()),
        &mut asked,
    );
    let refused = ["absent", "w0", "w"]
        .into_iter()
        .map(|member| {
            let result = asked.ask(drawing(misnamed(&written.drawing, member)));
            (member, result)
        })
        .collect();
    Misnamed {
        written,
        refused,
        asked: asked.0,
    }
}
