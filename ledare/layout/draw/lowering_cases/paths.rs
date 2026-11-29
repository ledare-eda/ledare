// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of requests_test.py's `PathsTest`, the program's paths on
//! readable constructions through its public messages alone: a drawing
//! request's message whose frames' alignment and rows' lists hold entries
//! of no row, which keep the drawn column; stated vias and a first request
//! that draws where the decision's gap is pinned; the frames' room for one
//! column between layerless row bounds; a matched band's crossings through
//! the drawing request; the completion's rule and its reverse on two tracks
//! of no rows; a conflict of the rows' offsets of a row named y, which no
//! room cures; and the room and the needed room of pinned rows, and none of
//! no rows. The requests, as `ProgramChecks.program` handed them to the
//! program and `lowered.result_of` too, in their order, were recorded by
//! the paths' recorder of step 17, which went with the gates; each test's
//! are those of its run here (`asked`).

use cell_rust_proto::ledare::Shape;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use graph_rust_proto::ledare::routing::spatial_order::Direction as Order;
use lowering_cases::request_testing::{pin, request_pin, segment};
use lowering_cases::{first, needed_room};
use lowering_rust_proto::ledare::lowering;
use placement_rust_proto::ledare::rows::Placed as Rows;

use crate::asked::Asked;
use crate::declared::{declarations_stated, least, taps, transistors};
use crate::requests::{
    Lowering, PDK, both, decision_of, drawing, equal, frames, frames_graph, frames_pins,
    requests_block, rows, rows_graph, rows_pins, stated_vias_at, vias, vias_pins,
};
use crate::room_of::shape;
use crate::{place, room_request};

/// The id of requests_test.py's `PathsTest`'s test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.requests_test.PathsTest.",
            $name
        )
    };
}

/// Why v keeps one cut in the stated vias' case.
pub const STATED_ROOM: &str = "exercise a stated room";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            id!("test_alignment_tail_and_inner_frame_entries_preserve_the_drawn_column"),
            alignment().asked,
        ),
        (
            id!("test_stated_vias_and_a_pinned_first_drawing"),
            stated_and_pinned().asked,
        ),
        (
            id!("test_frames_decide_the_room_for_one_column"),
            pair(&layerless_frames()).asked,
        ),
        (
            id!("test_a_matched_bands_crossings_survive_the_drawing_request"),
            pair(&equal()).asked,
        ),
        (
            id!("test_the_reversed_rule_reverses_a_readable_pair_of_tracks"),
            reversed().asked,
        ),
        (
            id!("test_a_row_offset_named_y_is_no_y_coordinate_to_the_room"),
            row_named_y().asked,
        ),
        (
            id!("test_the_needed_room_keeps_pinned_gaps_and_none_without_rows"),
            needed().asked,
        ),
    ]
}

/// A lowering's arguments decided and drawn by the program
/// (`ProgramChecks.decided`): the decision run, and what its drawing
/// request drew.
pub struct Pair {
    pub run: Decided,
    pub drawn: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn pair(given: &impl AsGiven) -> Pair {
    let mut asked = Asked::default();
    let run = decided(given, &mut asked);
    let drawn = asked.ask(drawing(run.drawing.clone()));
    Pair {
        run,
        drawn,
        asked: asked.0,
    }
}

/// An edit of a drawing request's message, by its name.
type MessageEdit = (&'static str, fn(&mut lowering::Drawing));

/// The frames' decision, and its drawing request's message edited by each
/// of `aligned_tail` and `inner_entry`, by name, its first request sent and
/// it drawn: the edit's name, the message, and what each gave.
pub struct Alignment {
    pub run: Decided,
    pub edited: Vec<(
        &'static str,
        lowering::Drawing,
        lowering::Result,
        lowering::Result,
    )>,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn alignment() -> Alignment {
    let mut asked = Asked::default();
    let run = decided(&layerless_frames(), &mut asked);
    let edits: [MessageEdit; 2] = [
        ("alignment tail", aligned_tail),
        ("inner entry", inner_entry),
    ];
    let edited = edits
        .into_iter()
        .map(|(name, edit)| {
            let message = edited(&run.drawing, edit);
            let at_first = asked.ask(first(
                message
                    .first
                    .clone()
                    .into_option()
                    .expect("its first request"),
            ));
            let drawn = asked.ask(drawing(message.clone()));
            (name, message, at_first, drawn)
        })
        .collect();
    Alignment {
        run,
        edited,
        asked: asked.0,
    }
}

/// The stated vias' decision, what its drawing request drew, and what the
/// first request drew of the rows pinned at its gap (`pinned`).
pub struct StatedAndPinned {
    pub run: Decided,
    pub drawn: lowering::Result,
    pub pinned: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn stated_and_pinned() -> StatedAndPinned {
    let mut asked = Asked::default();
    let given = Lowering::of(stated_vias_at(None, STATED_ROOM), vias(), vias_pins());
    let run = decided(&given, &mut asked);
    let drawn = asked.ask(drawing(run.drawing.clone()));
    let pinned = asked.ask(first(pinned_stated(run.decision.gaps[0]).request()));
    StatedAndPinned {
        run,
        drawn,
        pinned,
        asked: asked.0,
    }
}

/// What the first request drew of the two tracks under the completion's
/// rule and under its reverse, in that order.
pub struct Reversed {
    pub drawn: [(Rule, lowering::Result); 2],
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn reversed() -> Reversed {
    let mut asked = Asked::default();
    let drawn = [Rule::Rule, Rule::Reversed].map(|rule| (rule, asked.ask(first(tracks(rule)))));
    Reversed {
        drawn,
        asked: asked.0,
    }
}

/// A first request, what it gave, and what its room's request gave.
pub struct Roomed {
    pub request: lowering::Request,
    pub result: lowering::Result,
    pub room: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

/// `request` sent, and its failure's room asked, in `asked`.
fn roomed(request: lowering::Request, asked: &mut Asked) -> (lowering::Result, lowering::Result) {
    let result = asked.ask(first(request.clone()));
    let room = asked.ask(room_request(&request, &result));
    (result, room)
}

pub fn row_named_y() -> Roomed {
    let mut asked = Asked::default();
    let request = named_y();
    let (result, room) = roomed(request.clone(), &mut asked);
    Roomed {
        request,
        result,
        room,
        asked: asked.0,
    }
}

/// The pinned layerless rows' first request, what it gave and what its
/// room's request gave, what their needed room's request gave (`needed`),
/// and what that of no rows gave (`unrowed`).
pub struct Needed {
    pub request: lowering::Request,
    pub result: lowering::Result,
    pub room: lowering::Result,
    pub needed: lowering::Result,
    pub unrowed: lowering::Result,
    pub asked: Vec<lowering::LoweringRequest>,
}

pub fn needed() -> Needed {
    let mut asked = Asked::default();
    let request = pinned_layerless();
    let (result, room) = roomed(request.clone(), &mut asked);
    let needed = asked.ask(needed_room(request.clone()));
    let unrowed = asked.ask(needed_room(unrowed()));
    Needed {
        request,
        result,
        room,
        needed,
        unrowed,
        asked: asked.0,
    }
}

/// A lowering with its first request as the test gave it, its rows' objects
/// layerless where the test made them so.
pub struct Given {
    pub lowering: Lowering,
    pub request: lowering::Request,
}

/// `request` with every object of its own layerless
/// (`dataclasses.replace(o, layers=())`).
fn layerless(mut request: lowering::Request) -> lowering::Request {
    if let Some(objects) = request.objects.as_option_mut() {
        for object in &mut objects.objects {
            object.layers.clear();
        }
    }
    request
}

/// FRAMES on the frames, the rows' objects layerless bounds.
pub fn layerless_frames() -> Given {
    let lowering = Lowering::of(frames(), frames_graph(), frames_pins());
    let request = layerless(lowering.request());
    Given { lowering, request }
}

/// The track on the rows, M1's gap to M2 pinned at 0, the rows' objects
/// layerless bounds, which the lowering may not widen.
pub fn pinned_layerless() -> lowering::Request {
    let lowering = Lowering::of(rows(Some(0)), rows_graph(), rows_pins());
    let mut request = layerless(lowering.request());
    request.widen = false;
    request
}

/// The rows of `pinned_layerless`, as the placement placed them.
pub fn pinned_rows() -> Rows {
    Lowering::of(rows(Some(0)), rows_graph(), rows_pins()).rows()
}

/// The first request of `graph` at `pins` on a layout of no rows of the
/// requests block, nothing drawn, of `objects` where given, as the lowering's
/// cases of no rows build it (lowering_cases' `no_rows::request_on`).
fn unplaced(
    graph: graph::Graph,
    pins: Vec<placed_rust_proto::ledare::rows::Pin>,
    objects: Option<Vec<placed_rust_proto::ledare::rows::Object>>,
) -> lowering::Request {
    lowering_cases::no_rows::request_on(
        PDK,
        lowering_cases::no_rows::top(requests_block()),
        Vec::new(),
        Vec::new(),
        graph,
        pins,
        objects,
    )
}

/// ROWS' nodes and segments alone on a layout of no rows of the requests
/// block, at ROWS' pins, of no objects (the test's `bare`).
pub fn unrowed() -> lowering::Request {
    let graph = rows_graph();
    let track = graph::Graph {
        nodes: graph.nodes,
        segments: graph.segments,
        ..Default::default()
    };
    let pins = rows_pins()
        .into_iter()
        .map(|(name, s)| request_pin(name, s))
        .collect();
    unplaced(track, pins, None)
}

/// A lowering's arguments decided and drawn (request_checks.py's
/// `ProgramChecks.decided`): the first request, its decision, the rows
/// placed again at its gaps, and the drawing request.
pub struct Decided {
    pub request: lowering::Request,
    pub decision: lowering::Decision,
    pub moved: Rows,
    pub drawing: lowering::Drawing,
}

/// `given`'s first request sent in `asked`, its decision, the rows placed
/// again at its gaps, and its drawing request.
pub fn decided(given: &impl AsGiven, asked: &mut Asked) -> Decided {
    let (lowering, request) = given.as_given();
    let decision = decision_of(asked, &request);
    let moved = lowering.widened(&decision);
    let drawing = lowering.drawing(&request, &decision, &moved);
    Decided {
        request,
        decision,
        moved,
        drawing,
    }
}

/// A lowering and the first request that a test gives it.
pub trait AsGiven {
    fn as_given(&self) -> (&Lowering, lowering::Request);
}

impl AsGiven for Lowering {
    fn as_given(&self) -> (&Lowering, lowering::Request) {
        (self, self.request())
    }
}

impl AsGiven for Given {
    fn as_given(&self) -> (&Lowering, lowering::Request) {
        (&self.lowering, self.request.clone())
    }
}

/// A copy of `written`, edited.
pub fn edited(written: &lowering::Drawing, edit: fn(&mut lowering::Drawing)) -> lowering::Drawing {
    let mut message = written.clone();
    edit(&mut message);
    message
}

/// Both rows' alignment entries after the frames: lt, rt and a row of none.
pub fn aligned_tail(m: &mut lowering::Drawing) {
    both(m, |r| {
        use placed_rust_proto::ledare::rows::__buffa::oneof::align::Align as Aligned;
        r.align = buffa::MessageField::some(placed_rust_proto::ledare::rows::Align {
            align: Some(Aligned::Rows(Box::new(
                placed_rust_proto::ledare::rows::align::Named {
                    rows: vec!["lt".into(), "rt".into(), "gone".into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    });
}

/// Both rows' first frame's row list with a row of none among its entries.
pub fn inner_entry(m: &mut lowering::Drawing) {
    both(m, |r| r.frames[0].rows.insert(1, "gone".into()));
}

/// The rows pinned at `gap`, v stated to keep one cut, VIAS at its pins.
pub fn pinned_stated(gap: i64) -> Lowering {
    Lowering::of(stated_vias_at(Some(gap), STATED_ROOM), vias(), vias_pins())
}

/// The completion's rule, or its reverse.
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    Rule,
    Reversed,
}

/// Two horizontal m2 tracks of x and y with the same x windows, on a layout
/// of no rows of the requests block, of no objects, the completion's `rule`.
pub fn tracks(rule: Rule) -> lowering::Request {
    let off = NativeArea::OFF;
    let graph = graph::Graph {
        nodes: ["a0", "a1", "b0", "b1"]
            .into_iter()
            .map(|n| pin(n, n, off))
            .collect(),
        segments: vec![
            segment("a", "m2", "a0", "a1", Direction::RIGHT, 0, false),
            segment("b", "m2", "b0", "b1", Direction::RIGHT, 0, false),
        ],
        ..Default::default()
    };
    let mut pins: Vec<placed_rust_proto::ledare::rows::Pin> = Vec::new();
    for (wire, net) in [("a", "x"), ("b", "y")] {
        for (end, x) in [(0, 0), (1, 2000)] {
            let at: Shape = shape("m2", net, x, 0, x + 280, 4000);
            pins.push(request_pin(&format!("{wire}{end}"), at));
        }
    }
    let mut request = unplaced(graph, pins, Some(Vec::new()));
    request.completion = match rule {
        Rule::Rule => lowering::request::Completion::RULE,
        Rule::Reversed => lowering::request::Completion::REVERSED,
    }
    .into();
    request
}

/// ROWS on M1's row y above M2's, lower, and vss's tap, every gap free, an
/// order standing the lower row's bound above y's, which the rows' order
/// rules out, a conflict of the rows' offsets alone.
pub fn named_y() -> lowering::Request {
    let placed = place(
        requests_block(),
        PDK,
        declarations_stated(
            vec![
                transistors("y", &["M1"], None, "down"),
                transistors("lower", &["M2"], None, "up"),
                taps("vss", "vss"),
            ],
            vec![least(0), least(0)],
        ),
    );
    let mut graph = rows_graph();
    graph.orders = vec![graph::SpatialOrder {
        direction: Order::TOP_TO_BOTTOM.into(),
        items: vec!["row.lower".into(), "row.y".into()],
        name: "crossed".into(),
        ..Default::default()
    }];
    Lowering::of(placed, graph, rows_pins()).request()
}
