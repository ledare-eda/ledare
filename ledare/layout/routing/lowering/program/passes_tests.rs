// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the passes' program entries and returned boundary data.
//! Small requests explain geometry, refusal precedence and room behavior
//! beside their assertions; the trace is not an oracle for the reasoned
//! tests in `program_boundaries`.

use buffa::Message;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;
use trace_rust_proto::ledare::routing as trace;
use work::{Limit, Limited, Spent};

#[path = "../testing/request_testing.rs"]
pub(super) mod request_testing;

use request_testing::graph::segment::Direction::{RIGHT, UP};
use request_testing::{junction, object, rect, request, rich, segment};

use super::*;
use constraints::LENGTHS_K;

/// How an entry's outcome reads: its result's kind, or its failure,
/// readable and as its message's bytes in hex.
fn outcome(found: Result<Lowered, Stopped>) -> (String, String) {
    let failure = match found {
        Ok(Lowered::NoRoom) => return ("no_room".into(), String::new()),
        Ok(Lowered::Drawn(_)) => return ("drawn".into(), String::new()),
        Ok(Lowered::Decision(_)) => return ("decision".into(), String::new()),
        Ok(Lowered::Room(_)) => return ("room".into(), String::new()),
        Err(Stopped::Failed(failure)) => failure,
    };
    let readable = match failure.as_ref() {
        Failure::Refused { kind, text } => format!(
            "refused {}: {text}",
            match kind {
                RefusedKind::Request => "REQUEST",
                RefusedKind::Geometry => "GEOMETRY",
                RefusedKind::Fault => "FAULT",
            }
        ),
        Failure::Invalid { kind, text } => format!(
            "invalid {}: {text}",
            match kind {
                InvalidKind::CellError => "CELL_ERROR",
                InvalidKind::TechError => "TECH_ERROR",
            }
        ),
        Failure::Constraint(_) => "conflict".into(),
        _ => "another failure".into(),
    };
    let bytes = messages::failure_message(&failure)
        .expect("a failure that its message holds")
        .encode_to_vec();
    let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    (readable, hex)
}

/// Limits of 20 units a level, 5,000 conflicts a search and 30 a metric, none a
/// build's, so that a metric held to a build's limits shows.
const RAISED: Limits = Limits {
    work: 20.0,
    conflicts: 5_000,
    budget: 30.0,
    workers: 1,
    ..Limits::DEFAULT
};

/// The limits of each metric that `events` built, as its `model` event
/// holds them (traces.rs's `model`), in turn.
fn models_held(events: &[trace::Event]) -> Vec<Limits> {
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
    events
        .iter()
        .filter_map(|e| match &e.kind {
            Some(Kind::Model(model)) => {
                let held = model.limits.as_option().expect("a model's limits");
                Some(Limits {
                    work: f64::from_bits(held.work),
                    conflicts: held.conflicts,
                    budget: f64::from_bits(held.budget),
                    workers: if held.workers > 0 { held.workers } else { 1 },
                    narrow: f64::from_bits(held.narrow),
                })
            }
            _ => None,
        })
        .collect()
}

fn graph(m: &mut lowering::Request) -> &mut request_testing::graph::Graph {
    m.graph.get_or_insert_default()
}

fn native(m: &mut lowering::Request) -> &mut placed::Rows {
    m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default()
}

/// A gap of the rows' message, pinned at `nm` or at least it.
fn gap(nm: i64, free: bool) -> placed::Gap {
    use placed::__buffa::oneof::gap::Gap;
    placed::Gap {
        gap: Some(if free { Gap::AtLeast(nm) } else { Gap::Nm(nm) }),
        ..Default::default()
    }
}

#[test]
fn the_reviews_frames_past_64_bits_are_refused() {
    // Frames side by side: the left frame's shape as far right as 64 bits
    // reach, and the right frame's, of no row, its edges past 64 bits
    // where its row stands, each refused where the rules would take the
    // value, as the request's failure (decisions/routing.md, "The
    // lowering's requests and its results, ...").
    let why = "frames left and right: their shapes apart by the rules between them";
    let most = i128::from(i64::MAX);
    let mut across = request_testing::frames_rows();
    for at in [&mut across.frames[0].shapes[0], &mut across.shapes[0]] {
        at.rect = buffa::MessageField::some(rect(i64::MAX - 200, 0, i64::MAX - 100, 100));
    }
    let mut edge = request_testing::frames_rows();
    let envelope = rect(1000, i64::MAX - 1002, 1100, i64::MAX - 902);
    edge.rows[1].offset = i64::MAX - 1002;
    edge.rows[1].envelope = buffa::MessageField::some(envelope.clone());
    edge.frames[1].envelope = buffa::MessageField::some(envelope.clone());
    edge.frames[1].extent = buffa::MessageField::some(envelope);
    edge.owners.truncate(1);
    let at = |above: i64| {
        buffa::MessageField::some(placed::Edge {
            row: "right".into(),
            above,
            ..Default::default()
        })
    };
    edge.edges.push(placed::Edges {
        shape: 1,
        bottom: at(2000),
        top: at(2100),
        ..Default::default()
    });
    for (rows, said) in [
        (
            across,
            format!(
                "{why}: {} nm across, as far as the rules between their shapes reach, past the \
                 64 bits in which the rules take a distance",
                most + 40
            ),
        ),
        (
            edge,
            format!(
                "{why}: frame right's shape 0, on m1, has an edge at {} nm where the rows stand, \
                 past the 64 bits in which the rules take a coordinate",
                most - 1002 + 2000
            ),
        ),
    ] {
        let converted = request(&request_testing::frames_request(rows));
        let mut events: Vec<trace::Event> = Vec::new();
        let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, format!("refused REQUEST: {said}"));
    }
}

#[test]
fn a_lone_frame_is_refused_where_the_solve_would_move_its_rows() {
    // The frames' rows in frame left alone, row left above row right, their
    // gap's least 0. The single-cut pass of a first request, and of the
    // request whose room is asked for, frees row left (every row but the
    // first frame's bottom one) and optimizes the rows' span, whose width
    // would be the frame's offset across, which stays where it stands and
    // which only a relation between two frames names: each entry is refused
    // where its pass optimizes the span (row_places.rs's `span_held`, from
    // assembly.rs's `decide`), as the request's failure, where the metric
    // panicked on the term. Frame left alone with its one row draws: no row
    // of it moves, so no span is optimized, which a refusal of every lone
    // frame, in the decoding or where the rows are read, would refuse. (A
    // room of a lone frame, which builds the span but never optimizes it,
    // is `rooms`' `a_lone_frames_room_is_its_stacks`.)
    let said = "refused REQUEST: frame left is the only frame, where frames side by side are \
                two or more; one frame's rows are given with no frames";
    let mut lone = request_testing::frames_rows();
    lone.rows[1].frame = "left".into();
    lone.frames.truncate(1);
    lone.frames[0].rows = vec!["left".into(), "right".into()];
    lone.frame_gaps.clear();
    lone.least.push(0);
    let converted = request(&request_testing::frames_request(lone));
    let mut events: Vec<trace::Event> = Vec::new();
    let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
    assert_eq!(readable, said);
    let (readable, _) = outcome(needed_room(&converted, Limits::DEFAULT, &mut events));
    assert_eq!(readable, said);
    let mut alone = request_testing::frames_rows();
    alone.rows.truncate(1);
    alone.frames.truncate(1);
    alone.owners.truncate(1);
    alone.shapes.truncate(1);
    alone.frame_gaps.clear();
    let converted = request(&request_testing::frames_request(alone));
    let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
    assert_eq!(readable, "drawn");
}

#[test]
fn rows_or_frames_of_one_name_are_refused_where_the_solve_would_move_them() {
    // The requests that met the metric's term of no variable: two rows both
    // named same, of no frame, one above the other, their gap's least 0;
    // and the frames side by side both named left, each of its own row,
    // tagged left. The single-cut pass of a first request, and of the
    // request whose room is asked for, moves each row by its offset's
    // variable, $row.<name>, and each frame across by $frame.<name>: two of
    // one name are one variable, the gap between them a relation of it to
    // itself, so the span named a variable that no relation made. Each is
    // refused where the rows are read for the solve (row_places.rs's
    // `free_rows`), naming the name, the request's failure.
    let mut rows = request_testing::frames_rows();
    rows.frames.clear();
    rows.frame_gaps.clear();
    rows.align = buffa::MessageField::none();
    rows.owners.clear();
    rows.shapes.clear();
    for r in &mut rows.rows {
        r.name = "same".into();
        r.frame.clear();
    }
    rows.least.push(0);
    let mut frames = request_testing::frames_rows();
    frames.frames[1].name = "left".into();
    frames.rows[1].frame = "left".into();
    frames.least.push(0);
    for (given, said) in [
        (
            rows,
            "refused REQUEST: row same comes twice, where the solve moves each row by its name",
        ),
        (
            frames,
            "refused REQUEST: frame left comes twice, where the solve moves each frame across \
             by its name",
        ),
    ] {
        let converted = request(&request_testing::frames_request(given));
        let mut events: Vec<trace::Event> = Vec::new();
        let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, said);
        let (readable, _) = outcome(needed_room(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, said);
    }
}

/// The frames side by side of `request_testing::frames_rows`, aligned at
/// their tops, their gap free, with a third row: frame left holds row
/// left, y 0 to 100, and row low, y -200 to -100, 100 nm below it; frame
/// right holds row right, y 0 to 100, 900 nm right of left. `order` is the
/// rows' order top to bottom, by name; the one gap that `Rows::adjacent`
/// pairs, where left and low are neighbours, has a least of 200, the two
/// rows' offsets apart as placed, and none where another row stands
/// between them.
fn left_low_right(order: [&str; 3]) -> placed::Rows {
    let mut rows = request_testing::frames_rows();
    let envelope = rect(0, -200, 100, -100);
    let low = request_testing::shape("m1", "low", envelope.clone());
    rows.rows.push(placed::Row {
        name: "low".into(),
        frame: "left".into(),
        offset: -200,
        envelope: buffa::MessageField::some(envelope),
        ..Default::default()
    });
    let left = &mut rows.frames[0];
    left.rows.push("low".into());
    left.envelope = buffa::MessageField::some(rect(0, -200, 100, 100));
    left.extent = left.envelope.clone();
    left.shapes.push(low.clone());
    rows.owners.push(placed::Owner {
        shape: i32::try_from(rows.shapes.len()).expect("a few shapes"),
        row: "low".into(),
        ..Default::default()
    });
    rows.shapes.push(low);
    rows.rows = order
        .iter()
        .map(|n| {
            let row = rows.rows.iter().find(|r| r.name == *n);
            row.expect("a row of the three").clone()
        })
        .collect();
    let together = order.windows(2).any(|p| p == ["left", "low"]);
    rows.least = if together { vec![200] } else { Vec::new() };
    rows
}

/// The drawing request of `m` that draws its rows where they stand: its
/// decision decides nothing, and its rows are its first request's, so that
/// its pass moves no row.
fn drawn_where_they_stand(m: lowering::Request) -> Result<Lowered, Stopped> {
    let message = lowering::Drawing {
        native_rows: m.placed.native_rows.clone(),
        shapes: m.placed.shapes.clone(),
        extent: m.placed.extent.clone(),
        decision: buffa::MessageField::some(lowering::Decision {
            clusters: buffa::MessageField::some(lowering::Clusters::default()),
            discovery: buffa::MessageField::some(lowering::Discovery::default()),
            work: buffa::MessageField::some(lowering::Work::default()),
            levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
            bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
            ..Default::default()
        }),
        first: buffa::MessageField::some(m),
        ..Default::default()
    };
    let asked = messages::drawing_of_message(&pointed(message)).expect("a drawing request");
    drawing(&asked, Limits::DEFAULT, &mut traces::Untraced)
}

/// `given`, a drawing request whose decision a test writes, with the point
/// that a first request's decision carries (`Decision.point`), which no
/// test writes by hand: a decide pass's on the drawing's rows as they
/// stand, each choice at its chosen option, the decision's orders stated
/// and its bounds and sides held, whose point holds every row of the draw
/// pass's model, as that model holds no more; or, where nothing is open
/// there, as where the decision has no choice, the point of the pass's
/// constraints as built (`build_only`), solved, which are every row of a
/// request that has no choice, access or side. Where that pass fails, as
/// on a request that the drawing refuses, `given` as it is.
fn pointed(given: lowering::Drawing) -> lowering::Drawing {
    let Some(point) = point_of(&given) else {
        return given;
    };
    let mut given = given;
    given.decision.get_or_insert_default().point = point
        .into_iter()
        .map(|(variable, value)| lowering::Coordinate {
            variable,
            value,
            ..Default::default()
        })
        .collect();
    given
}

/// The point that `pointed` gives `given`, None where its pass fails.
fn point_of(given: &lowering::Drawing) -> Option<Vec<(String, i64)>> {
    let request = messages::drawing_of_message(given).ok()?;
    let (first, decision) = (&request.first, &request.decision);
    let mut placed = first.clone();
    placed.placed.native_rows = Some(request.native_rows.clone());
    placed.placed.shapes = request.shapes.clone();
    placed.placed.extent = request.extent;
    let tech = rules(first).ok()?;
    let objects = first.objects.clone().unwrap_or_default();
    let (mut graph, _) = open_orders::stated_orders(first, &first.graph, &objects);
    graph.orders.extend(decision.orders.iter().cloned());
    let rows = first.placed.native_rows.as_ref()?;
    let (pins, objects) = row_places::moved_again(
        rows,
        &request.native_rows,
        (&decision.row_offsets, &decision.frame_offsets),
        &first.pins,
        &objects,
        &first.circuit.name,
    )
    .ok()?;
    let alike = least_gaps::stated_alike(Some(rows), &first.stated).ok()?;
    let mut choices: Vec<CutChoice> = Vec::new();
    for c in &decision.choices {
        let c = CutChoice::every_way(c);
        let k = usize::try_from(*decision.chosen.get(c.name.as_str())?).ok()?;
        choices.push(CutChoice {
            options: vec![c.options.get(k)?.clone()],
            ..c
        });
    }
    let mut how = How {
        clustered: Some(&decision.clusters),
        crossings: Some(&decision.crossings),
        choices: &choices,
        alike: &alike,
        ruled_out: Some(ruled_out(&decision.discovery.passes)),
        single_cuts: Some(&decision.stated),
        bounds: Some(&decision.bounds),
        sides: &decision.sides,
        ..How::default()
    };
    let mut events = traces::Untraced;
    let recorder = Recorder::limited(metric::Native, Limits::DEFAULT, &mut events);
    let lowering = |how: &How<'_>| {
        lowered(
            &placed,
            &graph,
            &pins,
            Some(&objects),
            how,
            &tech,
            &recorder,
        )
    };
    // A pass with no choice and nothing open draws, which a proof may
    // refuse: its constraints as built are its rows.
    let built = choices.is_empty();
    how.build_only = built;
    match lowering(&how).ok()? {
        assembly::Lowered::Decided(decided) => {
            Some(decided.point.iter().map(|(n, v)| (n.clone(), *v)).collect())
        }
        assembly::Lowered::Built(mut built) => {
            // A decide pass where nothing is open draws its own point by the
            // lengths' level, the cell's box among its coordinates.
            let solved = built.constraints.solve_lengths().ok()?;
            let own = &built.constraints.auxiliary;
            Some(
                solved
                    .into_iter()
                    .filter(|(n, _)| n != "$zero" && !metric::binary(n) && !own.contains(n))
                    .map(|(n, v)| (n, i64::try_from(v).expect("a solve's value")))
                    .collect(),
            )
        }
        _ => None,
    }
}

/// Offsets by name, sorted.
type ByName = Vec<(String, i64)>;

/// A decision's gaps, rows' offsets and frames' offsets, the offsets by
/// name, sorted.
fn decided(found: Result<Lowered, Stopped>) -> (Vec<i64>, ByName, ByName) {
    let Ok(Lowered::Decision(decision)) = found else {
        panic!("a decision: {found:?}");
    };
    let sorted = |offsets: &exact::Ordered<String, i64>| {
        let mut each: Vec<(String, i64)> = offsets.iter().map(|(n, v)| (n.clone(), *v)).collect();
        each.sort();
        each
    };
    (
        decision.gaps.clone(),
        sorted(&decision.row_offsets),
        sorted(&decision.frame_offsets),
    )
}

#[test]
fn a_frame_whose_rows_stand_apart_is_refused_where_the_solve_would_move_them() {
    // Rows left, right and low, top to bottom: frame left's rows, left and
    // low, stand apart, right of frame right between them. The solve moves
    // each frame's rows as a stack, its span from left to low, the first
    // frame's bottom row, which stays; but the gaps pair only neighbours of
    // one frame (`Rows::adjacent`), none here, so no gap ties left to low:
    // left, held level with right by the alignment, would fall with it as
    // far as the solve's box, and a room's solve couldn't place low. The
    // first request's single-cut pass, and that of the request whose room
    // is asked for, refuse the rows where they read them for a solve that
    // moves them (row_places.rs's `free_rows`), naming the frame, its two
    // rows apart and the row between, the request's failure.
    let said = "refused REQUEST: frame left's rows left and low stand apart, row right of frame \
                right between them, where the solve moves each frame's rows as a stack, whose \
                gaps pair neighbours of one frame";
    let apart = request_testing::frames_request(left_low_right(["left", "right", "low"]));
    let converted = request(&apart);
    let mut events: Vec<trace::Event> = Vec::new();
    let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
    assert_eq!(readable, said);
    let (readable, _) = outcome(needed_room(&converted, Limits::DEFAULT, &mut events));
    assert_eq!(readable, said);
    // The same rows drawn where they stand: a pass that moves no row reads
    // each frame's rows where they are, and draws them; a refusal in the
    // decoding, or wherever the rows are read, would refuse it.
    let (readable, _) = outcome(drawn_where_they_stand(apart));
    assert_eq!(readable, "drawn");
    // Frame left's rows together, left above low, and frame right's row
    // above them, though right is the later frame: the lowering reads each
    // frame's rows by the rows' frames, whatever the frames' order, so the
    // two orders are the same rows, gaps and frames, and decide alike. A
    // check that each frame's rows come in the frames' order would refuse
    // the second; one that refused neighbours of two frames, as where no
    // frames stand, would refuse both.
    let together = |order: [&str; 3]| {
        let converted = request(&request_testing::frames_request(left_low_right(order)));
        decided(first(&converted, Limits::DEFAULT, &mut traces::Untraced))
    };
    assert_eq!(
        together(["right", "left", "low"]),
        together(["left", "low", "right"])
    );
}

/// `left_low_right`'s rows in the frames' order, aligned at their tops,
/// frame left's rows listed as `listed`, and a wire on m1 from pin p,
/// 200 nm square at x 500 and y -200, between the frames, to the cell's
/// edge at `side`, so that the cell's edge there holds each frame's shapes
/// within it (graph_rows.rs's `frames_edge`): at the top or the bottom
/// from the frame's top or bottom row by its list, at the left or the
/// right from the frame's offset across.
fn listed_with_an_edge(
    listed: &[&str],
    side: request_testing::graph::boundary::Side,
) -> lowering::Request {
    use request_testing::graph::boundary::Side;
    use request_testing::graph::segment::Direction::{DOWN, LEFT};
    let mut rows = left_low_right(["left", "low", "right"]);
    rows.frames[0].rows = listed.iter().map(|n| n.to_string()).collect();
    let mut m = request_testing::frames_request(rows);
    m.circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default()
        .body = Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
        circuit_rust_proto::ledare::Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        },
    )));
    m.placed.get_or_insert_default().extent = buffa::MessageField::some(rect(0, -200, 1100, 100));
    m.pins.push(request_testing::request_pin(
        "p",
        request_testing::shape("m1", "x", rect(500, -200, 700, 0)),
    ));
    let g = m.graph.get_or_insert_default();
    g.nodes.extend([
        request_testing::pin("p", "p", request_testing::graph::pin::NativeArea::OFF),
        request_testing::boundary("e", "m1", side),
    ]);
    let way = match side {
        Side::TOP => UP,
        Side::BOTTOM => DOWN,
        Side::LEFT => LEFT,
        _ => RIGHT,
    };
    g.segments.push(segment("w", "m1", "p", "e", way, 0, false));
    m
}

#[test]
fn a_frames_list_that_begins_or_ends_with_another_row_is_refused_where_the_solve_can_move_them_apart()
 {
    // Frame left's rows are left, then low, top to bottom (`Row.frame`),
    // and its list names them so (`Frame.rows`); the cell's top edge holds
    // the frame's shapes from the first row of its list and its bottom
    // edge from the last. Wherever the solve moves the rows, it pins low,
    // the first frame's bottom row, and holds left and right, the frames'
    // top rows, level, as they are aligned at their tops. A list that
    // begins with low gives the top edge a row that stays while left rises
    // with its gap, and one that ends with right the bottom edge a row that
    // rises with left while low stays: each refused (graph_rows.rs's
    // `listed_end`), naming the frame, the row listed and the frame's own,
    // the request's failure. A check of the listed row's frame alone would
    // take low; one of the first row alone would take the last.
    use request_testing::graph::boundary::Side::{BOTTOM, TOP};
    let top = "refused REQUEST: frame left's rows begin with low, where the first row in frame \
               left is left: the cell's top edge moves with each frame's top row as the solve \
               moves the rows";
    let bottom = "refused REQUEST: frame left's rows end with right, where the last row in frame \
                  left is low: the cell's bottom edge moves with each frame's bottom row as the \
                  solve moves the rows";
    let mut events: Vec<trace::Event> = Vec::new();
    for (listed, side, said) in [
        (&["low", "left"][..], TOP, top),
        (&["left", "right"][..], BOTTOM, bottom),
    ] {
        let converted = request(&listed_with_an_edge(listed, side));
        let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, said, "{listed:?}");
        let (readable, _) = outcome(needed_room(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, said, "{listed:?}");
    }
    // Taken where the listed row moves as the frame's own wherever the
    // solve moves them: a list that begins with right, which the alignment
    // holds level with left, holds the top edge where left would, so the
    // first request decides, and the needed room is found, as with the
    // list left, low. And where the list's first or last row is read by no
    // edge that the solve moves the rows under: the list that begins with
    // low drawn where the rows stand, its edge held where the frame's
    // shapes stand whichever row it reads; and right in the middle of the
    // list, which nothing reads. A list that ends with right under a top
    // edge alone is refused all the same, as the decide pass's cell's box
    // has a bottom edge, which moves with each frame's bottom row
    // (graph_rows.rs's `edges`). A check of whether either row is pinned,
    // as the alignment ties nothing, would refuse right first; a check of
    // the whole list would refuse the last.
    let lowered = |listed: &[&str]| {
        let converted = request(&listed_with_an_edge(listed, TOP));
        let decided = decided(first(&converted, Limits::DEFAULT, &mut traces::Untraced));
        let room = match needed_room(&converted, Limits::DEFAULT, &mut traces::Untraced) {
            Ok(Lowered::Room(room)) => *room,
            found => panic!("a room: {found:?}"),
        };
        (decided, room)
    };
    assert_eq!(lowered(&["right", "low"]), lowered(&["left", "low"]));
    let (readable, _) = outcome(drawn_where_they_stand(listed_with_an_edge(
        &["low", "left"],
        TOP,
    )));
    assert_eq!(readable, "drawn");
    for (listed, said) in [
        (&["left", "right"][..], bottom),
        (&["left", "right", "low"][..], "decision"),
    ] {
        let converted = request(&listed_with_an_edge(listed, TOP));
        let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
        assert_eq!(readable, said, "{listed:?}");
    }
}

#[test]
fn a_frames_list_that_begins_with_a_row_that_stays_would_leave_its_shapes_past_the_edge() {
    // `listed_with_an_edge`'s top edge, the gap between left and low free,
    // with an n-well that row left owns from its bottom up to y 1000, the
    // top of frame left's shapes, and two fixed m1 objects, each kept from
    // the other's m1 by m1's 140 nm space on sky130A: floor, y 500 to 600,
    // which row left's bound stands above, so left rises to at least
    // 600 + 140 = 740 and its n-well's top to 1740; and ceiling, y 1800 to
    // 1940, above the edge's wire end, so the edge stands at most 1800 -
    // 140 = 1660. Read from left, the frame's top row, the edge holds the
    // n-well within it, at least 1740: no gaps let both hold, a conflict.
    // Read from low, pinned where it stands, the edge holds the frame's
    // shapes only as placed, at least 1000, and the solve would decide
    // left at 740 with its n-well 80 nm past the cell's edge; refused.
    use request_testing::graph::boundary::Side::TOP;
    use request_testing::graph::spatial_order::Direction::TOP_TO_BOTTOM;
    let fenced = |listed: &[&str]| {
        let mut m = listed_with_an_edge(listed, TOP);
        let well = request_testing::shape("nwell", "", rect(0, 0, 100, 1000));
        let native = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        native.stated = vec![gap(0, true)];
        let left = &mut native.frames[0];
        left.extent = buffa::MessageField::some(rect(0, -200, 100, 1000));
        left.shapes.push(well.clone());
        native.owners.push(placed::Owner {
            shape: i32::try_from(native.shapes.len()).expect("a few shapes"),
            row: "left".into(),
            ..Default::default()
        });
        native.shapes.push(well);
        let bound = placed::Object {
            name: "row.left".into(),
            rect: buffa::MessageField::some(rect(0, 0, 100, 100)),
            layers: vec!["m1".into()],
            row: "left".into(),
            role: buffa::EnumValue::from(placed::object::Role::BOUND),
            ..Default::default()
        };
        native.objects.push(bound.clone());
        m.placed.get_or_insert_default().extent =
            buffa::MessageField::some(rect(0, -200, 1100, 1000));
        let fixed = |name: &str, at: cell_rust_proto::ledare::Rect| placed::Object {
            name: name.into(),
            rect: buffa::MessageField::some(at),
            layers: vec!["m1".into()],
            ..Default::default()
        };
        m.objects.get_or_insert_default().objects = vec![
            fixed("ceiling", rect(0, 1800, 1100, 1940)),
            bound,
            fixed("floor", rect(0, 500, 100, 600)),
        ];
        let g = m.graph.get_or_insert_default();
        for items in [["ceiling", "e"], ["row.left", "floor"]] {
            g.orders.push(request_testing::graph::SpatialOrder {
                direction: buffa::EnumValue::from(TOP_TO_BOTTOM),
                items: items.iter().map(|n| n.to_string()).collect(),
                ..Default::default()
            });
        }
        request(&m)
    };
    let mut events: Vec<trace::Event> = Vec::new();
    let (readable, _) = outcome(first(
        &fenced(&["left", "low"]),
        Limits::DEFAULT,
        &mut events,
    ));
    assert_eq!(readable, "conflict");
    let (readable, _) = outcome(first(
        &fenced(&["low", "left"]),
        Limits::DEFAULT,
        &mut events,
    ));
    assert_eq!(
        readable,
        "refused REQUEST: frame left's rows begin with low, where the first row in frame left is \
         left: the cell's top edge moves with each frame's top row as the solve moves the rows"
    );
}

#[test]
fn a_frame_whose_list_is_empty_is_refused_where_the_box_reads_its_ends() {
    // Frame left's list empty: a top edge, which holds the frame's shapes
    // from its list's first row, has none to read, refused where the list
    // is read; and a left edge, which holds them from the frame's offset
    // across, reads no row of the list, but the cell's box, which every
    // pass but the single-cut one holds, the drawing request's among them,
    // holds them at its top and bottom from the list's first and last rows
    // too, so the drawing is refused alike. Placement never lists no row
    // of a frame. Dropping the refusal would leave the edges with no row.
    use request_testing::graph::boundary::Side::{LEFT, TOP};
    for side in [TOP, LEFT] {
        let (readable, _) = outcome(drawn_where_they_stand(listed_with_an_edge(&[], side)));
        assert_eq!(
            readable,
            "refused REQUEST: frame left holds no row, where the cell's edges move with each \
             frame's top and bottom rows",
            "{side:?}"
        );
    }
}

/// A request on sky130A: a wire up m1 from pin p to pin q, `height` nm
/// either side of the origin, beside metal of its net drawn before the
/// routing 100 nm to its right, joined to both pins, whose common extent
/// with the wire passes 64 bits where `height` passes 2^62; `transposed`, a
/// wire to the right and the metal above it.
fn tall(height: i64, transposed: bool) -> lowering::Request {
    use circuit_rust_proto::ledare::{Netlist, Port, module, port};
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::segment::Direction;
    let mut m = lowering::Request {
        completion: buffa::EnumValue::from(lowering::request::Completion::RULE),
        rules: buffa::MessageField::some(request_testing::descriptor("sky130A")),
        ..Default::default()
    };
    let circuit = m.circuit.get_or_insert_default();
    circuit.name = "review".into();
    let module = circuit.module.get_or_insert_default();
    module.name = "review".into();
    module.kind = buffa::EnumValue::from(module::Kind::MANUFACTURABLE);
    module.ports.push(Port {
        name: "x".into(),
        direction: buffa::EnumValue::from(port::Direction::INOUT),
        ..Default::default()
    });
    module.body = Some(module::Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into()],
        ..Default::default()
    })));
    let at = |x0: i64, y0: i64, x1: i64, y1: i64| {
        if transposed {
            rect(y0, x0, y1, x1)
        } else {
            rect(x0, y0, x1, y1)
        }
    };
    let h = height;
    let placed = m.placed.get_or_insert_default();
    for (x0, y0, x1, y1) in [
        (240, -h, 380, h),
        (0, -h, 380, -h + 140),
        (0, h - 140, 380, h),
    ] {
        placed
            .shapes
            .push(request_testing::shape("m1", "x", at(x0, y0, x1, y1)));
    }
    placed.extent = buffa::MessageField::some(at(0, -h, 380, h));
    let g = m.graph.get_or_insert_default();
    for (name, y0, y1) in [("p", -h, -h + 140), ("q", h - 140, h)] {
        m.pins.push(request_testing::request_pin(
            name,
            request_testing::shape("m1", "x", at(0, y0, 140, y1)),
        ));
        g.nodes
            .push(request_testing::pin(name, name, NativeArea::OFF));
    }
    g.segments.push(segment(
        "wire",
        "m1",
        "p",
        "q",
        if transposed {
            Direction::RIGHT
        } else {
            Direction::UP
        },
        0,
        false,
    ));
    m.objects.get_or_insert_default();
    m
}

#[test]
fn a_gap_past_64_bits_is_refused_by_the_decks_coordinate_bound() {
    // A wire and the metal of its net beside it 100 nm away, along y and
    // along x, their common extent 2^63 - 8 nm long, within 64 bits, and
    // 1000 nm longer, past them, which the proof takes exactly as far as
    // the decks' 32 bits (decisions/routing.md, "The lowering's
    // requests and its results, ..."): a first request refuses both, in the
    // pass that draws. The room that it needs proves nothing ("A clearance
    // proof is sought only where ..."): its crossings' discovery solves a
    // single-cut pass, which draws nothing, and its builds don't solve, so
    // none meets the decks' 32 bits, which only a proof holds the drawing
    // to, and with no native rows the request needs no room. The refusal
    // names the wire's rectangle,
    // (0, -h)-(140, h) or its transpose, in um. Here
    // h=floor(2^62/5)*5=4,611,686,018,427,387,900 or that plus 500 nm;
    // h/1000 rounds to 4.61169e+15 at six significant digits in both
    // cases, and 140/1000=0.14. The 140 nm check reach is the larger
    // of m1's least width and space, both 140 nm.
    let base = (1_i64 << 62) / 5 * 5;
    for height in [base, base + 500] {
        for transposed in [false, true] {
            let converted = request(&tall(height, transposed));
            let wire = if transposed {
                "(-4.61169e+15, 0)-(4.61169e+15, 0.14) um"
            } else {
                "(0, -4.61169e+15)-(0.14, 4.61169e+15) um"
            };
            let refused = format!(
                "refused REQUEST: m1 (x): {wire}, with the rules' 140 nm around it, past the 32 \
                 bits in which the decks take a coordinate"
            );
            let mut events: Vec<trace::Event> = Vec::new();
            let (readable, _) = outcome(first(&converted, Limits::DEFAULT, &mut events));
            assert_eq!(readable, refused, "{height} {transposed}");
            let mut events: Vec<trace::Event> = Vec::new();
            let (readable, _) = outcome(needed_room(&converted, Limits::DEFAULT, &mut events));
            assert_eq!(readable, "no_room", "{height} {transposed}");
        }
    }
}

#[test]
fn the_pass_that_draws_meets_the_decks_coordinate_bound_and_the_single_cut_pass_doesnt() {
    // The tall wire above, of the lesser height, stands where its two pins
    // put it in every pass, so the refusal of its rectangle past the decks'
    // 32 bits is the first request's whichever pass proves it. The
    // single-cut pass proves nothing (decisions/routing.md, "A
    // clearance proof is sought only where ..."); with no via, row or
    // order open, the decide pass draws, and its proof refuses, after both
    // passes' assemblies: two `assembled` events, where a single-cut pass
    // that proved refused after its own alone.
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
    let height = (1_i64 << 62) / 5 * 5;
    let mut events: Vec<trace::Event> = Vec::new();
    let (readable, _) = outcome(first(
        &request(&tall(height, false)),
        Limits::DEFAULT,
        &mut events,
    ));
    assert_eq!(
        readable,
        "refused REQUEST: m1 (x): (0, -4.61169e+15)-(0.14, 4.61169e+15) um, with the rules' \
         140 nm around it, past the 32 bits in which the decks take a coordinate"
    );
    let assembled = events
        .iter()
        .filter(|e| matches!(e.kind, Some(Kind::Assembled(_))))
        .count();
    assert_eq!(assembled, 2);
}

#[test]
fn the_hand_written_drawing_requests_draw_pass_refuses_its_order_of_no_object() {
    // testdata/drawing.txtpb on sky130A: its graph's order, orders[0],
    // stands row.upper, w and row.lower top to bottom, but the request's
    // objects are row.upper and R1.a alone, so row.lower names no object.
    // The draw pass refuses the request in the words of an order's item
    // that names none, the request's refusal (REQUEST), before any event.
    let mut drawing = request_testing::drawing();
    drawing.first.get_or_insert_default().rules =
        buffa::MessageField::some(request_testing::descriptor("sky130A"));
    let request = messages::drawing_of_message(&drawing).expect("a drawing request");
    let first = &drawing.first;
    let objects: Vec<&str> = first
        .objects
        .objects
        .iter()
        .map(|o| o.name.as_str())
        .collect();
    assert_eq!(objects, ["row.upper", "R1.a"]);
    let order = &first.graph.orders[0];
    assert_eq!(order.items, ["row.upper", "w", "row.lower"]);
    let mut events: Vec<trace::Event> = Vec::new();
    match super::drawing(&request, Limits::DEFAULT, &mut events) {
        Err(stopped) => assert_eq!(
            stopped,
            refused("orders[0]: unknown or empty object row.lower".into())
        ),
        Ok(_) => panic!("the drawing request drew"),
    }
    assert!(events.is_empty());
}

#[test]
fn a_grid_that_isnt_positive_is_refused_as_the_rules_are_built() {
    // A grid of 0 and of 5 nm below 0 refused, the rules' error, before
    // anything reads the rules, as no PDK has such a grid and no length
    // snaps to one of 0 (decisions/routing.md, "The lowering's
    // requests and its results, ..."); one of 1 nm, the least that is
    // positive, taken.
    let with_grid = |grid: i64| {
        let mut m = rich("gf180mcuD");
        m.rules.get_or_insert_default().grid_nm = grid;
        rules(&request(&m)).map(|tech| tech.grid())
    };
    for grid in [0, -5] {
        let Err(Stopped::Failed(failure)) = with_grid(grid) else {
            panic!("a grid of {grid} nm refused");
        };
        let Failure::Invalid { kind, text } = *failure else {
            panic!("the rules' error: {failure:?}");
        };
        assert_eq!(
            (kind, text),
            (
                InvalidKind::TechError,
                format!("gf180mcuD's descriptor gives a grid of {grid} nm, which isn't positive")
            )
        );
    }
    assert_eq!(with_grid(1), Ok(1));
}

#[test]
fn a_failure_or_a_decision_that_its_message_cant_hold_is_refused() {
    // A crossing whose band, from its row, passes the 64 bits in which a
    // message holds it, and a conflict's row whose bound passes them (the
    // keep-off's `unheld`), refused where the failure (`failed`) or the
    // decision (`decision`) would hold them, in the order in which the
    // message takes them, as messages.py's `_constraint_unheld` refuses
    // them; within the 64 bits, the failure as it is.
    let crossing = |y1: i128| Crossing {
        owner: "col".into(),
        layer: "m2".into(),
        band: results::Band {
            statement: "e".into(),
            row: "$row.r".into(),
            y0: 9_223_372_036_854_775_000,
            y1,
            frame: "$zero".into(),
        },
    };
    let (past, held) = (
        crossing(9_223_372_036_854_776_000),
        crossing(9_223_372_036_854_775_800),
    );
    let words = "e: the band that col (m2) crosses, 9223372036854775000 to \
                 9223372036854776000 nm from $row.r, past the 64 bits in which its \
                 message holds it";
    let constraint =
        |crossings: Option<BTreeSet<Crossing>>, unheld: Option<&str>| assembly::Error::Constraint {
            error: metric::Error::Constraint {
                held: Some(conflicts::Held::RunCycle),
                reason: String::new(),
                conflict: None,
            },
            orders: Vec::new(),
            crossings,
            unheld: unheld.map(String::from),
        };
    let refused = |text: &str| Failure::Refused {
        kind: RefusedKind::Request,
        text: text.into(),
    };
    let failure = |Stopped::Failed(failure): Stopped| *failure;
    assert_eq!(
        failure(failed(
            constraint(Some(BTreeSet::from([past.clone()])), None),
            Pass::Decide
        )),
        refused(words)
    );
    assert_eq!(
        failure(failed(
            constraint(
                Some(BTreeSet::from([past.clone()])),
                Some("the row's bound")
            ),
            Pass::Decide
        )),
        refused("the row's bound")
    );
    assert!(matches!(
        failure(failed(
            constraint(Some(BTreeSet::from([held.clone()])), None),
            Pass::Decide
        )),
        Failure::Constraint(_)
    ));
    // A band's bottom past 64 bits, below them.
    let mut low = held.clone();
    low.band.y0 = -9_223_372_036_854_775_809;
    assert_eq!(
        failure(failed(
            constraint(Some(BTreeSet::from([low])), None),
            Pass::Decide
        )),
        refused(
            "e: the band that col (m2) crosses, -9223372036854775809 to \
             9223372036854775800 nm from $row.r, past the 64 bits in which its message \
             holds it"
        )
    );
    let decided = |crossings: BTreeSet<Crossing>| assembly::Decided {
        chosen: Ordered::new(),
        row_offsets: Ordered::new(),
        frame_offsets: Ordered::new(),
        gaps: Some(Vec::new()),
        orders: Vec::new(),
        apart: Vec::new(),
        levels: results::DecidedLevels::default(),
        bounds: results::DecidedBounds::default(),
        clusters: Clusters::default(),
        crossings,
        found: Found::of(Pass::Decide),
        sides: Vec::new(),
        point: Ordered::new(),
    };
    let found = Choices {
        nodes: Ordered::new(),
        targets: Ordered::new(),
        stated: BTreeSet::new(),
        choices: Vec::new(),
        found: Found::of(Pass::SingleCut),
    };
    match decision(decided(BTreeSet::from([past])), &found, Work::default()) {
        Err(stopped) => assert_eq!(failure(stopped), refused(words)),
        Ok(_) => panic!("a decision refused"),
    }
    let taken = decision(
        decided(BTreeSet::from([held.clone()])),
        &found,
        Work::default(),
    );
    assert_eq!(
        taken.ok().map(|d| d.crossings),
        Some(BTreeSet::from([held]))
    );
}

// These requests state their geometry here. Events below are only call
// counters for the promised zero-solve rebuild, never expected traces.
pub(super) mod rooms {
    use super::*;
    use circuit_rust_proto::ledare::{
        Device, Intent, MatchGroup, Mosfet, Netlist, device, intent, match_group, module,
    };
    use request_testing::graph::{
        self as graph, pin::NativeArea, spatial_order::Direction::TOP_TO_BOTTOM,
    };
    use request_testing::{frames_request, pin, request_pin, shape, via};
    use statements_rust_proto::ledare::{
        Ordered as StatedOrder, Statement, ordered, ordered::Relation::BELOW, statement,
    };

    fn order(items: &[&str], own: bool) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: buffa::EnumValue::from(TOP_TO_BOTTOM),
            items: items.iter().map(|n| n.to_string()).collect(),
            own,
            ..Default::default()
        }
    }

    /// A 1000 nm m3 track between two row bounds, initially 400 nm apart.
    /// Its broad pin windows are outside the rows and do not move with them.
    pub(crate) fn track_request() -> lowering::Request {
        let mut native = placed::Rows::default();
        for (name, y) in [("upper", 500), ("lower", 0)] {
            let envelope = rect(-3000, y, 5000, y + 100);
            native.rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(envelope.clone()),
                ..Default::default()
            });
            native.objects.push(placed::Object {
                name: format!("row.{name}"),
                row: name.into(),
                rect: buffa::MessageField::some(envelope),
                layers: vec!["m3".into()],
                role: buffa::EnumValue::from(placed::object::Role::BOUND),
                ..Default::default()
            });
        }
        native.least = vec![500];
        native.stated.push(gap(400, false));
        let mut m = frames_request(native.clone());
        m.objects.get_or_insert_default().objects = native.objects;
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into(), "y".into()],
            ..Default::default()
        })));
        let g = m.graph.get_or_insert_default();
        g.nodes.extend([
            pin("wide0", "wide0", NativeArea::OFF),
            pin("wide1", "wide1", NativeArea::OFF),
        ]);
        g.segments
            .push(segment("wide", "m3", "wide0", "wide1", RIGHT, 1000, false));
        g.orders
            .push(order(&["row.upper", "wide", "row.lower"], false));
        for (name, x) in [("wide0", -12000), ("wide1", 10000)] {
            m.pins.push(request_pin(
                name,
                shape("m3", "x", rect(x, -8000, x + 2000, 12000)),
            ));
        }
        m
    }

    /// w's run is below v, but its far end's large native pad overlaps v
    /// in y and lies entirely to its right. Only an own-scoped order fits.
    fn held_request() -> lowering::Request {
        let mut m = track_request();
        for (name, layer, net, r) in [
            ("a", "m2", "x", rect(-2500, -10080, -1500, -9920)),
            ("n0", "m2", "x", rect(3500, -10500, 4500, -9500)),
            ("v0", "m2", "y", rect(-160, -9860, 160, -9540)),
        ] {
            m.pins.push(request_pin(name, shape(layer, net, r)));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        let g = m.graph.get_or_insert_default();
        g.nodes.extend([
            via("n", "m1", "m2", Some("n0"), None),
            via("v", "m1", "m2", Some("v0"), None),
        ]);
        g.segments
            .push(segment("w", "m2", "a", "n", RIGHT, 0, false));
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(StatedOrder {
                first: "w".into(),
                second: "v".into(),
                relation: buffa::EnumValue::from(BELOW),
                layers: vec!["m2".into()],
                ..Default::default()
            }))),
            ..Default::default()
        });
        let mut single = Statement {
            kind: Some(statement::Kind::SingleCuts(Box::default())),
            ..Default::default()
        };
        if let Some(statement::Kind::SingleCuts(s)) = &mut single.kind {
            s.nets = vec!["x".into(), "y".into()];
            s.why = Some("one cut leaves the order and room as the only choices".into());
        }
        m.stated.push(single);
        m
    }

    /// The track between the two rows, its gap free (at least 400 nm), so
    /// that the decide pass widens it to the track's room and the first
    /// request decides; and two vias of m1 to m2, p of net x and q of net
    /// y, each at its pin on m2, both pins the one 320 nm square, off the
    /// rows. A pin holds its via's m2 pad within it, so the two points
    /// stand at most 320 nm less a pad apart on either axis, while any
    /// relation that keeps the pads apart needs them a pad and m2's space
    /// apart on one: the differences rule out each of the four. Each via
    /// keeps one cut, so that the gap and the order are the only choices.
    fn covered_request() -> lowering::Request {
        let mut m = track_request();
        native(&mut m).stated[0] = gap(400, true);
        for (name, net) in [("p0", "x"), ("q0", "y")] {
            m.pins.push(request_pin(
                name,
                shape("m2", net, rect(-8000, -9000, -7680, -8680)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m).nodes.extend([
            via("p", "m1", "m2", Some("p0"), None),
            via("q", "m1", "m2", Some("q0"), None),
        ]);
        let mut single = Statement {
            kind: Some(statement::Kind::SingleCuts(Box::default())),
            ..Default::default()
        };
        if let Some(statement::Kind::SingleCuts(s)) = &mut single.kind {
            s.nets = vec!["x".into(), "y".into()];
            s.why = Some("one cut leaves the gap and the order as the only choices".into());
        }
        m.stated.push(single);
        m
    }

    #[test]
    fn a_stated_order_whose_every_relation_is_ruled_out_fails_the_first_request() {
        // Unstated, the pair is left to the proof, which the drawing then
        // lacks, and the first request decides the track's gap.
        let mut m = covered_request();
        let req = request(&m);
        let tech = rules(&req).expect("rules");
        let space = tech.space("m2", None).expect("m2 space");
        let pad = tech.width("m2").expect("m2 width");
        // The premise: the most that the square lets the two points stand
        // apart is less than what any relation needs, two half pads of at
        // least m2's least width and m2's space.
        assert!(320 - pad < pad + space, "{pad} {space}");
        assert!(matches!(
            first(&req, Limits::DEFAULT, &mut traces::Untraced),
            Ok(Lowered::Decision(_))
        ));
        // Stated, p below q on every layer, which can't hold: the decide
        // pass holds it on its own, as no relation of the pair is left, and
        // fails on it, naming it among the constraints that can't all
        // hold, where the drawing request failed on it before. A decide
        // pass that dropped it decides.
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(StatedOrder {
                first: "p".into(),
                second: "q".into(),
                relation: buffa::EnumValue::from(BELOW),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let req = request(&m);
        let failure = match first(&req, Limits::DEFAULT, &mut traces::Untraced) {
            Err(Stopped::Failed(failure)) => *failure,
            found => panic!("the first request fails on the statement: {found:?}"),
        };
        let Failure::Constraint(failure) = failure else {
            panic!("a constraint failure: {failure:?}");
        };
        let conflict = failure.conflict.expect("a conflict");
        let named: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
        assert!(named.contains(&"orders[0]: p below q"), "{named:?}");
        // Its room holds the statement on its own, as the drawing does
        // (`held_as_drawn`), so that no gaps would do, and says so.
        let room = room_of_request(&RoomRequest {
            request: req,
            conflict,
            orders: failure.orders,
            crossings: failure.crossings.expect("discovery completed"),
        });
        assert_eq!(room.gaps, None);
        let rows = room
            .conflict
            .expect("what can't hold whatever the gaps")
            .rows;
        assert!(
            rows.iter().any(|r| r.reason == "orders[0]: p below q"),
            "{rows:?}"
        );
    }

    /// An order of p and q as a statement gives it, on `layers`.
    fn stated_order(relation: ordered::Relation, layers: &[&str]) -> Statement {
        Statement {
            kind: Some(statement::Kind::Ordered(Box::new(StatedOrder {
                first: "p".into(),
                second: "q".into(),
                relation: buffa::EnumValue::from(relation),
                layers: layers.iter().map(|l| l.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    /// p's and q's pins on m1, 440 nm squares, q's `right` nm right of
    /// p's and 600 nm above it.
    fn squares(right: i64) -> [geometry::Rect; 2] {
        [
            geometry::Rect::new(-8220, -10220, -7780, -9780),
            geometry::Rect::new(-8220 + right, -9620, -7780 + right, -9180),
        ]
    }

    /// The track between the two rows on gf180mcuD, its gap free, so that
    /// the first request decides; and two vias of m1 to m3 that keep one
    /// cut, p of net x and q of net y, at their pins (`squares(right)`),
    /// with the statements p below q on m2 and p left of q on m3.
    pub(super) fn stacked_request(right: i64) -> lowering::Request {
        let mut m = track_request();
        m.rules = buffa::MessageField::some(request_testing::descriptor("gf180mcuD"));
        native(&mut m).stated[0] = gap(400, true);
        for ((name, net), at) in [("p0", "x"), ("q0", "y")].into_iter().zip(squares(right)) {
            m.pins.push(request_pin(
                name,
                shape("m1", net, rect(at.x0, at.y0, at.x1, at.y1)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m).nodes.extend([
            via("p", "m1", "m3", Some("p0"), None),
            via("q", "m1", "m3", Some("q0"), None),
        ]);
        let mut single = Statement {
            kind: Some(statement::Kind::SingleCuts(Box::default())),
            ..Default::default()
        };
        if let Some(statement::Kind::SingleCuts(s)) = &mut single.kind {
            s.nets = vec!["x".into(), "y".into()];
            s.why = Some("one cut leaves the gap and the orders as the only choices".into());
        }
        m.stated.extend([
            single,
            stated_order(BELOW, &["m2"]),
            stated_order(ordered::Relation::LEFT_OF, &["m3"]),
        ]);
        m
    }

    /// `m`'s first request's decision, and what the drawing request of it
    /// gives on the rows placed at its gap, the upper row moved up from its
    /// 400 nm gap as the caller places it again.
    fn decided_and_drawing(m: &lowering::Request) -> (Decision, Result<Lowered, Stopped>) {
        drawing_edited(m, |_| {})
    }

    /// `decided_and_drawing`'s, the decision edited by `edit` before the
    /// drawing request holds it.
    fn drawing_edited(
        m: &lowering::Request,
        edit: impl FnOnce(&mut Decision),
    ) -> (Decision, Result<Lowered, Stopped>) {
        let req = request(m);
        let mut decision = match first(&req, Limits::DEFAULT, &mut traces::Untraced) {
            Ok(Lowered::Decision(decision)) => *decision,
            found => panic!("a decision: {found:?}"),
        };
        edit(&mut decision);
        let mut again = m.clone();
        move_upper(&mut again, decision.gaps[0] - 400);
        let placed = request(&again).placed;
        let asked = Drawing {
            first: req,
            decision: decision.clone(),
            native_rows: placed.native_rows.expect("the rows"),
            shapes: placed.shapes,
            extent: placed.extent,
        };
        let found = drawing(&asked, Limits::DEFAULT, &mut traces::Untraced);
        (decision, found)
    }

    /// What `m` draws: its first request's decision, and the drawing of it
    /// (`decided_and_drawing`).
    fn decided_and_drawn(m: &lowering::Request) -> (Decision, Drawn) {
        match decided_and_drawing(m) {
            (decision, Ok(Lowered::Drawn(drawn))) => (decision, *drawn),
            (_, found) => panic!("a drawing: {found:?}"),
        }
    }

    #[test]
    fn a_decision_carries_its_decide_passs_levels_and_its_drawing_reports_them() {
        // The gap free, the first request decides; its decision carries
        // the decide pass's wire length and bounded edges' reach at its
        // point, and the drawing request reports them beside its own
        // (`Drawn.decided`). Here the two passes agree, so they are the
        // drawing's own levels too.
        let (decision, drawn) = decided_and_drawn(&stacked_request(600));
        assert_eq!(drawn.decided, Some(decision.levels));
        assert!(decision.levels.wire_length > 0, "{:?}", decision.levels);
        assert_eq!(
            (decision.levels.wire_length, decision.levels.bounded_edges),
            (drawn.objective.wire_length, drawn.objective.bounded_edges)
        );
    }

    #[test]
    fn a_decision_carries_its_point_which_its_drawing_checks_and_draws() {
        // The gap free, the first request decides: its decision carries the
        // decide pass's point, each node's coordinates among it, which the
        // drawing draws, node by node, and reports beside its own
        // (`Drawn.decided_points`), its draw pass calling no solver
        // (docs/proposals/done/lowering_objective.md, "The drawing request draws
        // the decided point"). A coordinate moved so that the point breaks
        // a row of the drawing's model, and one taken out of the point, are
        // each a fault that names it: the drawing solves nothing to mend
        // either.
        let m = stacked_request(600);
        let (decision, drawn) = decided_and_drawn(&m);
        assert!(!drawn.points.is_empty());
        for (n, x, y) in &drawn.points {
            assert_eq!(
                decision.point.get(format!("{n}.x").as_str()),
                Some(x),
                "{n}"
            );
            assert_eq!(
                decision.point.get(format!("{n}.y").as_str()),
                Some(y),
                "{n}"
            );
        }
        assert_eq!(drawn.decided_points, drawn.points);
        let draw = drawn.work.passes.last().expect("the draw pass");
        assert_eq!(draw.pass, Pass::Draw);
        assert!(!draw.spent.iter().any(|s| s.call == work::Call::Solve));
        let (name, x, _) = drawn.points[0].clone();
        let variable = format!("{name}.x");
        let fault = |found: Result<Lowered, Stopped>| match found {
            Err(Stopped::Failed(f)) => match *f {
                Failure::Refused {
                    kind: RefusedKind::Fault,
                    text,
                } => text,
                other => panic!("a fault: {other:?}"),
            },
            other => panic!("a fault: {other:?}"),
        };
        let (_, moved) = drawing_edited(&m, |d| d.point.insert(variable.clone(), x + 1_000_000));
        let said = fault(moved);
        assert!(
            said.contains(": the decision's point breaks it on the rows as placed, "),
            "{said}"
        );
        let (_, lacked) = drawing_edited(&m, |d| {
            let mut kept = exact::Ordered::new();
            for (n, v) in d.point.iter().filter(|(n, _)| **n != variable) {
                kept.insert(n.clone(), *v);
            }
            d.point = kept;
        });
        assert_eq!(
            fault(lacked),
            format!(
                "the decision gives no value of {variable}, a variable of the drawing's model: \
                 the decide pass's model has none, a fault of the lowering's model, not of the \
                 request"
            )
        );
    }

    /// `drawn`'s rooms of its vias' end pads, each about its via's point.
    fn rooms_about(drawn: &Drawn) -> Vec<(String, Shape)> {
        drawn
            .end_rooms
            .iter()
            .map(|(via, room)| {
                let (_, x, y) = drawn
                    .points
                    .iter()
                    .find(|(n, _, _)| n == via)
                    .expect("a via's point");
                (
                    via.clone(),
                    Shape {
                        rect: room.rect.moved(-x, -y),
                        ..room.clone()
                    },
                )
            })
            .collect()
    }

    /// `stacked_request`'s at `right`, without its statement of single cuts:
    /// p's and q's cuts the solve's to choose, two cuts each where it takes
    /// them, the far cut of two along a pad that no wire leaves an end that
    /// G13 pads on m2, so that each keeps a room of its end pads there.
    fn roomed_request(right: i64) -> lowering::Request {
        let mut m = stacked_request(right);
        m.stated
            .retain(|s| !matches!(s.kind, Some(statement::Kind::SingleCuts(_))));
        m
    }

    #[test]
    fn a_decision_carries_the_rooms_that_its_decide_pass_read_which_its_drawing_holds() {
        // The decision carries each via's rooms of its end pads as the
        // decide pass read them, at the option that it took, about the via's
        // point (`DecidedBounds.rooms`), and the drawing request holds them
        // rather than reading them again: each room that it draws stands at
        // its via's point as the decision's does, and a room narrowed in the
        // decision by a grid step on each side is drawn narrowed.
        let given = roomed_request(600);
        let (decision, drawn) = decided_and_drawn(&given);
        assert!(!decision.bounds.rooms.is_empty(), "the vias' rooms");
        assert_eq!(rooms_about(&drawn), decision.bounds.rooms);
        let (narrowed, found) = drawing_edited(&given, |d| {
            let room = &mut d.bounds.rooms[0].1;
            let r = room.rect;
            room.rect = geometry::Rect::new(r.x0 + 5, r.y0 + 5, r.x1 - 5, r.y1 - 5);
        });
        let Ok(Lowered::Drawn(again)) = found else {
            panic!("a drawing: {found:?}")
        };
        assert_ne!(narrowed.bounds.rooms, decision.bounds.rooms);
        assert_eq!(rooms_about(&again), narrowed.bounds.rooms);
    }

    #[test]
    fn a_drawing_request_refuses_a_decided_room_or_bound_of_what_its_graph_lacks() {
        // The draw pass reads a room by its via's name and a landing's
        // bound by its access's, so a decision's of a via or an access that
        // the graph lacks, which no first request of the graph decides, is
        // the request's refusal, not a room or a bound passed over.
        let given = roomed_request(600);
        let name = request(&given).circuit.name.clone();
        let (_, found) = drawing_edited(&given, |d| d.bounds.rooms[0].0 = "nowhere".into());
        assert_eq!(
            found.err(),
            Some(refused(format!(
                "{name}: the decision's bounds hold a room of 'nowhere', which names no via of \
                 the graph"
            )))
        );
        let (_, found) = drawing_edited(&given, |d| {
            d.bounds.landings.push(results::LandingBound {
                bound: results::AccessBound {
                    access: "gone".into(),
                    obstacle: Shape::new("m1", geometry::Rect::new(0, 0, 100, 100), "x"),
                    side: results::BoundSide::Above,
                    limit: 0,
                },
                row: "$zero".into(),
                row_offset: 0,
                frame: "$zero".into(),
                frame_offset: 0,
            })
        });
        assert_eq!(
            found.err(),
            Some(refused(
                "decided bound of access 'gone': the graph has no such access".into()
            ))
        );
    }

    #[test]
    fn a_pad_that_the_rows_placed_again_bring_near_metal_is_a_fault_not_a_side() {
        // `roomed_request`, its pins' windows 400 nm wider each way and p's
        // room stated, two cuts along x, its other statements left out, so
        // that p's m2 pad is wider than its one cut's; its decision drawn
        // by a drawing request whose shapes hold an m2 shape of q's net
        // that the first request lacks, as placing the rows again might
        // draw one: 50 nm right of p's m2 pad where the drawing without it
        // stands the pad, and as tall. The decide pass, which never saw the
        // shape, took no side of it, and the draw pass chooses none
        // (docs/proposals/done/lowering_objective.md, step 3): it finds p's
        // pad, wider at the room that the decision holds, near the shape,
        // which no side that the decision or a statement holds keeps it
        // apart from, and fails, a fault of the lowering's model that names
        // the pair, rather than drawing the pad on a side of its own.
        let mut given = roomed_request(600);
        for pin in &mut given.pins {
            let r = pin
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            r.x0 -= 400;
            r.x1 += 400;
        }
        given.stated = vec![Statement {
            kind: Some(statement::Kind::TwoCuts(Box::new(
                statements_rust_proto::ledare::TwoCuts {
                    at: vec!["p".into()],
                    along: statements_rust_proto::ledare::two_cuts::Axis::X.into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }];
        let (decision, drawn) = decided_and_drawn(&given);
        let pad = geometry::Rect::bounding(
            drawn
                .shapes
                .iter()
                .filter(|(o, s)| o == "p" && s.layer == "m2")
                .map(|(_, s)| s.rect),
        )
        .expect("p's m2 pad");
        let mut again = given.clone();
        move_upper(&mut again, decision.gaps[0] - 400);
        let placed = request(&again).placed;
        let mut shapes = placed.shapes;
        shapes.push(Shape::new(
            "m2",
            geometry::Rect::new(pad.x1 + 50, pad.y0, pad.x1 + 250, pad.y1),
            "y",
        ));
        let asked = Drawing {
            first: request(&given),
            decision,
            native_rows: placed.native_rows.expect("the rows"),
            shapes,
            extent: placed.extent,
        };
        let found = drawing(&asked, Limits::DEFAULT, &mut traces::Untraced);
        let Err(Stopped::Failed(failure)) = found else {
            panic!("a fault: {found:?}");
        };
        let Failure::Refused { kind, text } = *failure else {
            panic!("a fault: {failure:?}");
        };
        assert_eq!(kind, RefusedKind::Fault);
        assert_eq!(
            text,
            "p: its pads two cuts apart from existing geometry (m2, y) on one side, on the \
             rows as placed, where no side that the decision or a statement holds keeps it \
             apart: the draw pass chooses no side, and the decide pass took none of it, a \
             fault of the lowering's model, not of the request"
        );
    }

    #[test]
    fn a_statement_on_fewer_layers_than_a_pairs_ruled_out_relations_holds_and_draws() {
        let given = stacked_request(600);
        let (decision, drawn) = decided_and_drawn(&given);
        let tech = rules(&request(&given)).expect("rules");
        let space = |layer: &str| tech.space(layer, None).expect("a space");
        let pad = |owner: &str, layer: &str| -> geometry::Rect {
            geometry::Rect::bounding(
                drawn
                    .shapes
                    .iter()
                    .filter(|(o, s)| o == owner && s.layer == layer)
                    .map(|(_, s)| s.rect),
            )
            .unwrap_or_else(|| panic!("{owner}'s {layer} pad"))
        };
        let point = |name: &str| -> (i64, i64) {
            let (_, x, y) = drawn
                .points
                .iter()
                .find(|(n, _, _)| n == name)
                .expect("a point");
            (*x, *y)
        };
        let ((px, py), (qx, qy)) = (point("p"), point("q"));
        let [p0, q0] = squares(600);
        let (p1, q1) = (pad("p", "m1"), pad("q", "m1"));
        // Each pin holds its via's m1 pad, so q stands at most this far
        // right of p and above it.
        let most_x = (q0.x1 - (q1.x1 - qx)) - (p0.x0 + (px - p1.x0));
        let most_y = (q0.y1 - (q1.y1 - qy)) - (p0.y0 + (py - p1.y0));
        // And p at most this far right of q and above it: not at all.
        let back_x = (p0.x1 - (p1.x1 - px)) - (q0.x0 + (qx - q1.x0));
        let back_y = (p0.y1 - (p1.y1 - py)) - (q0.y0 + (qy - q1.y0));
        assert!(back_x <= 0 && back_y <= 0, "{back_x} {back_y}");
        // The completion's relation of the pair keeps their pads apart on
        // every layer that they share, which p left of q can't on m2 and p
        // below q can't on m3: each needs more than the squares give. Its
        // other two, q left of p and q below p, need p to the right of q or
        // above it, which the squares never let it be. So the decide pass
        // found the pair a candidate and the differences left it no
        // relation.
        let (p2, q2, p3, q3) = (
            pad("p", "m2"),
            pad("q", "m2"),
            pad("p", "m3"),
            pad("q", "m3"),
        );
        let along_m2 = (p2.x1 - px) + space("m2") + (qx - q2.x0);
        let up_m3 = (p3.y1 - py) + space("m3") + (qy - q3.y0);
        assert!(along_m2 > most_x, "{along_m2} {most_x}");
        assert!(up_m3 > most_y, "{up_m3} {most_y}");
        let found = decision
            .discovery
            .passes
            .last()
            .and_then(|f| f.candidates.as_ref())
            .expect("the decide pass's candidates");
        let pair = BTreeSet::from(["p".to_string(), "q".to_string()]);
        assert!(
            found.pairs.iter().flatten().chain(&found.forced).any(|o| o
                .items
                .iter()
                .cloned()
                .collect::<BTreeSet<_>>()
                == pair),
            "{found:?}"
        );
        // Each statement holds on its own layer: the decide pass states
        // them independently, and the solve takes each point where the
        // cell's box, which the lengths' level pulls in, is least, and then
        // as low as it can be, each m1 pad at its square's left edge and
        // within it, where both statements hold.
        assert_eq!((p1.x0, q1.x0), (p0.x0, q0.x0));
        assert!(p1.y0 >= p0.y0 && p1.y1 <= p0.y1, "{p1:?} {p0:?}");
        assert!(q1.y0 >= q0.y0 && q1.y1 <= q0.y1, "{q1:?} {q0:?}");
        assert!(q2.y0 - p2.y1 >= space("m2"), "{p2:?} {q2:?}");
        assert!(q3.x0 - p3.x1 >= space("m3"), "{p3:?} {q3:?}");
        // It reports them among the orders that it took, as it reports a
        // statement that it holds on its own whose pair no candidate is:
        // q's square 5 um further right, which the differences keep
        // apart across.
        let stated = [
            "order('p', 'q', 'below', layers=('m2',))",
            "order('p', 'q', 'left of', layers=('m3',))",
        ];
        for right in [600, 5600] {
            let (decision, drawn) = if right == 600 {
                (decision.clone(), drawn.clone())
            } else {
                decided_and_drawn(&stacked_request(right))
            };
            let chosen: Vec<String> = drawn
                .choices
                .orders
                .iter()
                .map(|o| o.order.to_string())
                .collect();
            assert_eq!(chosen, stated, "{right}");
            assert_eq!(decision.orders.len(), 2, "{right}");
        }
    }

    #[test]
    fn a_pair_ruled_out_on_all_its_layers_together_may_be_kept_apart_on_one() {
        // The same, but for the statement p below q on m2: the pair's every
        // relation is ruled out on the layers that their pads share, m1, m2
        // and m3, together, each by the one of them that its pads can't
        // stand apart on (as above, p left of q by m2's space, p below q by
        // m3's, the other two whichever, the squares never letting p stand
        // right of q or above it). The statement p left of q on m3 stands on
        // its own; nothing keeps the m2 pads apart, and the drawing lacks
        // them: an Unproven of the pair, its lack marked, which carries the
        // pair. Its relations name m1 and m3 besides the lack's m2, so they
        // don't rule out an order of m2 alone, which failures.py says
        // (`_settles`) rather than that no order can keep the two apart:
        // p below q's own row is m3's space, 0.31 um, which an order of m2
        // alone doesn't hold; and with p below q on m2 stated, the test
        // above, it draws.
        let mut m = stacked_request(600);
        let below_m2 = stated_order(BELOW, &["m2"]);
        m.stated.retain(|s| *s != below_m2);
        let (_, found) = decided_and_drawing(&m);
        let Err(Stopped::Failed(failure)) = found else {
            panic!("unproven: {found:?}");
        };
        let Failure::Unproven(u) = *failure else {
            panic!("unproven: {failure:?}");
        };
        let failures::Lacking::Unseparated(lacking) = &u.lacking else {
            panic!("unseparated: {:?}", u.lacking);
        };
        assert_eq!(
            (
                lacking.first.as_str(),
                lacking.first_layer.as_str(),
                lacking.second.as_str(),
                lacking.second_layer.as_str()
            ),
            ("p", "m2", "q", "m2")
        );
        assert!(u.lacks[0].ruled_out, "{:?}", u.lacks);
        let ruled = u.ruled_out.expect("the pair ruled out");
        assert_eq!(ruled.items, ["p", "q"]);
        let layers: Vec<Vec<String>> = ruled
            .relations
            .iter()
            .map(|r| r.order.layers.clone())
            .collect();
        let shared: Vec<String> = ["m1", "m2", "m3"].map(String::from).to_vec();
        assert_eq!(layers, vec![shared; 4]);
        let p_below_q = &ruled.relations[1];
        assert_eq!(
            (
                p_below_q.order.items.clone(),
                p_below_q.order.direction.as_known()
            ),
            (
                vec!["p".to_string(), "q".to_string()],
                Some(request_testing::graph::spatial_order::Direction::BOTTOM_TO_TOP)
            )
        );
        assert!(
            p_below_q.conflict.rows[0].reason.ends_with(
                "0.31 um apart on m3 by Ledare's relaxed space, which allow_min_space(...) \
                 would let stand at the least"
            ),
            "{}",
            p_below_q.conflict.rows[0].reason
        );
    }

    pub(super) fn failed_request(m: &lowering::Request) -> RoomRequest {
        let req = request(m);
        let mut events = Vec::new();
        let Err(Stopped::Failed(failure)) = first(&req, Limits::DEFAULT, &mut events) else {
            panic!("pinned rows refuse the track");
        };
        let Failure::Constraint(failure) = *failure else {
            panic!("a constraint failure: {failure:?}");
        };
        RoomRequest {
            request: req,
            conflict: failure.conflict.expect("located conflict"),
            orders: failure.orders,
            crossings: failure.crossings.expect("discovery completed"),
        }
    }

    pub(super) fn room_of_request(room: &RoomRequest) -> Room {
        match room_of(room, Limits::DEFAULT, &mut traces::Untraced).expect("room request") {
            Lowered::Room(room) => *room,
            found => panic!("a room: {found:?}"),
        }
    }

    pub(super) fn least(room: &Room) -> Vec<i64> {
        assert!(
            room.conflict.is_none() && room.undetermined.is_none(),
            "{room:?}"
        );
        room.gaps
            .as_ref()
            .expect("recommended gaps")
            .iter()
            .map(|g| g.least)
            .collect()
    }

    pub(super) fn track_room(req: &Request) -> i64 {
        // Between the facing row edges the track needs its 1000 nm width
        // and m3's clearance on each side. No other shape limits this gap.
        let tech = rules(req).expect("rules");
        1000 + 2 * tech.space("m3", None).expect("m3 space")
    }

    fn call_counts(events: &[trace::Event]) -> (usize, usize) {
        use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
        events
            .iter()
            .fold((0, 0), |(metric, native), e| match e.kind {
                Some(
                    Kind::Model(_)
                    | Kind::Solve(_)
                    | Kind::Minimum(_)
                    | Kind::Anchored(_)
                    | Kind::Conflict(_),
                ) => (metric + 1, native),
                Some(Kind::Native(_)) => (metric, native + 1),
                _ => (metric, native),
            })
    }

    #[test]
    fn a_rooms_constraints_are_built_again_without_a_solve() {
        for frames in [false, true] {
            let mut m = held_request();
            move_upper(&mut m, 1800 - 400);
            // wide0's own mirror in y about the two broad pin windows
            // fixes its y to (-8000+12000)/2=2000. The straight track
            // shares that y. Its reflected sum survives every build,
            // so Constraints::solve cannot take the untraced
            // from_variable fast path. At the placed 1800 nm gap, the
            // differences alone are feasible (900<=wide.y<=1100);
            // only the sum makes the request fail, after metric entry.
            track_height(&mut m);
            if frames {
                framed(&mut m);
            }
            let room = failed_request(&m);
            // In frames this reaches room_made's second build, with
            // the failed pass's carried completed orders in its graph.
            assert!(!room.orders.is_empty());
            let req = &room.request;
            let tech = rules(req).expect("rules");
            let objects = req.objects.clone().unwrap_or_default();
            let (stated, _) = open_orders::stated_orders(req, &req.graph, &objects);
            let mut events = Vec::new();
            {
                let recorder = Recorder::new(metric::Native, &mut events);
                let built = room_made(
                    req,
                    &stated,
                    &req.pins,
                    req.objects.as_ref(),
                    &room.orders,
                    &room.crossings,
                    &[],
                    &tech,
                    &recorder,
                )
                .expect("reconstruction")
                .expect("constraints");
                let mut made = built.ordered.unwrap_or(built.base);
                assert!(made.added > 0);
                assert!(!made.constraints.sums().is_empty());
                made.constraints
                    .check_differences()
                    .expect("no early cycle refusal");
            }
            // Metric construction/queries and every native solve,
            // minimize and narrow call are counted. No event schedule
            // or payload is an expectation; the fixture rules out the
            // two untraced exits before metric entry, above.
            assert_eq!(call_counts(&events), (0, 0), "frames={frames}");
            let found = room_of_request(&room);
            // Track top=2000+500; upper's facing edge must clear it by
            // m3 space. Subtract the lower row's 100 nm envelope top.
            assert_eq!(
                least(&found),
                [2400 + tech.space("m3", None).expect("space")]
            );
            assert_eq!(found.framed, frames);
            // Positive control: an actual solve on this request enters
            // both the metric and native counters, even though it fails.
            let mut events = Vec::new();
            let _ = first(req, Limits::DEFAULT, &mut events);
            let (metric, native) = call_counts(&events);
            assert!(metric > 0 && native > 0);
        }
    }

    /// wide0 its own mirror in y about the two broad pin windows
    /// (`a_rooms_constraints_are_built_again_without_a_solve`): a reflected
    /// sum, which the metric solves.
    fn track_height(m: &mut lowering::Request) {
        m.graph
            .get_or_insert_default()
            .correspondences
            .push(graph::Correspondence {
                name: "track height".into(),
                pairs: vec![graph::Pair {
                    first: "wide0".into(),
                    second: "wide0".into(),
                    ..Default::default()
                }],
                about: buffa::MessageField::some(graph::Pair {
                    first: "wide0".into(),
                    second: "wide1".into(),
                    ..Default::default()
                }),
                transform: buffa::EnumValue::from(graph::correspondence::Transform::MIRROR_Y),
                ..Default::default()
            });
    }

    pub(crate) fn move_upper(m: &mut lowering::Request, by: i64) {
        let native = native(m);
        native.rows[0].offset += by;
        let envelope = native.rows[0].envelope.get_or_insert_default();
        envelope.y0 += by;
        envelope.y1 += by;
        let r = native.objects[0].rect.get_or_insert_default();
        r.y0 += by;
        r.y1 += by;
        m.objects.get_or_insert_default().objects = native.objects.clone();
    }

    #[test]
    fn a_metrics_conflict_keeps_the_parts_that_its_rows_need_and_names_them() {
        // The track held at its mirrored height at the placed 1800 nm gap,
        // where the metric's solve fails (`track_height`), its request
        // giving a part of its own to each routing object and point that
        // the conflict of the request without parts names, and one to a
        // name of nothing (lowering.proto's `Parts`): its narrowing ends,
        // and keeps the parts of the rows that it narrows to, each needed
        // with the others, as a part that the rows' narrowing kept no row
        // of would leave rows that can't hold without it; and none of
        // nothing. The request without parts names none
        // (decisions/routing.md, "A conflict's narrowing drops a drawing's
        // frames, then its items, ...").
        let conflict = |m: &lowering::Request| -> metric::Conflict {
            let found = first(&request(m), Limits::DEFAULT, &mut Vec::new());
            let Err(Stopped::Failed(f)) = found else {
                panic!("a conflict: {found:?}")
            };
            let Failure::Constraint(c) = *f else {
                panic!("a conflict: {f:?}")
            };
            c.conflict.expect("its rows")
        };
        let mut plain = held_request();
        move_upper(&mut plain, 1800 - 400);
        track_height(&mut plain);
        let without = conflict(&plain);
        assert!(without.parts.is_empty(), "{without:?}");
        assert!(without.stopped.is_empty(), "{without:?}");
        let mut named: BTreeSet<String> = BTreeSet::new();
        for row in &without.rows {
            named.extend(row.names.iter().cloned());
            named.extend(
                row.terms
                    .iter()
                    .map(|(n, _)| metric::point_of(n).0.to_string()),
            );
        }
        let mut m = plain.clone();
        let mut parts: Vec<lowering::Part> = named
            .iter()
            .map(|name| lowering::Part {
                name: format!("the part of {name}"),
                members: vec![name.clone()],
                ..Default::default()
            })
            .collect();
        parts.push(lowering::Part {
            name: "the part of nothing".into(),
            members: vec!["no name of the graph's".into()],
            ..Default::default()
        });
        m.parts.get_or_insert_default().levels = vec![lowering::PartLevel {
            parts,
            ..Default::default()
        }];
        let found = conflict(&m);
        assert!(found.stopped.is_empty(), "{found:?}");
        let given = request(&m).parts;
        let members = given.members();
        let touched: BTreeSet<String> = found
            .rows
            .iter()
            .flat_map(|row| members[0].of_row(row))
            .map(|p| given.levels[0][p].name.clone())
            .collect();
        assert!(!touched.is_empty(), "{found:?}");
        assert_eq!(found.parts.len(), 1, "{found:?}");
        assert!(found.parts[0].needed, "{found:?}");
        let kept: BTreeSet<String> = found.parts[0].kept.iter().cloned().collect();
        assert_eq!(kept, touched);
        assert!(!kept.contains("the part of nothing"));
    }

    #[test]
    fn each_entry_holds_every_metric_to_its_limits() {
        // The track held at its mirrored height, which the metric solves
        // (`track_height`), at the placed 1800 nm gap, where it fails: a
        // first request, the room of its failure and the room that it
        // needs each build metrics, every one of which, of every pass and
        // of the room's solves, is held to the limits that its entry is
        // given (`RAISED`), as its `model` event says, where an entry
        // whose solver kept a build's limits would hold them to those.
        let mut m = held_request();
        move_upper(&mut m, 1800 - 400);
        track_height(&mut m);
        let room = failed_request(&m);
        for entry in ["first", "room_of", "needed_room"] {
            let mut events = Vec::new();
            let _ = match entry {
                "first" => first(&request(&m), RAISED, &mut events),
                "room_of" => room_of(&room, RAISED, &mut events),
                _ => needed_room(&request(&m), RAISED, &mut events),
            };
            let held = models_held(&events);
            assert!(!held.is_empty(), "{entry}");
            assert!(held.iter().all(|l| *l == RAISED), "{entry}: {held:?}");
        }
    }

    #[test]
    fn a_lone_frames_room_is_its_stacks() {
        // The 1000 nm m3 track between the two rows, pinned 400 nm apart,
        // which the track's room doesn't fit: as a stack, its first request
        // fails, and its room's gap is the track's width and m3's space on
        // each side (`track_room`). The same rows in frame L alone: the
        // room's build reads the frame's span, through the order
        // completion, but never optimizes it, so it takes what a pass that
        // optimizes the span refuses (row_places.rs's `span_held`); its
        // room, of the same conflict, is the stack's gap, in frame L. A
        // refusal of the lone frame wherever its span is built would refuse
        // the room.
        let failed = failed_request(&track_request());
        let expected = track_room(&failed.request);
        assert_eq!(least(&room_of_request(&failed)), [expected]);
        let mut m = track_request();
        let native = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        for r in &mut native.rows {
            r.frame = "L".into();
        }
        let envelope = rect(-3000, 0, 5000, 600);
        native.frames.push(placed::Frame {
            name: "L".into(),
            rows: vec!["upper".into(), "lower".into()],
            envelope: buffa::MessageField::some(envelope.clone()),
            extent: buffa::MessageField::some(envelope),
            ..Default::default()
        });
        native.align = buffa::MessageField::some(placed::Align {
            align: Some(placed::__buffa::oneof::align::Align::Side(
                buffa::EnumValue::from(placed::align::Side::TOP),
            )),
            ..Default::default()
        });
        let lone = RoomRequest {
            request: request(&m),
            ..failed
        };
        let room = room_of_request(&lone);
        assert!(room.framed, "{room:?}");
        let gaps: Vec<(&str, &str, &str, i64)> = room
            .gaps
            .as_ref()
            .expect("determined gaps")
            .iter()
            .map(|g| {
                (
                    g.upper.as_str(),
                    g.lower.as_str(),
                    g.frame.as_str(),
                    g.least,
                )
            })
            .collect();
        assert_eq!(gaps, [("upper", "lower", "L", expected)]);
    }

    #[test]
    fn a_stack_rooms_rows_of_two_frames_are_refused() {
        // The track's failed request, its rows given with no frames, a row
        // base 400 nm below lower (y -500 to -400), and each row's frame
        // `frames`: the room's solve frees every row but base, as one
        // stack, and takes each two neighbours as a gap with its statement,
        // but the rows' gaps, which `stated` lists, pair only neighbours of
        // one frame (`Rows::adjacent`). Rows of one frame, f: one stack,
        // two gaps, upper to lower pinned at 400 nm, which the track can't
        // stand in, so the room frees it to the track's room, and lower to
        // base free, at least as placed, 400 nm, as nothing stands between
        // them; each with its own statement, pinned and free.
        let failed = failed_request(&track_request());
        let expected = track_room(&failed.request);
        let room_of_rows = |frames: &[&str], stated: Vec<placed::Gap>| {
            let mut m = track_request();
            let native = m
                .placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default();
            native.rows.push(placed::Row {
                name: "base".into(),
                offset: -500,
                envelope: buffa::MessageField::some(rect(-3000, -500, 5000, -400)),
                ..Default::default()
            });
            native.rows.truncate(frames.len());
            for (r, frame) in native.rows.iter_mut().zip(frames) {
                r.frame = frame.to_string();
            }
            // Each gap's least, its rows' offsets 500 nm apart as placed,
            // one for each gap that `stated` lists.
            native.least = vec![500; stated.len()];
            native.stated = stated;
            let asked = RoomRequest {
                request: request(&m),
                ..failed.clone()
            };
            room_of(&asked, Limits::DEFAULT, &mut traces::Untraced)
        };
        let Ok(Lowered::Room(room)) =
            room_of_rows(&["f", "f", "f"], vec![gap(400, false), gap(100, true)])
        else {
            panic!("a room of rows of one frame");
        };
        let gaps: Vec<(&str, &str, i64, i64, bool)> = room
            .gaps
            .as_ref()
            .expect("determined gaps")
            .iter()
            .map(|g| {
                (
                    g.upper.as_str(),
                    g.lower.as_str(),
                    g.placed,
                    g.least,
                    g.free,
                )
            })
            .collect();
        assert_eq!(
            gaps,
            [
                ("upper", "lower", 400, expected, false),
                ("lower", "base", 400, 400, true),
            ]
        );
        // Upper of frame L above lower and base of R: one gap, lower to
        // base, free. Freed as one stack, upper to lower would take that
        // gap's statement and lower to base none, left out; and two rows,
        // upper of L above lower of R, which list no gap, pinned each as a
        // list of each pinned is, would report a gap between two frames'
        // rows, which no statement of the layout's gives. Refused where the
        // room's solve frees them as one stack (least_gaps.rs's
        // `lowest_room`), as the solve refuses them where it optimizes
        // their span, naming the first two neighbours of two frames. A
        // refusal of any frame's name but '' would refuse f; one only where
        // `stated` lists gaps would take the two rows.
        let said = "refused REQUEST: rows upper and lower are in frames 'L' and 'R', where no \
                    frames stand: the solve moves the rows as one stack, whose gaps pair \
                    neighbours of one frame";
        for (frames, stated) in [
            (&["L", "R", "R"][..], vec![gap(100, true)]),
            (&["L", "R"][..], Vec::new()),
        ] {
            let (readable, _) = outcome(room_of_rows(frames, stated));
            assert_eq!(readable, said, "{frames:?}");
        }
    }

    #[test]
    fn held_and_completed_own_orders_give_the_same_room_at_its_rebuilt_gaps() {
        let mut m = held_request();
        let failed = failed_request(&m);
        let expected = track_room(&failed.request);
        assert_eq!(least(&room_of_request(&failed)), [expected]);
        move_upper(&mut m, expected - 400);
        let req = request(&m);
        let Lowered::Drawn(drawn) =
            first(&req, Limits::DEFAULT, &mut traces::Untraced).expect("draws at its room")
        else {
            panic!("pinned drawing");
        };
        let completed: Vec<_> = drawn
            .orders
            .iter()
            .filter(|o| {
                o.items.iter().map(String::as_str).collect::<BTreeSet<_>>()
                    == BTreeSet::from(["w", "v"])
            })
            .cloned()
            .collect();
        // w's source window lies below v's window, while n0 reaches
        // -9500 and overlaps v's [-9860,-9540] window in y. The completion
        // must exclude w's end pad from this below-order; that pad stands
        // far to v's right and is separated from it horizontally.
        assert_eq!(completed.len(), 1);
        assert!(completed[0].own);
        assert_eq!(completed[0].items, ["w", "v"]);
        assert_eq!(
            completed[0].direction.as_known(),
            Some(graph::spatial_order::Direction::BOTTOM_TO_TOP)
        );
        assert_eq!(completed[0].layers, ["m2"]);
        m.graph.get_or_insert_default().orders.extend(completed);
        // Rebuild from the original 400 nm gap, now free. Keeping the
        // placement at expected with a pinned declaration would impose
        // the claimed minimum even if rebuilding lost the track's space.
        move_upper(&mut m, 400 - expected);
        native(&mut m).stated[0].gap = Some(placed::__buffa::oneof::gap::Gap::AtLeast(400));
        // Build the completed graph through the public entry that holds
        // it as the draw pass does, deriving the room again from below.
        let Lowered::Room(room) = needed_room(&request(&m), Limits::DEFAULT, &mut traces::Untraced)
            .expect("completed graph's room")
        else {
            panic!("native room");
        };
        assert_eq!(least(&room), [expected]);
        assert_eq!(room.gaps.as_ref().expect("gap")[0].placed, 400);
    }

    /// The same two rows, now with two 1000 x 200 nm matched channels in
    /// the upper row, and no m3 row obstacle to obscure the gate keep-off.
    fn gate_request() -> lowering::Request {
        let mut m = track_request();
        let native = native(&mut m);
        native.rows[0].envelope.get_or_insert_default().y1 = 1500;
        native.objects[0].rect.get_or_insert_default().y1 = 1500;
        for o in &mut native.objects {
            o.layers = vec!["m2".into()];
        }
        m.objects.get_or_insert_default().objects = native.objects.clone();
        // A wide m2 track supplies a decide-pass failure at the pinned
        // gap. All gate tests can also remove it to isolate discovery.
        m.graph.get_or_insert_default().segments[0].layer = "m2".into();
        for p in &mut m.pins {
            p.shape.get_or_insert_default().layer = "m2".into();
        }
        let Some(module::Body::Netlist(netlist)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            unreachable!("netlist");
        };
        for (name, x, d) in [("M1", -1500, "d1"), ("M2", 500, "d2")] {
            netlist.devices.push(Device {
                name: name.into(),
                kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                    d: d.into(),
                    g: "g".into(),
                    s: "s".into(),
                    b: "b".into(),
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            });
            for s in [
                shape("diff", "", rect(x, 800, x + 1000, 1000)),
                shape("poly", "g", rect(x, 700, x + 1000, 1100)),
                shape("diff", "s", rect(x - 200, 800, x, 1000)),
                shape("diff", d, rect(x + 1000, 800, x + 1200, 1000)),
            ] {
                let native = m
                    .placed
                    .get_or_insert_default()
                    .native_rows
                    .get_or_insert_default();
                native.owners.push(placed::Owner {
                    shape: i32::try_from(native.shapes.len()).expect("few shapes"),
                    row: "upper".into(),
                    ..Default::default()
                });
                native.shapes.push(s.clone());
                m.placed.get_or_insert_default().shapes.push(s);
            }
        }
        let Some(module::Body::Netlist(netlist)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            unreachable!("netlist");
        };
        netlist.intents.push(Intent {
            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                members: vec!["M1".into(), "M2".into()],
                geometry: vec![buffa::EnumValue::from(
                    match_group::Geometry::EQUAL_METAL_COVERAGE,
                )],
                ..Default::default()
            }))),
            ..Default::default()
        });
        m.graph
            .get_or_insert_default()
            .same_metals
            .push(graph::SameMetal {
                name: "equal".into(),
                members: vec!["M1".into(), "M2".into()],
                coverage: buffa::EnumValue::from(graph::same_metal::Coverage::EQUAL),
                ..Default::default()
            });
        m
    }

    fn absolute_column(m: &mut lowering::Request, name: &str, x: i64) {
        for (suffix, y) in [("p", 200), ("q", 1600)] {
            let n = format!("{name}{suffix}");
            m.pins.push(request_pin(
                &n,
                shape("m3", "x", rect(x, y, x + 400, y + 400)),
            ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(&n, &n, NativeArea::OFF));
        }
        m.graph.get_or_insert_default().segments.push(segment(
            name,
            "m3",
            &format!("{name}p"),
            &format!("{name}q"),
            UP,
            0,
            false,
        ));
    }

    fn without_track(m: &mut lowering::Request) {
        m.graph.get_or_insert_default().segments.remove(0);
        m.graph.get_or_insert_default().orders.clear();
        m.graph.get_or_insert_default().nodes.drain(..2);
        m.pins.drain(..2);
    }

    /// Put the pair in the left frame, beside one inert 100 nm row.
    /// Bottom alignment leaves upper free to move, as in the plain stack.
    fn framed(m: &mut lowering::Request) {
        let rows = native(m);
        let top = rows.rows.iter().map(|r| r.envelope.y1).max().expect("rows");
        for r in &mut rows.rows {
            r.frame = "left".into();
        }
        rows.rows.push(placed::Row {
            name: "other".into(),
            frame: "right".into(),
            envelope: buffa::MessageField::some(rect(10000, 0, 10100, 100)),
            ..Default::default()
        });
        for (name, offset, names, envelope) in [
            (
                "left",
                0,
                vec!["upper".into(), "lower".into()],
                rect(-3000, 0, 5000, top),
            ),
            (
                "right",
                10000,
                vec!["other".into()],
                rect(10000, 0, 10100, 100),
            ),
        ] {
            rows.frames.push(placed::Frame {
                name: name.into(),
                rows: names,
                offset,
                envelope: buffa::MessageField::some(envelope.clone()),
                extent: buffa::MessageField::some(envelope),
                ..Default::default()
            });
        }
        rows.frame_gaps.push(gap(5000, true));
        rows.align = buffa::MessageField::some(placed::Align {
            align: Some(placed::__buffa::oneof::align::Align::Side(
                buffa::EnumValue::from(placed::align::Side::BOTTOM),
            )),
            ..Default::default()
        });
    }

    #[test]
    fn a_crossing_proved_only_on_pinned_rows_is_kept_off_in_the_room() {
        let mut m = gate_request();
        without_track(&mut m);
        absolute_column(&mut m, "a", -1400);
        let failed = failed_request(&m);
        assert!(failed.crossings.is_empty());
        let room = room_of_request(&failed);
        // A pinned column spans the gates, but freeing upper lets that
        // band move past its absolute ends, so it is not a crossing.
        // At x inside M1 only, horizontal keep-off is impossible. Its
        // top end must be at least 1600+width/2, so its top cap reaches
        // 1600+width; upper's gate bottom is U+300. Hence U>=1300+width
        // and the envelope gap is U-100 >= 1200+width.
        let width = rules(&failed.request)
            .expect("rules")
            .width("m3")
            .expect("width");
        assert_eq!(least(&room), [1200 + width]);
    }

    #[test]
    fn a_failed_room_carries_only_the_track_anchored_across_the_gate_band() {
        let mut m = gate_request();
        without_track(&mut m);
        absolute_column(&mut m, "a", -1400);
        for (name, x) in [("cp", -2200), ("cq", 1800)] {
            m.pins.push(request_pin(
                name,
                shape("m3", "x", rect(x, 700, x + 400, 1100)),
            ));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        m.graph
            .get_or_insert_default()
            .segments
            .push(segment("c", "m3", "cp", "cq", RIGHT, 0, false));
        for frames in [false, true] {
            let mut m = m.clone();
            if frames {
                framed(&mut m);
            }
            let room = failed_request(&m);
            // c's ends move with upper and stand beyond both gates in x.
            // a's ends do not move, so only c crosses at every placement.
            assert_eq!(
                room.crossings,
                BTreeSet::from([Crossing {
                    owner: "c".into(),
                    layer: "m3".into(),
                    band: results::Band {
                        statement: "equal".into(),
                        row: "$row.upper".into(),
                        y0: 300,
                        y1: 500,
                        frame: if frames {
                            "$frame.left".into()
                        } else {
                            "$zero".into()
                        },
                    },
                }])
            );
            // c covers both 1000 x 200 nm gates alike; a must stay off.
            // Rediscovering on pinned rows would classify a as crossing
            // too, although moving the rows invalidates that crossing.
            // Both single-frame and framed rooms hold the forced completed
            // order c above a. c's highest permitted centre is U+450, so its
            // bottom is at most U+300. Above a's cap at 1900 with 300 nm of
            // m3 space requires U>=1900: the gap is 1800 nm.
            assert_eq!(room.orders.len(), 1);
            let held = &room.orders[0];
            assert_eq!(held.items, ["a", "c"]);
            assert_eq!(
                held.direction.as_known(),
                Some(graph::spatial_order::Direction::BOTTOM_TO_TOP)
            );
            assert_eq!(held.layers, ["m3"]);
            assert!(held.own);
            let found = room_of_request(&room);
            assert_eq!(least(&found), [1800]);
            assert_eq!(found.framed, frames);
            if frames {
                assert_eq!(found.frames[0].least, 5000);
            }
        }
    }

    #[test]
    fn a_failed_decide_carries_its_empty_crossings_into_the_single_cut_room() {
        let mut m = gate_request();
        m.rules = buffa::MessageField::some(request_testing::descriptor("gf180mcuD"));
        for (name, layer, r) in [
            ("p", "m2", rect(-2000, 850, 2000, 1130)),
            ("q", "m3", rect(5000, -8000, 5600, 12000)),
        ] {
            m.pins.push(request_pin(name, shape(layer, "x", r)));
            m.graph
                .get_or_insert_default()
                .nodes
                .push(pin(name, name, NativeArea::OFF));
        }
        let g = m.graph.get_or_insert_default();
        g.nodes.push(via("v", "m2", "m3", Some("p"), None));
        g.segments
            .push(segment("out", "m3", "v", "q", RIGHT, 0, false));
        let req = request(&m);
        let tech = rules(&req).expect("rules");
        let how = How {
            dry: true,
            build_only: true,
            free_gaps: true,
            ..How::default()
        };
        let assembly::Lowered::Built(single) = assembly::lower(
            &req,
            &req.graph,
            &req.pins,
            req.objects.as_ref(),
            &how,
            &tech,
            metric::Native,
            &|_| {},
        )
        .expect("one-cut build") else {
            panic!("built");
        };
        // At one cut, gf180's m2 pad (260+2*10=280 nm) is fixed in p's
        // 280 nm height, while its x end enclosure widens the pad to 380.
        // Its bottom is 850, overlapping the gates by 150 nm.
        // Across all cut rooms the pads' ends can move, so that overlap
        // is no longer fixed. The horizontal out wire's free left end
        // fixes no x overlap with the gates either.
        assert!(
            single.crossed.iter().any(|c| c.owner == "v"),
            "{:?}",
            single.crossed
        );
        let failed = failed_request(&m);
        assert!(failed.crossings.is_empty(), "{:?}", failed.crossings);
        let mut untraced = traces::Untraced;
        let rebuilt = single_room(
            &failed.request,
            &failed.request.graph,
            &failed.request.pins,
            failed.request.objects.as_ref(),
            &[],
            &[],
            &failed.crossings,
            &tech,
            &Recorder::new(metric::Native, &mut untraced),
        )
        .expect("single-cut reconstruction")
        .expect("rebuilt constraints");
        // The one-cut discovery above found v. Reconstruction must use
        // the decide pass's supplied empty set instead of rediscovering
        // that one-cut crossing; both policies permit the same room.
        assert_eq!(rebuilt.crossed, failed.crossings);
        let found = room_of_request(&failed);
        // Keeping v and out right of both gates is possible, so the only
        // extra room is for wide: 1000 nm plus m2 clearance either side.
        let expected = 1000 + 2 * tech.space("m2", None).expect("space");
        assert_eq!(least(&found), [expected]);
        // With that gap free, the public needed-room entry discovers the
        // same all-room crossing set and must give the same minimum.
        native(&mut m).stated[0].gap = Some(placed::__buffa::oneof::gap::Gap::AtLeast(400));
        let Lowered::Room(needed) =
            needed_room(&request(&m), Limits::DEFAULT, &mut traces::Untraced).expect("needed room")
        else {
            panic!("native room");
        };
        assert_eq!(least(&needed), [expected]);
    }

    #[test]
    fn room_of_honors_stated_two_cuts_on_a_pinned_gap_even_with_widen() {
        // Two rows (`upper` and `lower`) on m2 separated by a pinned gap that
        // fits a 1-cut via `v` (m2-m3), plus a third row (`lowest`) below with
        // a free gap. Stating `two_cuts(v, Y)` makes `v`'s m2 pad taller so
        // the pinned gap is too small. Plain-graph `room_of` must honor the
        // stated two-cut pad and report the exact wider gap needed between
        // `upper` and `lower` (and under `widen = true` must not short-circuit
        // on holding the pinned gap while widening the unrelated free gap).
        let mut native = placed::Rows::default();
        for (name, y) in [("upper", 1700), ("lower", 500), ("lowest", 0)] {
            let envelope = rect(-2000, y, 2000, y + 100);
            native.rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(envelope.clone()),
                ..Default::default()
            });
            native.objects.push(placed::Object {
                name: format!("row.{name}"),
                row: name.into(),
                rect: buffa::MessageField::some(envelope),
                layers: vec!["m2".into()],
                role: buffa::EnumValue::from(placed::object::Role::BOUND),
                ..Default::default()
            });
        }
        native.least = vec![200, 200];
        native.stated = vec![gap(1100, false), gap(0, true)];
        let mut m = frames_request(native.clone());
        m.rules = buffa::MessageField::some(request_testing::descriptor("gf180mcuD"));
        m.widen = true;
        m.objects.get_or_insert_default().objects = native.objects;
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        })));
        for (name, layer, x) in [("p", "m2", -1200), ("q", "m3", 1200)] {
            m.pins.push(request_pin(
                name,
                shape(layer, "x", rect(x, -2000, x + 400, 4000)),
            ));
        }
        let g = m.graph.get_or_insert_default();
        g.nodes.extend([
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("v", "m2", "m3", None, None),
        ]);
        g.segments.extend([
            segment("s2", "m2", "p", "v", RIGHT, 0, false),
            segment("s3", "m3", "v", "q", RIGHT, 0, false),
        ]);
        g.orders
            .push(order(&["row.upper", "v", "row.lower"], false));

        // Without two_cuts(Y), 1 cut (or two_x) fits cleanly at the pinned 1100 nm gap.
        assert!(
            matches!(
                first(&request(&m), Limits::DEFAULT, &mut traces::Untraced),
                Ok(Lowered::Drawn(_))
            ),
            "1-cut / two_x fits at 1100 nm"
        );

        // Stating two_cuts(v, Y) makes the pinned 1100 nm gap too small.
        m.stated.push(statements_rust_proto::ledare::Statement {
            kind: Some(statements_rust_proto::ledare::statement::Kind::TwoCuts(
                Box::new(statements_rust_proto::ledare::TwoCuts {
                    at: vec!["v".into()],
                    along: statements_rust_proto::ledare::two_cuts::Axis::Y.into(),
                    ..Default::default()
                }),
            )),
            ..Default::default()
        });
        let failed = failed_request(&m);
        assert!(
            failed.conflict.rows.iter().any(|r| {
                r.source == conflicts::row_gap_source("", "upper", "lower")
                    && r.reason == "upper above lower as placed (1100 nm), pinned"
            }),
            "{:?}",
            failed.conflict.rows
        );
        let found = room_of_request(&failed);
        let gaps = found.gaps.as_ref().expect("determined gaps");
        assert_eq!(gaps.len(), 2);
        assert!(
            gaps[0].least > 1100 && !gaps[0].free,
            "upper-to-lower pinned gap must widen for two_y cuts: {gaps:?}"
        );
        assert_eq!(
            gaps[1].least, gaps[1].placed,
            "unrelated free gap stays unchanged: {gaps:?}"
        );
        let needed_gap = gaps[0].least;
        // Moving `upper` to the exact recommended gap lets `first` draw; 5 nm
        // nearer still conflicts.
        let mut exact = m.clone();
        move_upper(&mut exact, needed_gap - 1100);
        exact
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .stated[0] = gap(needed_gap, false);
        assert!(
            matches!(
                first(&request(&exact), Limits::DEFAULT, &mut traces::Untraced),
                Ok(Lowered::Drawn(_))
            ),
            "exact recommended gap {needed_gap} nm must draw"
        );
        let mut nearer = m.clone();
        move_upper(&mut nearer, needed_gap - 5 - 1100);
        nearer
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .stated[0] = gap(needed_gap - 5, false);
        assert!(
            matches!(
                first(&request(&nearer), Limits::DEFAULT, &mut traces::Untraced),
                Err(Stopped::Failed(f)) if matches!(*f, Failure::Constraint(_))
            ),
            "5 nm nearer than {needed_gap} nm must still conflict"
        );
    }
}

#[test]
fn a_drawings_single_cuts_are_held_to_the_single_cut_pass() {
    // `drew_checked` on proofs/single_cuts_tests.rs's hand-made drawing on
    // sky130A, via v's one cut joining a's m1 and m2: where the single-cut
    // pass's targets count v, it is drawn as it is; where they don't, a fault
    // of the lowering's own (`proofs::check_single_cuts`), which the drawing
    // raises before what statements of cuts name.
    let mut m = request_testing::first("sky130A");
    m.placed.get_or_insert_default().shapes.clear();
    let req = request(&m);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let shape = |layer: &str, r: (i64, i64, i64, i64)| {
        Shape::new(layer, geometry::Rect::new(r.0, r.1, r.2, r.3), "a")
    };
    let mut nodes: Ordered<String, Node> = Ordered::new();
    nodes.insert(
        "v".into(),
        request_testing::via("v", "m1", "m2", None, None),
    );
    let drawn = Drawn {
        points: Vec::new(),
        shapes: vec![
            ("v".into(), shape("m1", (0, 0, 400, 400))),
            ("v".into(), shape("m2", (0, 0, 400, 400))),
            ("v".into(), shape("via1", (100, 100, 250, 250))),
        ],
        constraints: 0,
        runs: Vec::new(),
        access_bounds: Vec::new(),
        orders: Vec::new(),
        pins: Vec::new(),
        to_edges: Vec::new(),
        meeting: Vec::new(),
        kept: Vec::new(),
        cuts_kept: Vec::new(),
        vias_found: BTreeSet::new(),
        named_cuts: Vec::new(),
        single_vias: Vec::new(),
        orders_found: Vec::new(),
        end_rooms: Vec::new(),
        discovery: Discovery::default(),
        objective: Default::default(),
        decided: None,
        decided_points: Vec::new(),
        work: Default::default(),
        choices: Default::default(),
    };
    let counted: Ordered<String, BTreeSet<String>> = {
        let mut found = Ordered::new();
        found.insert("v".to_string(), BTreeSet::from(["via1".to_string()]));
        found
    };
    let held = drew_checked(
        &req,
        &req.graph,
        &req.pins,
        &drawn,
        &nodes,
        &counted,
        &BTreeSet::new(),
        &tech,
    )
    .expect("held");
    assert_eq!(held.shapes, drawn.shapes);
    assert_eq!(
        drew_checked(
            &req,
            &req.graph,
            &req.pins,
            &drawn,
            &nodes,
            &Ordered::new(),
            &BTreeSet::new(),
            &tech,
        )
        .map(|_| ()),
        Err(Stopped::Failed(Box::new(Failure::Refused {
            kind: RefusedKind::Fault,
            text: "pair: the connections by one cut that the lowering drew aren't those that its \
                   solve counted, a fault of the lowering: v (via1), which the single-cut pass \
                   didn't give"
                .into(),
        })))
    );

    // `drew_checked` also runs independent post-draw bound-line verification and turns any
    // mismatch or missing support into a lowering `Fault`.
    let mut bad_bound = req.clone();
    bad_bound.placed.bound_lines.push(request::BoundLine {
        label: "pin_check".into(),
        axis: request::LineAxis::Y,
        at_nm: 100,
        source: request::LineSource::Single(request::LineTerm::Placed(request::PlacedLine {
            row: String::new(),
            frame: String::new(),
            local_quarter_nm: 420, // 105 nm != 100 nm
            source_id: String::new(),
        })),
    });
    let fault = drew_checked(
        &bad_bound,
        &bad_bound.graph,
        &bad_bound.pins,
        &drawn,
        &nodes,
        &counted,
        &BTreeSet::new(),
        &tech,
    )
    .expect_err("drew_checked must reject mismatched bound line with Fault");
    match fault {
        Stopped::Failed(ref failure) => match failure.as_ref() {
            Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            } => {
                assert!(
                    text.contains("bound-line verification failed")
                        && text.contains("pin_check")
                        && text.contains("105 nm"),
                    "unexpected fault text: {text}"
                );
            }
            other => panic!("expected Fault, got {other:?}"),
        },
    }
}

#[test]
fn a_rooms_builds_go_on_only_past_a_conflict_and_end_at_any_other_failure() {
    // What a room's build gives of each failure of a lowering's
    // (`room_failed`: `build`, `single_room`; `crossings_failed`:
    // `discovery_crossings`, whose single-cut pass solves): a conflict, the
    // one failure that more room could cure, which the build goes on past,
    // with the crossings that the conflict carries in the crossings'
    // discovery; any other failure ends the room's entry with it, as
    // `failed` makes the program's result of it, where every failure but a
    // work limit, a conflict whose text can't be written, the rules' and a
    // cell's went on (decisions/routing.md, "A room's search and
    // its builds go on only past a conflict of the constraints, ...").
    // What the caller's side said of a room's refusal went with
    // room_of_test.py's `UnwritableTest` (layout_in_rust step 17, L4).
    let said = "a conflict's factors add up to an excess past a float's range in um, in which \
                its text says it";
    let crossing = Crossing {
        owner: "c".into(),
        layer: "m3".into(),
        band: results::Band {
            statement: "equal".into(),
            row: "$row.upper".into(),
            y0: 300,
            y1: 500,
            frame: "$zero".into(),
        },
    };
    for crossings in [None, Some(BTreeSet::from([crossing]))] {
        let conflict = assembly::Error::Constraint {
            error: metric::Error::held(metric::Held::OffGrid, "a off the grid"),
            orders: Vec::new(),
            crossings: crossings.clone(),
            unheld: None,
        };
        assert_eq!(room_failed(conflict.clone()), Ok(()));
        assert_eq!(crossings_failed(conflict), Ok(crossings));
    }
    // A conflict whose text can't be written, refused where its error is
    // made (`metric::Error::of`), is a refusal of the request like any:
    // the refusal in its words, of kind REQUEST.
    let unwritable = assembly::Error::from(metric::Error::Refused(said.into()));
    assert_eq!(unwritable, assembly::Error::Layout(said.into()));
    assert_eq!(failed(unwritable.clone(), Pass::Draw), refused(said.into()));
    assert_eq!(room_failed(unwritable.clone()), Err(refused(said.into())));
    assert_eq!(crossings_failed(unwritable), Err(refused(said.into())));
    let fault = "the metric solver failed: a test: a fault of the solver, not contradictory \
                 geometry";
    let limited = Limited {
        what: "the wire length".into(),
        limit: Limit::Work(10.0),
        spent: vec![Spent {
            call: work::Call::Solve,
            calls: 1,
            units: 10.0,
        }],
    };
    for (error, failure) in [
        (
            assembly::Error::Layout("a refusal".into()),
            Failure::Refused {
                kind: RefusedKind::Request,
                text: "a refusal".into(),
            },
        ),
        (
            assembly::Error::Geometry("undetermined".into()),
            Failure::Refused {
                kind: RefusedKind::Geometry,
                text: "undetermined".into(),
            },
        ),
        (
            assembly::Error::Metric(metric::Error::Fault(fault.into())),
            Failure::Refused {
                kind: RefusedKind::Fault,
                text: fault.into(),
            },
        ),
        (
            assembly::Error::Metric(metric::Error::Unanchored(vec!["a.y".into()])),
            Failure::Unanchored(vec!["a.y".into()]),
        ),
        (
            assembly::Error::Metric(metric::Error::BoxDependent(vec!["a.y".into()])),
            Failure::BoxDependent(vec!["a.y".into()]),
        ),
        (
            // A work limit of the room's, whichever pass its build makes
            // again.
            assembly::Error::Metric(metric::Error::WorkLimit(Box::new(limited.clone()))),
            Failure::WorkLimit {
                pass: Pass::Room,
                limited: limited.clone(),
                open: None,
            },
        ),
        (
            assembly::Error::Cell("a finished cell".into()),
            Failure::Invalid {
                kind: InvalidKind::CellError,
                text: "a finished cell".into(),
            },
        ),
        (
            assembly::Error::Rules(tech::Error::Rules("no rules".into())),
            Failure::Invalid {
                kind: InvalidKind::TechError,
                text: "no rules".into(),
            },
        ),
    ] {
        let stopped = Err(Stopped::Failed(Box::new(failure)));
        assert_eq!(room_failed(error.clone()), stopped, "{error:?}");
        assert_eq!(
            crossings_failed(error.clone()).map(|_| ()),
            stopped,
            "{error:?}"
        );
    }
    // The entries' answer of the room's search (`room_given`, of
    // `lowest_room` in `needed_room` and of `reported` in `room_of`): the
    // search's refusal, which least_gaps_tests.rs's chain makes it give, is
    // the refusal, not "no room"; a room that the search finds is it; and a
    // search that finds none is no room.
    let found = least_gaps::Failed::Metric(metric::Error::Refused(said.into()));
    assert_eq!(room_stopped(found.clone()), refused(said.into()));
    match room_given(Err(found)) {
        Err(stopped) => assert_eq!(stopped, refused(said.into())),
        Ok(_) => panic!("the search's refusal gave an answer"),
    }
    assert!(matches!(room_given(Ok(None)), Ok(Lowered::NoRoom)));
    let room = Room {
        gaps: Some(Vec::new()),
        of: String::new(),
        conflict: None,
        frames: Vec::new(),
        framed: false,
        undetermined: None,
    };
    assert!(matches!(room_given(Ok(Some(room))), Ok(Lowered::Room(_))));
}

#[test]
fn a_work_limit_the_budget_run_out_and_a_fault_are_failures_of_their_own() {
    // What the metric raises that no small request reaches at a build's
    // limits, as `failed` makes the result's failure of it (lowering.proto's
    // WorkLimit and Refused): a solve's work limit and the budget run out,
    // each its record whole, what met which limit and what the calls spent,
    // in the pass that `failed` is given, each of the four, which the
    // metric doesn't know; a fault, a refusal of kind FAULT, of its words.
    // The records differ in each field, so that a `failed` that kept any
    // field of one, or gave every failure one pass, shows. A work limit
    // that the metric raises names no open choices; one that a pass's solve
    // or proof met (`assembly::Error::Limited`) names those that the pass
    // gave it, whole, in each pass.
    let failure = |error: metric::Error, pass: Pass| {
        let Stopped::Failed(failure) = failed(assembly::Error::from(error), pass);
        *failure
    };
    let solve = Limited {
        what: "the tie-break for x".into(),
        limit: Limit::Conflicts(100_000),
        spent: vec![Spent {
            call: work::Call::Solve,
            calls: 1,
            units: 2.5,
        }],
    };
    let budget = Limited {
        what: String::new(),
        limit: Limit::Budget(220.0),
        spent: vec![Spent {
            call: work::Call::Minimum,
            calls: 4,
            units: 220.0,
        }],
    };
    let open = failures::OpenChoices {
        rooms: vec!["v".into()],
        order_kinds: vec![failures::OrderKinds {
            first: failures::ItemKind::Via,
            second: failures::ItemKind::Segment,
            pairs: 1,
            relations: 2,
        }],
        pairs: vec![failures::OpenPair {
            items: vec!["v".into(), "w".into()],
            relations: 2,
        }],
        row_gaps: 3,
        frame_gaps: 4,
        pad_sides: 5,
        frame_sides: 6,
        same_metal: 7,
        latch_up_steps: 8,
        site_rects: 0,
    };
    for pass in [Pass::SingleCut, Pass::Decide, Pass::Draw, Pass::Room] {
        assert_eq!(
            failure(metric::Error::WorkLimit(Box::new(solve.clone())), pass),
            Failure::WorkLimit {
                pass,
                limited: solve.clone(),
                open: None,
            }
        );
        assert_eq!(
            failure(metric::Error::OutOfBudget(Box::new(budget.clone())), pass),
            Failure::WorkLimit {
                pass,
                limited: budget.clone(),
                open: None,
            }
        );
        let Stopped::Failed(named) = failed(
            assembly::Error::Limited {
                limited: Box::new(solve.clone()),
                open: Box::new(open.clone()),
            },
            pass,
        );
        assert_eq!(
            *named,
            Failure::WorkLimit {
                pass,
                limited: solve.clone(),
                open: Some(open.clone()),
            }
        );
    }
    let fault = "the metric solver failed: x: a fault of the solver";
    assert_eq!(
        failure(metric::Error::Fault(fault.into()), Pass::Draw),
        Failure::Refused {
            kind: RefusedKind::Fault,
            text: fault.into(),
        }
    );
}

#[test]
fn the_first_unrepresentable_choice_bound_is_a_request_refusal() {
    for apart in [1_i128 << 63, (1_i128 << 63) - 1] {
        // A chosen b-a >= -apart appears as b-a-binary >= -apart-1
        // in its diagnostic conflict. The adjacent values are thus
        // -2^63-1 (unwritable) and -2^63 (an ordinary conflict).
        let exact = -apart - 1;
        let row = metric::Row::new(
            &[("b", 1), ("a", -1), ("$choice.0.0", -1)],
            i64::try_from(exact).unwrap_or(i64::MIN),
            None,
            "b well below a",
        );
        let conflict = metric::Conflict {
            rows: vec![row],
            grid: 1,
            factors: None,
            of: 1,
            stopped: String::new(),
            off_grid: false,
            chooses: true,
            parts: Vec::new(),
            sites: None,
        };
        let words = format!(
            "b well below a: a bound of {exact} grid steps, past the 64 bits in which a conflict's message holds it"
        );
        // KeptOff carries the exact-bound refusal separately because
        // its Conflict rows themselves have int64 bounds.
        let unheld = i64::try_from(exact).is_err().then_some(words.clone());
        let stopped = failed(
            assembly::Error::Constraint {
                error: metric::Error::Constraint {
                    held: None,
                    reason: String::new(),
                    conflict: Some(Box::new(conflict.clone())),
                },
                orders: Vec::new(),
                crossings: Some(BTreeSet::new()),
                unheld,
            },
            Pass::Decide,
        );
        let Stopped::Failed(failure) = stopped;
        let message = messages::failure_message(&failure).expect("an encodable failure");
        use lowering::failure::Failure as Kind;
        match message.failure {
            Some(Kind::Refused(refused)) if exact < i128::from(i64::MIN) => {
                assert_eq!(
                    refused.kind.as_known(),
                    Some(lowering::refused::Kind::REQUEST)
                );
                assert_eq!(refused.text, words);
            }
            Some(Kind::Conflict(held)) if exact == i128::from(i64::MIN) => {
                // The representable neighbor keeps its bound and reason
                // through the pass and protobuf, and stays a conflict.
                let held = held.conflict.as_option().unwrap();
                assert_eq!(held.rows.len(), 1);
                assert_eq!(held.rows[0].lower, i64::MIN);
                assert_eq!(held.rows[0].reason, "b well below a");
                assert_eq!(messages::conflict_of_message(held).unwrap(), conflict);
            }
            other => panic!("wrong failure kind: {other:?}"),
        }
    }
}

/// Small requests whose geometry and refusal rules are written beside the
/// assertions. Discovery is returned data; trace events are not an oracle.
mod program_wiring {
    use super::*;
    use request_testing::graph::{self, pin::NativeArea, spatial_order::Direction};
    use request_testing::{boundary, descriptor, junction, pin, request_pin, shape, via};
    use statements_rust_proto::ledare::ordered;

    /// Two 800 nm m1 pin windows, centred at (-1000, 0) and (1000, 0),
    /// joined through m2 by two vias. No prior metal or native placement
    /// obscures the input. Tests add just the field whose rule they check.
    pub(super) fn wire() -> lowering::Request {
        use circuit_rust_proto::ledare::{Netlist, Port, module, port};
        let mut m = lowering::Request {
            rules: buffa::MessageField::some(descriptor("sky130A")),
            completion: lowering::request::Completion::RULE.into(),
            ..Default::default()
        };
        let circuit = m.circuit.get_or_insert_default();
        circuit.name = "wire".into();
        let module = circuit.module.get_or_insert_default();
        module.name = "wire".into();
        module.kind = module::Kind::MANUFACTURABLE.into();
        module.ports.push(Port {
            name: "x".into(),
            direction: port::Direction::INOUT.into(),
            ..Default::default()
        });
        module.body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        })));
        for (name, x) in [("p", -1000), ("q", 1000)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "x", rect(x - 400, -400, x + 400, 400)),
            ));
        }
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            via("vq", "m1", "m2", Some("q"), None),
        ];
        g.segments
            .push(segment("wire", "m2", "vp", "vq", RIGHT, 0, false));
        m.placed.get_or_insert_default();
        m.objects.get_or_insert_default();
        m
    }

    fn order(direction: Direction, items: &[&str]) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: direction.into(),
            items: items.iter().map(|s| (*s).into()).collect(),
            ..Default::default()
        }
    }

    fn first_of(m: &lowering::Request) -> Result<Lowered, Stopped> {
        first(&request(m), Limits::DEFAULT, &mut Vec::new())
    }

    pub(super) fn drawn(m: &lowering::Request) -> lowering::Drawn {
        let Ok(Lowered::Drawn(found)) = first_of(m) else {
            panic!("a drawing: {:?}", first_of(m));
        };
        messages::drawn_message(&found)
    }

    fn refused(found: Result<Lowered, Stopped>, text: &str) {
        let Err(Stopped::Failed(f)) = found else {
            panic!("a refusal: {found:?}");
        };
        let encoded = messages::failure_message(&f).expect("encodable failure");
        let Some(lowering::__buffa::oneof::failure::Failure::Refused(r)) = encoded.failure else {
            panic!("a refusal: {f:?}");
        };
        assert_eq!(
            (r.kind.as_known(), r.text.as_str()),
            (Some(lowering::refused::Kind::REQUEST), text)
        );
    }

    pub(super) fn box_of(d: &lowering::Drawn, owner: &str, layer: &str) -> (i64, i64, i64, i64) {
        let s = d
            .shapes
            .iter()
            .find(|s| s.owner == owner && s.shape.layer == layer)
            .expect("named shape");
        let r = &s.shape.rect;
        (r.x0, r.y0, r.x1, r.y1)
    }

    /// sky130A's descriptor with no cut but via1 to via4, and so no
    /// conductor below the routing's metals, m1 to m5, and without its
    /// electromigration limits, which name the cuts it lost: a legal
    /// descriptor of the routing's layers alone.
    fn routing_s_layers_alone() -> pdk_rust_proto::ledare::Pdk {
        let routing = ["via1", "via2", "via3", "via4"];
        let mut found = descriptor("sky130A");
        found
            .layout
            .get_or_insert_default()
            .cuts
            .retain(|c| routing.contains(&c.name.as_str()));
        found.signoff.get_or_insert_default().electromigration = Default::default();
        found
    }

    #[test]
    fn a_via_pads_a_metal_that_cuts_join_only_from_below() {
        // On the descriptor of the routing's layers alone, only via1 joins
        // m1, from below: m1 is still a conductor, so each via of the wire
        // from its m1 pin up to m2 draws its m1 pad, which holds its cut by
        // the descriptor's enclosure, as its m2 pad does.
        let mut m = wire();
        m.rules = buffa::MessageField::some(routing_s_layers_alone());
        let tech = Tech::new(routing_s_layers_alone()).expect("the rules");
        let d = drawn(&m);
        for name in ["vp", "vq"] {
            let cut = box_of(&d, name, "via1");
            for layer in ["m1", "m2"] {
                let pad = box_of(&d, name, layer);
                let e = tech.enclosure(layer, "via1").expect("an enclosure");
                // Past the cut by the sides' enclosure one way and the
                // ends' the other.
                let x = (cut.0 - pad.0).min(pad.2 - cut.2);
                let y = (cut.1 - pad.1).min(pad.3 - cut.3);
                assert!(
                    x.min(y) >= e.sides && x.max(y) >= e.ends,
                    "{name}'s {layer} pad {pad:?} holds its cut {cut:?} by {e:?}"
                );
            }
        }
    }

    #[test]
    fn a_wire_passes_over_a_bound_that_stands_for_no_layer() {
        // On the descriptor of the routing's layers alone, a row of cells'
        // bound stands for no layer (`no_layers`, rows/native/records_tests.rs's
        // `a_bound_stands_for_no_layer_on_a_descriptor_of_the_routing_s_layers_alone`):
        // one under the wire, stated above it, keeps nothing from it, and
        // the wire draws across it, from p's via on its m1 pin to q's. The
        // same bound with an empty `layers` alone stands for every layer
        // and keeps the wire below it, past the pins' reach: a conflict.
        let metal_only = routing_s_layers_alone();
        let over = |no_layers: bool| {
            let mut m = wire();
            m.rules = buffa::MessageField::some(metal_only.clone());
            m.objects
                .get_or_insert_default()
                .objects
                .push(placed::Object {
                    name: "row.cells".into(),
                    rect: buffa::MessageField::some(rect(-300, -300, 300, 300)),
                    role: placed::object::Role::BOUND.into(),
                    no_layers,
                    ..Default::default()
                });
            graph(&mut m)
                .orders
                .push(order(Direction::TOP_TO_BOTTOM, &["row.cells", "wire"]));
            first_of(&m)
        };
        let Ok(Lowered::Drawn(d)) = over(true) else {
            panic!("a drawing: {:?}", over(true));
        };
        let wire = box_of(&messages::drawn_message(&d), "wire", "m2");
        assert!(wire.1 < 300 && wire.3 > -300, "across the bound: {wire:?}");
        assert_eq!(outcome(over(false)).0, "conflict");
    }

    #[test]
    fn a_first_request_reports_its_decide_passs_levels_where_that_pass_solved() {
        // The vias' cuts open and no row: the decide pass solves, leaves
        // every row where it stands, and the first request's draw pass
        // draws, reporting the decide pass's levels at its point beside its
        // own, which they equal here, where the two passes agree.
        let Ok(Lowered::Drawn(d)) = first_of(&wire()) else {
            panic!("a drawing: {:?}", first_of(&wire()));
        };
        let decided = d.decided.expect("the decide pass's levels");
        assert!(decided.wire_length > 0, "{decided:?}");
        assert_eq!(
            (decided.wire_length, decided.bounded_edges),
            (d.objective.wire_length, d.objective.bounded_edges)
        );
        // Nothing open, the pins on m2 and no via: the decide pass draws,
        // and reports no levels of its own.
        let mut m = wire();
        let g = graph(&mut m);
        g.nodes.truncate(2);
        g.segments[0].start = "p".into();
        g.segments[0].end = "q".into();
        for p in &mut m.pins {
            p.shape.get_or_insert_default().layer = "m2".into();
        }
        let Ok(Lowered::Drawn(d)) = first_of(&m) else {
            panic!("a drawing: {:?}", first_of(&m));
        };
        assert_eq!(d.decided, None);
        assert!(d.objective.wire_length > 0, "{:?}", d.objective);
    }

    #[test]
    fn a_point_that_only_the_wire_length_places_draws_at_the_decide_passs_point() {
        // A stub on m2 from j to vp, j left of it: j's wire bounds it from
        // the right alone, and no difference leads to it from the origin,
        // as a column written left of a row (decisions/routing.md, "The
        // lowering's objective is lexicographic: ..."). The vias' cuts open,
        // the decide pass solves by the metric, its ties the coordinates'
        // too, each as low as it can be: j stands the grid, 5 nm, left of
        // vp, on its line, the least of the wire length's optima, where a
        // decide pass that broke no coordinate's tie could keep j anywhere
        // left of vp at the same wire length. The draw pass's problem holds
        // differences alone, which it doesn't solve: the drawing draws the
        // decide pass's point, node by node, at its levels.
        let mut m = wire();
        let g = graph(&mut m);
        g.nodes.push(junction("j", "m2", false));
        g.segments
            .push(segment("stub", "m2", "j", "vp", RIGHT, 0, false));
        let Ok(Lowered::Drawn(d)) = first_of(&m) else {
            panic!("a drawing: {:?}", first_of(&m));
        };
        let decided = d.decided.expect("the decide pass's levels");
        assert_eq!(
            (decided.wire_length, decided.bounded_edges),
            (d.objective.wire_length, d.objective.bounded_edges)
        );
        let at = |name: &str| {
            let (_, x, y) = d
                .points
                .iter()
                .find(|(n, ..)| n == name)
                .unwrap_or_else(|| panic!("{name} drawn"));
            (*x, *y)
        };
        let ((jx, jy), (vx, vy)) = (at("j"), at("vp"));
        assert_eq!((jx, jy), (vx - 5, vy));
        assert_eq!(d.decided_points, d.points);
    }

    #[test]
    fn two_pins_and_one_via_draw_pads_and_a_run_from_the_rules() {
        let mut m = wire();
        graph(&mut m).nodes.pop();
        graph(&mut m).segments[0].end = "q".into();
        m.pins[1].shape.get_or_insert_default().layer = "m2".into();
        let d = drawn(&m);
        // via1 is 150 nm square at pitch 150+170=320. The
        // chosen two-cut axis gives a 470x150 or 150x470 cut bound.
        // m1 encloses by 55 on x, 85 on y; m2 by 85 on x, 55 on y.
        // The wire is 140 nm wide with 70 nm caps.
        let p = d.points.iter().find(|p| p.name == "vp").expect("vp");
        let q = d.points.iter().find(|p| p.name == "q").expect("q");
        let wire_box = box_of(&d, "wire", "m2");
        assert_eq!((wire_box.0, wire_box.2), (p.x - 70, q.x + 70));
        assert_eq!((wire_box.1, wire_box.3), (p.y - 70, p.y + 70));
        assert_eq!(p.y, q.y);
        for (name, x, y) in [("vp", p.x, p.y)] {
            let chosen = d
                .choices
                .rooms
                .iter()
                .find(|r| r.vias.iter().any(|v| v.via == name))
                .expect("chosen cut axis")
                .way
                .as_known()
                .expect("axis");
            assert!(matches!(
                chosen,
                lowering::cut_choice::Way::X | lowering::cut_choice::Way::Y
            ));
            let horizontal = chosen == lowering::cut_choice::Way::X;
            let (dx, dy) = if horizontal { (160, 0) } else { (0, 160) };
            let cuts: Vec<_> = d
                .shapes
                .iter()
                .filter(|s| s.owner == name && s.shape.layer == "via1")
                .map(|s| &*s.shape.rect)
                .collect();
            assert_eq!(cuts.len(), 2);
            for (cut, sign) in cuts.iter().zip([-1, 1]) {
                let (cx, cy) = (x + sign * dx, y + sign * dy);
                assert_eq!(**cut, rect(cx - 75, cy - 75, cx + 75, cy + 75));
            }
            // Every cut lies inside both landing pads by the descriptor's
            // minimum side enclosure, 55 nm on both landing metals.
            for (layer, enclosure) in [("m1", 55), ("m2", 55)] {
                let pad = box_of(&d, name, layer);
                let (cw, ch) = if horizontal { (470, 150) } else { (150, 470) };
                let (ex, ey) = if layer == "m1" { (55, 85) } else { (85, 55) };
                let (hx, hy) = (cw / 2 + ex, ch / 2 + ey);
                assert_eq!(pad, (x - hx, y - hy, x + hx, y + hy));
                for cut in &cuts {
                    assert!(pad.0 <= cut.x0 - enclosure && pad.1 <= cut.y0 - enclosure);
                    assert!(pad.2 >= cut.x1 + enclosure && pad.3 >= cut.y1 + enclosure);
                }
            }
        }
    }

    #[test]
    fn missing_access_landings_and_pins_and_reserved_names_are_request_failures() {
        for (name, pin_name, landing, wanted) in [
            (
                "acc",
                "p",
                "gone",
                "acc: access needs a native pin, via and vertical side",
            ),
            (
                "acc",
                "gone",
                "vp",
                "acc: access needs a native pin, via and vertical side",
            ),
            ("$acc", "p", "vp", "native accesses need unique names"),
        ] {
            let mut m = wire();
            graph(&mut m).accesses.push(graph::NativeAccess {
                name: name.into(),
                pin: pin_name.into(),
                landing: landing.into(),
                side: graph::native_access::Side::UP.into(),
                ..Default::default()
            });
            // An access needs both ends and an unreserved caller name.
            refused(first_of(&m), wanted);
        }
    }

    #[test]
    fn missing_order_items_empty_correspondences_and_lone_pins_are_refused() {
        let mut m = wire();
        graph(&mut m)
            .orders
            .push(order(Direction::LEFT_TO_RIGHT, &["gone", "wire"]));
        refused(first_of(&m), "orders[0]: unknown or empty object gone");
        let mut m = wire();
        graph(&mut m).correspondences.push(graph::Correspondence {
            name: "mirror".into(),
            transform: graph::correspondence::Transform::MIRROR_X.into(),
            about: buffa::MessageField::some(graph::Pair {
                first: "p".into(),
                second: "q".into(),
                ..Default::default()
            }),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "mirror: correspondence needs pairs and a supported transform",
        );
        let mut m = wire();
        graph(&mut m).nodes.push(pin("lone", "p", NativeArea::OFF));
        refused(
            first_of(&m),
            "lone: terminal has no incident segment or via on its layer",
        );
    }

    #[test]
    fn existing_geometry_is_reserved_for_nodes_segments_and_objects_in_that_order() {
        let reserved = "the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise";
        for kind in ["node", "segment", "object"] {
            let mut m = wire();
            match kind {
                "node" => graph(&mut m)
                    .nodes
                    .push(junction("existing geometry", "m2", false)),
                "segment" => graph(&mut m).segments[0].name = "existing geometry".into(),
                _ => m
                    .objects
                    .get_or_insert_default()
                    .objects
                    .push(object("existing geometry", rect(0, 0, 10, 10))),
            }
            refused(
                first_of(&m),
                &format!("{kind} 'existing geometry': {reserved}"),
            );
        }
        let mut m = wire();
        graph(&mut m).segments[0].name = "existing geometry".into();
        m.objects
            .get_or_insert_default()
            .objects
            .push(object("existing geometry", rect(0, 0, 10, 10)));
        // Preamble reads graph items before objects, irrespective of names.
        refused(
            first_of(&m),
            &format!("segment 'existing geometry': {reserved}"),
        );
    }

    #[test]
    fn both_always_held_and_impossible_wide_orders_are_refused_before_dropping_them() {
        for items in [["A", "B"], ["B", "A"]] {
            let mut m = wire();
            m.objects.get_or_insert_default().objects.extend([
                object("A", rect(i64::MIN + 1000, 0, i64::MIN + 2000, 100)),
                object("B", rect(i64::MAX - 1999, 0, i64::MAX - 999, 100)),
            ]);
            graph(&mut m)
                .orders
                .push(order(Direction::LEFT_TO_RIGHT, &items));
            let (right, left) = if items[0] == "A" {
                (i128::from(i64::MIN) + 2000, i128::from(i64::MAX) - 1999)
            } else {
                (i128::from(i64::MAX) - 999, i128::from(i64::MIN) + 1000)
            };
            // This graph's largest footprint space is m2's 140 nm. Substitute both
            // pinned positions, then round the resulting difference UP.
            // Both signs pass i64, including the otherwise redundant order.
            let distance = (right + 140 - left + 4).div_euclid(5) * 5;
            refused(
                first_of(&m),
                &format!(
                    "orders[0]: {} left of {}: $zero - $zero >= {distance} nm, past the 64 bits in which the solve holds a difference",
                    items[0], items[1]
                ),
            );
        }
    }

    pub(super) fn replay(m: &lowering::Request) -> lowering::Drawing {
        let mut m = m.clone();
        // Drawing requests carry native rows even when no row moves.
        m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default()
            .rows
            .push(placed::Row {
                name: "base".into(),
                envelope: buffa::MessageField::some(rect(-2000, -2000, 2000, -1000)),
                ..Default::default()
            });
        lowering::Drawing {
            native_rows: m.placed.native_rows.clone(),
            shapes: m.placed.shapes.clone(),
            decision: buffa::MessageField::some(lowering::Decision {
                clusters: buffa::MessageField::some(lowering::Clusters::default()),
                targets: ["vp", "vq"]
                    .into_iter()
                    .map(|via| lowering::Target {
                        via: via.into(),
                        cuts: vec!["via1".into()],
                        ..Default::default()
                    })
                    .collect(),
                discovery: buffa::MessageField::some(lowering::Discovery::default()),
                work: buffa::MessageField::some(lowering::Work::default()),
                levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
                bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
                ..Default::default()
            }),
            first: buffa::MessageField::some(m),
            ..Default::default()
        }
    }

    /// A wire from the pin up to the cell's top edge, which the metric
    /// solves in every pass, as the edge's reach is the extent's.
    fn to_the_edge() -> lowering::Request {
        let mut m = wire();
        m.pins.truncate(1);
        m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
        let g = graph(&mut m);
        g.nodes.truncate(1);
        g.nodes
            .push(boundary("edge", "m1", graph::boundary::Side::TOP));
        g.segments = vec![segment("wire", "m1", "p", "edge", UP, 0, false)];
        g.exports.push(graph::Export {
            net: "x".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        m.placed.get_or_insert_default().extent =
            buffa::MessageField::some(rect(-1100, -1700, 1300, 1900));
        m
    }

    #[test]
    fn a_drawing_request_holds_its_metrics_to_its_limits() {
        // A wire from the pin up to the cell's top edge (`to_the_edge`):
        // the drawing request of it, its draw pass alone, holds its metrics
        // to the limits that the entry is given (`RAISED`), as each `model`
        // event says, and draws as at a build's.
        let m = to_the_edge();
        let given = messages::drawing_of_message(&pointed(replay(&m))).expect("a drawing request");
        let mut events = Vec::new();
        let raised = super::drawing(&given, RAISED, &mut events);
        let held = models_held(&events);
        assert!(!held.is_empty());
        assert!(held.iter().all(|l| *l == RAISED), "{held:?}");
        let built = super::drawing(&given, Limits::DEFAULT, &mut Vec::new());
        let (Ok(Lowered::Drawn(raised)), Ok(Lowered::Drawn(built))) = (raised, built) else {
            panic!("two drawings");
        };
        assert_eq!(raised.shapes, built.shapes);
    }

    #[test]
    fn a_work_limit_names_the_pass_whose_metric_met_it() {
        // At a budget of 1e-9 units, less than loading a model takes
        // (cpsat_tests' `each_call_stops_at_its_own_work_limit`), a
        // request's first call of the metric's solver runs out of it, below
        // a build's work limit, so its failure is the budget's, at 1e-9,
        // after that one call, a solve; each in the pass that made it:
        // - the wire to the edge (`to_the_edge`), whose single-cut pass
        //   solves with the metric: its first request's single-cut pass;
        //   and the room that it needs, whose builds solve so, the room's;
        //   its drawing request's draw pass, which is all that it runs,
        //   draws its decision's point, calling no solver, so at that
        //   budget too;
        // - one via between two pins (as
        //   `two_pins_and_one_via_draw_pads_and_a_run_from_the_rules`),
        //   whose single-cut pass solves by its differences alone, with
        //   nothing at an edge and its via at one cut, and whose decide
        //   pass chooses the via's cuts by the metric's binaries: the
        //   decide pass.
        // An entry that named one pass for all its failures, or the first
        // request's all its single-cut pass's, names one of them wrongly.
        let tiny = Limits {
            budget: 1e-9,
            ..Limits::DEFAULT
        };
        let edge = to_the_edge();
        let mut one_via = wire();
        graph(&mut one_via).nodes.pop();
        graph(&mut one_via).segments[0].end = "q".into();
        one_via.pins[1].shape.get_or_insert_default().layer = "m2".into();
        let drawing =
            messages::drawing_of_message(&pointed(replay(&edge))).expect("a drawing request");
        let drawn = super::drawing(&drawing, tiny, &mut Vec::new());
        assert!(matches!(drawn, Ok(Lowered::Drawn(_))), "{drawn:?}");
        for (found, pass) in [
            (
                first(&request(&edge), tiny, &mut Vec::new()),
                Pass::SingleCut,
            ),
            (
                needed_room(&request(&edge), tiny, &mut Vec::new()),
                Pass::Room,
            ),
            (
                first(&request(&one_via), tiny, &mut Vec::new()),
                Pass::Decide,
            ),
        ] {
            let Err(Stopped::Failed(failure)) = found else {
                panic!("a failure: {found:?}");
            };
            let Failure::WorkLimit {
                pass: met,
                limited,
                open,
            } = *failure
            else {
                panic!("a work limit: {failure:?}");
            };
            assert_eq!(met, pass);
            // Each met it in a solve of a pass's, which names what the
            // pass left open.
            assert!(open.is_some(), "{pass:?}");
            assert_eq!(
                (limited.what.as_str(), limited.limit),
                ("", Limit::Budget(1e-9))
            );
            let calls: Vec<_> = limited.spent.iter().map(|s| (s.call, s.calls)).collect();
            assert_eq!(calls, [(work::Call::Solve, 1)], "{pass:?}");
        }
    }

    /// The native solver, but that a solve of a model with no binary, every
    /// column unbounded, stops at its work limit after the limit's units: a
    /// draw pass's would, which holds each choice at its one option, where
    /// the decide pass's holds its open choice's binaries, columns from 0 to
    /// 1, which it solves as the native solver does.
    #[derive(Clone, Copy, Default)]
    struct Unchosen;

    impl metric::Solver for Unchosen {
        fn minimize(
            &mut self,
            rows: &cpsat::Rows<'_>,
            objective: &cpsat::Objective<'_>,
            hint: &[i64],
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solution, cpsat::Fault> {
            cpsat::minimize(rows, objective, hint, budget, limits)
        }

        fn solve(
            &mut self,
            rows: &cpsat::Rows<'_>,
            levels: &cpsat::Levels<'_>,
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solved, cpsat::Fault> {
            if rows.column_upper.contains(&1) {
                return cpsat::solve(rows, levels, budget, limits);
            }
            Ok(cpsat::Solved {
                outcome: cpsat::Outcome::WorkLimit,
                level: 0,
                optima: Vec::new(),
                point: Vec::new(),
                work: limits.work,
                conflicts: 0,
                solves: 1,
            })
        }

        fn narrow(
            &mut self,
            rows: &cpsat::Rows<'_>,
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Conflict, cpsat::Fault> {
            cpsat::narrow(rows, budget, limits)
        }
    }

    #[test]
    fn a_first_requests_draw_pass_calls_no_solver() {
        // A via at the pin, its m2 wire up to the cell's top edge: the
        // single-cut pass leaves the via's cuts open, the decide pass chooses
        // them in a solve that holds the choice's binaries and breaks the
        // coordinates' ties too, and, as no row moves, the first request's
        // draw pass draws that point. Where every solve that holds no
        // binary stops at its work limit (`Unchosen`), as a draw pass's
        // would, the via's cuts held at their one way, it draws all the
        // same, at the decide pass's levels, and its work holds no solve:
        // it checks the decided point against its rows, calling no solver
        // (docs/proposals/done/lowering_objective.md, "The drawing request draws
        // the decided point"). A draw pass that solved again would fail, at
        // its first level, the wire length, at a build's 50 units.
        let mut m = wire();
        m.pins.truncate(1);
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            boundary("edge", "m2", graph::boundary::Side::TOP),
        ];
        g.segments = vec![segment("wire", "m2", "vp", "edge", UP, 0, false)];
        g.exports.push(graph::Export {
            net: "x".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        m.placed.get_or_insert_default().extent =
            buffa::MessageField::some(rect(-1500, -1700, 1300, 1900));
        let req = request(&m);
        let Ok(Lowered::Drawn(built)) = first(&req, Limits::DEFAULT, &mut Vec::new()) else {
            panic!("a drawing");
        };
        let tech = rules(&req).expect("the rules");
        let objects = req.objects.clone().unwrap_or_default();
        let (stated, _) = open_orders::stated_orders(&req, &req.graph, &objects);
        let mut events = Vec::new();
        let found = choices_of(
            &req,
            &stated,
            &req.pins,
            req.objects.as_ref(),
            &[],
            &tech,
            &Recorder::new(metric::Native, &mut events),
        )
        .expect("the single-cut pass");
        assert_eq!(found.choices.len(), 1);
        assert!(found.choices[0].options.len() > 1);
        let mut events = Vec::new();
        let recorder = Recorder::new(Unchosen, &mut events);
        let drawn = lower_decided(
            &req,
            &stated,
            &req.pins,
            req.objects.as_ref(),
            (&found.choices, &found.stated),
            &[],
            &tech,
            &recorder,
        );
        let Ok(Decided::Drawn(d)) = drawn else {
            panic!("a drawing");
        };
        assert_eq!(d.shapes, built.shapes);
        assert_eq!(
            d.decided.map(|l| (l.wire_length, l.bounded_edges)),
            Some((d.objective.wire_length, d.objective.bounded_edges))
        );
        let spent = recorder.work();
        let solves = |pass: Pass| {
            spent
                .passes
                .iter()
                .filter(|p| p.pass == pass)
                .flat_map(|p| &p.spent)
                .filter(|s| s.call == work::Call::Solve)
                .map(|s| s.calls)
                .sum::<i64>()
        };
        assert!(solves(Pass::Decide) > 0);
        assert_eq!(solves(Pass::Draw), 0);
    }

    /// The native solver, but that a solve of a model with a binary, a
    /// column from 0 to 1, stops at its work limit after the limit's units:
    /// the decide pass's, whose choices of cuts and of orders are binaries,
    /// where the single-cut pass's holds none.
    #[derive(Clone, Copy, Default)]
    pub(super) struct Choosing;

    impl metric::Solver for Choosing {
        fn minimize(
            &mut self,
            rows: &cpsat::Rows<'_>,
            objective: &cpsat::Objective<'_>,
            hint: &[i64],
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solution, cpsat::Fault> {
            cpsat::minimize(rows, objective, hint, budget, limits)
        }

        fn solve(
            &mut self,
            rows: &cpsat::Rows<'_>,
            levels: &cpsat::Levels<'_>,
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Solved, cpsat::Fault> {
            if !rows.column_upper.contains(&1) {
                return cpsat::solve(rows, levels, budget, limits);
            }
            Ok(cpsat::Solved {
                outcome: cpsat::Outcome::WorkLimit,
                level: 0,
                optima: Vec::new(),
                point: Vec::new(),
                work: limits.work,
                conflicts: 0,
                solves: 1,
            })
        }

        fn narrow(
            &mut self,
            rows: &cpsat::Rows<'_>,
            budget: f64,
            limits: cpsat::SolveLimits,
        ) -> Result<cpsat::Conflict, cpsat::Fault> {
            cpsat::narrow(rows, budget, limits)
        }
    }

    /// What the first request of `m` left open where its solve met a limit,
    /// with the pass that met it, `solver` answering in the native solver's
    /// place.
    pub(super) fn left_open<S: metric::Solver + Clone>(
        m: &lowering::Request,
        solver: S,
    ) -> (Pass, failures::OpenChoices) {
        let req = request(m);
        let tech = rules(&req).expect("the rules");
        let objects = req.objects.clone().unwrap_or_default();
        let (stated, _) = open_orders::stated_orders(&req, &req.graph, &objects);
        let found = choices_of(
            &req,
            &stated,
            &req.pins,
            req.objects.as_ref(),
            &[],
            &tech,
            &Recorder::new(metric::Native, &mut Vec::new()),
        )
        .expect("the single-cut pass");
        let decided = lower_decided(
            &req,
            &stated,
            &req.pins,
            req.objects.as_ref(),
            (&found.choices, &found.stated),
            &[],
            &tech,
            &Recorder::new(solver, &mut Vec::new()),
        );
        let Err(Stopped::Failed(failure)) = decided else {
            panic!("a failure");
        };
        let Failure::WorkLimit {
            pass,
            open: Some(open),
            ..
        } = *failure
        else {
            panic!("a work limit that names what its pass left open: {failure:?}");
        };
        (pass, open)
    }

    /// Two m1 pins 6 um apart, `p` at (-3000, 0) and `q` at (3000, 0),
    /// each window 800 nm wide and 1200 nm tall, joined through an m2 wire
    /// by a via at each, and three m2 shapes of another net between them,
    /// each held by an object: `m.left` (-450, -100)-(-250, 100) and
    /// `m.right` (250, -100)-(450, 100), of a row's metal, and `r.mid`
    /// (-100, -100)-(100, 100), of a row's rail, though no row holds them.
    fn obstacles() -> lowering::Request {
        let mut m = wire();
        for (p, x) in m.pins.iter_mut().zip([-3000, 3000]) {
            p.shape.get_or_insert_default().rect =
                buffa::MessageField::some(rect(x - 400, -600, x + 400, 600));
        }
        for (name, role, x) in [
            ("m.left", placed::object::Role::METAL, -350),
            ("r.mid", placed::object::Role::RAIL, 0),
            ("m.right", placed::object::Role::METAL, 350),
        ] {
            let at = rect(x - 100, -100, x + 100, 100);
            m.placed
                .get_or_insert_default()
                .shapes
                .push(shape("m2", "other", at.clone()));
            let mut holder = object(name, at);
            holder.net = "other".into();
            holder.layers = vec!["m2".into()];
            holder.role = role.into();
            m.objects.get_or_insert_default().objects.push(holder);
        }
        m
    }

    #[test]
    fn a_work_limit_in_the_decide_pass_names_what_it_left_open() {
        // `obstacles`: the vias at the pins, 6 um apart, the m2 wire
        // between them, and three m2 shapes of another net between the
        // vias, each 200 nm wide, whose objects are of a row's metal, a
        // row's rail and a row's metal, left to right. At a build's limits
        // it draws. Where its decide pass's solve, which holds binaries,
        // stops at its work limit (`Choosing`), the failure is the decide
        // pass's, and names what that pass left its solve:
        // - rooms: each via's cuts, two along x, two along y or one, in
        //   the graph's order, vp then vq;
        // - pairs: the wire and each shape's object, the wire, a node's
        //   segment, first in the graph's order, the objects, which no row
        //   holds, after it by their names, m.left, m.right, r.mid; each of
        //   two relations, above and below, as the vias, which stand in
        //   their pins' windows, more than 2.5 um from each shape, hold the
        //   wire's ends either side of it, which rules out the wire left of
        //   it or right of it;
        // - the pairs by their kinds: a segment and a row's metal, two pairs
        //   of 2 + 2 relations, then a segment and a row's rail, one pair of
        //   2, the most pairs first, which the kinds' order alone, a rail
        //   before a metal, would put second;
        // - no gap, as no rows are placed; no pad comes near a shape, the
        //   pins' windows 2 um and more from them, and no gate is matched.
        // A record that counted a pair's relations before the differences
        // ruled two out says 4 of each; one that grouped by the kinds'
        // order alone puts the rail's group first.
        let m = obstacles();
        assert!(matches!(first_of(&m), Ok(Lowered::Drawn(_))));
        let (pass, open) = left_open(&m, Choosing);
        assert_eq!(pass, Pass::Decide);
        let pair = |item: &str| failures::OpenPair {
            items: vec!["wire".into(), item.into()],
            relations: 2,
        };
        let kinds = |second, pairs, relations| failures::OrderKinds {
            first: failures::ItemKind::Segment,
            second,
            pairs,
            relations,
        };
        assert_eq!(
            open,
            failures::OpenChoices {
                rooms: vec!["vp".into(), "vq".into()],
                order_kinds: vec![
                    kinds(failures::ItemKind::Metal, 2, 4),
                    kinds(failures::ItemKind::Rail, 1, 2),
                ],
                pairs: vec![pair("m.left"), pair("m.right"), pair("r.mid")],
                ..Default::default()
            }
        );
    }

    /// `wire`, with an m2 shape of another net, held by the object
    /// `m.near`, from (-1100, 400) to (-900, 600), just above p's window,
    /// where vp stands.
    fn near_obstacle() -> lowering::Request {
        let mut m = wire();
        let at = rect(-1100, 400, -900, 600);
        m.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m2", "other", at.clone()));
        let mut holder = object("m.near", at);
        holder.net = "other".into();
        holder.layers = vec!["m2".into()];
        holder.role = placed::object::Role::METAL.into();
        m.objects.get_or_insert_default().objects.push(holder);
        m
    }

    /// `near_obstacle` with `stated` among its statements, each a side:
    /// via, item, relation and layer, of the item's one shape there.
    fn sided(stated: &[(&str, &str, ordered::Relation, &str)]) -> lowering::Request {
        let placed: Vec<_> = stated
            .iter()
            .map(|&(v, o, r, l)| (v, o, r, l, None))
            .collect();
        sided_at(&placed)
    }

    /// `sided`, each side with its item's shape's place, None for none.
    fn sided_at(
        stated: &[(&str, &str, ordered::Relation, &str, Option<i64>)],
    ) -> lowering::Request {
        let mut m = near_obstacle();
        for &(via, other, relation, layer, shape) in stated {
            m.stated.push(statements_rust_proto::ledare::Statement {
                kind: Some(statements_rust_proto::ledare::statement::Kind::Sided(
                    Box::new(statements_rust_proto::ledare::Sided {
                        via: via.into(),
                        other: other.into(),
                        relation: relation.into(),
                        layer: layer.into(),
                        shape,
                        ..Default::default()
                    }),
                )),
                ..Default::default()
            });
        }
        m
    }

    #[test]
    fn a_stated_side_holds_where_its_pads_never_come_near_and_a_contradiction_names_it() {
        // `near_obstacle`: vq stands in q's window, from 600 to 1400 in x,
        // its pads 1.5 um right of m.near, which ends at -900, in every
        // pass, so that no pass finds its pads near m.near. Stated right
        // of m.near, which it is anyway, it draws the same points and
        // shapes, and notes vq found, whose statement `Layout.finish`
        // then takes. Stated left of m.near, which q's window rules out
        // (vq's m2 pad's right edge at most -1100 - 140 = -1240, the via at
        // least 600 + 130 = 730, its one-cut m1 pad's reach in the window),
        // the statement still holds, as a statement holds what it says
        // whatever the geometry: the request fails with a conflict, one of
        // whose rows is the statement's, named by its text. A lowering that
        // held a side only where a pass found the pads near would draw.
        use ordered::Relation as R;
        let base = drawn(&near_obstacle());
        let right = drawn(&sided(&[("vq", "m.near", R::RIGHT_OF, "m2")]));
        assert_eq!((&right.points, &right.shapes), (&base.points, &base.shapes));
        assert!(right.vias_found.contains(&"vq".to_string()));
        assert!(!base.vias_found.contains(&"vq".to_string()));
        let Err(Stopped::Failed(f)) = first_of(&sided(&[("vq", "m.near", R::LEFT_OF, "m2")]))
        else {
            panic!("a conflict");
        };
        let encoded = messages::failure_message(&f).expect("failure message");
        let Some(lowering::__buffa::oneof::failure::Failure::Conflict(c)) = encoded.failure else {
            panic!("a conflict: {f:?}");
        };
        let named: Vec<(&str, Vec<&str>)> = c
            .conflict
            .rows
            .iter()
            .filter(|r| r.reason.starts_with("side("))
            .map(|r| {
                (
                    r.reason.as_str(),
                    r.names.iter().map(String::as_str).collect(),
                )
            })
            .collect();
        assert_eq!(
            named,
            [(
                "side('vq', 'm.near', 'left of', layer='m2')",
                vec!["vq", "m.near"]
            )]
        );
    }

    #[test]
    fn dominated_near_side_omits_choice_while_order_pinning_and_stated_sides_hold() {
        // Place an m2 obstacle `m.near` inside `p`'s window (around (-1000, 0)),
        // where `vp` (a choice via) can stand left, right, below, or above it.
        // `open_orders` creates a multi-option order choice between `vp` and
        // `m.near` on m2, which algebraically dominates `vp`'s near-side pair
        // against `m.near`:
        // 1. Decide -> Draw succeeds with no `sides` entry for (`vp`, `m.near`)
        //    while deciding the order between them.
        // 2. Pinning that decided `order(...)` keeps discovery-problem
        //    invariance: identical points, shapes, and `sides`.
        // 3. Stating `side('vp', 'm.near', ..., layer='m2')` is still enforced
        //    and validated by `held_sides`: a matching side draws and reports
        //    `vp` in `vias_found`, whereas a contradicting side fails with a
        //    conflict naming the `side(...)` statement.
        use ordered::Relation as R;
        use statements_rust_proto::ledare::{Ordered as OrderedStmt, Sided, Statement, statement};

        let mut base = wire();
        // Enlarge `p`'s window so `vp` has room on multiple sides of `m.near`.
        base.pins[0].shape.get_or_insert_default().rect =
            buffa::MessageField::some(rect(-2000, -1000, 0, 1000));
        let at = rect(-1050, -100, -950, 100);
        base.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m2", "other", at.clone()));
        let mut holder = object("m.near", at);
        holder.net = "other".into();
        holder.layers = vec!["m2".into()];
        holder.role = placed::object::Role::METAL.into();
        base.objects.get_or_insert_default().objects.push(holder);

        let d0 = drawn(&base);
        // The dominated (`vp`, `m.near`) near-side must not be emitted as a
        // decided side choice, while the open-order choice on `m.near` is.
        assert!(
            !d0.choices
                .sides
                .iter()
                .any(|s| s.via == "vp" && s.other == "m.near" && s.layer == "m2"),
            "dominated (vp, m.near) side must be pruned: {:?}",
            d0.choices.sides
        );
        let decided_order = d0
            .orders
            .iter()
            .find(|o| o.items.contains(&"m.near".to_string()))
            .expect("open_orders must decide an order involving m.near")
            .clone();

        // Pinning the decided order must preserve discovery-problem invariance.
        let mut pinned_order = base.clone();
        let (first, second, rel) = match decided_order.direction.as_known() {
            Some(graph_rust_proto::ledare::routing::spatial_order::Direction::LEFT_TO_RIGHT) => (
                decided_order.items[0].clone(),
                decided_order.items[1].clone(),
                R::LEFT_OF,
            ),
            Some(graph_rust_proto::ledare::routing::spatial_order::Direction::BOTTOM_TO_TOP) => (
                decided_order.items[0].clone(),
                decided_order.items[1].clone(),
                R::BELOW,
            ),
            Some(graph_rust_proto::ledare::routing::spatial_order::Direction::TOP_TO_BOTTOM) => (
                decided_order.items[0].clone(),
                decided_order.items[1].clone(),
                R::ABOVE,
            ),
            other => panic!("unexpected order direction: {other:?}"),
        };
        pinned_order.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(OrderedStmt {
                first,
                second,
                relation: rel.into(),
                layers: decided_order.layers.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let d_pin = drawn(&pinned_order);
        assert_eq!(
            (&d_pin.points, &d_pin.shapes, &d_pin.choices.sides),
            (&d0.points, &d0.shapes, &d0.choices.sides),
            "pinning the dominating order must leave points, shapes, and decided sides identical"
        );

        // Determine which side `vp` actually stands on relative to `m.near`,
        // then check matching vs opposite `side(...)` statements.
        let (vx0, vy0, vx1, vy1) = box_of(&d0, "vp", "m2");
        let (matching, opposite) = if vx1 <= -1050 {
            (R::LEFT_OF, R::RIGHT_OF)
        } else if vx0 >= -950 {
            (R::RIGHT_OF, R::LEFT_OF)
        } else if vy1 <= -100 {
            (R::BELOW, R::ABOVE)
        } else {
            assert!(vy0 >= 100, "vp must stand separated from m.near");
            (R::ABOVE, R::BELOW)
        };
        let with_side = |relation: R| {
            let mut m = base.clone();
            m.stated.push(Statement {
                kind: Some(statement::Kind::Sided(Box::new(Sided {
                    via: "vp".into(),
                    other: "m.near".into(),
                    relation: relation.into(),
                    layer: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            });
            m
        };
        let d_match = drawn(&with_side(matching));
        assert!(
            d_match.vias_found.contains(&"vp".to_string()),
            "stated matching side must still be validated and mark vp found"
        );
        // Pin the decided order and state the OPPOSITE side -> must conflict
        // naming the `side(...)` statement.
        let mut conflicting = pinned_order;
        conflicting.stated.push(Statement {
            kind: Some(statement::Kind::Sided(Box::new(Sided {
                via: "vp".into(),
                other: "m.near".into(),
                relation: opposite.into(),
                layer: "m2".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let Err(Stopped::Failed(f)) = first_of(&conflicting) else {
            panic!("contradicting side statement must fail with a conflict");
        };
        let encoded = messages::failure_message(&f).expect("failure message");
        let Some(lowering::__buffa::oneof::failure::Failure::Conflict(c)) = encoded.failure else {
            panic!("expected conflict failure: {f:?}");
        };
        assert!(
            c.conflict
                .rows
                .iter()
                .any(|r| r.reason.starts_with("side('vp', 'm.near',")),
            "conflict must name the stated side row: {:?}",
            c.conflict.rows
        );
    }

    #[test]
    fn two_non_dominated_open_pairs_of_one_key_are_reported_once() {
        // On stock gf180mcuD, `vp` (`m2->m3` on horizontal `m2` pin `p`,
        // x <= -300) and non-choice via `vr` (`m2->m3` joining 900 nm
        // stated-width `m2`/`m3` segments on net `y` from `r` [0, 1000], so
        // `vr.x >= 450` and `widths::arrays` draws a 2x2 array of 4 separate
        // `via2` cut footprints with no `CutChoice` wrapper) are proven apart
        // horizontally at one cut (940 nm >= m2 920, m3 920, via2 880 nm), so
        // `open_orders` emits no choice between them. Because `p` is wider than
        // 2400 nm), `vp` takes two cuts along X (`Way::X`), growing its `via2`
        // cut span horizontally into range of BOTH of `vr`'s left-column `via2`
        // cut footprints (bottom-left and top-left, 1140 > 940 nm; the right-
        // column cuts stay proven apart at 620 <= 940 nm), creating TWO active
        // open `NearPair`s sharing the single `SideKey`
        // `("vp", "via2", "vr", None)`. Stating that one key back silences both
        // open pairs (`pad_sides` drops by 2), proving `sides_decided`
        // deduplicates two active open pairs to one reported side and replays
        // identically.
        use statements_rust_proto::ledare::{Sided, Statement, statement};

        let mut base = wire();
        base.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
        let module = base
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        if let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut module.body {
            netlist.nets.push("y".into());
        }
        base.pins[0].shape =
            buffa::MessageField::some(shape("m2", "x", rect(-3900, -2000, -300, 400)));
        base.pins[1].shape =
            buffa::MessageField::some(shape("m2", "x", rect(-5800, -1200, -5000, -400)));
        base.pins.push(request_pin(
            "r",
            shape("m2", "y", rect(0, -1500, 1000, -100)),
        ));
        base.pins.push(request_pin(
            "s",
            shape("m3", "y", rect(3600, -1500, 4600, -100)),
        ));
        let g = graph(&mut base);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m2", "m3", Some("p"), None),
            via("vq", "m2", "m3", Some("q"), None),
            pin("r", "r", NativeArea::OFF),
            pin("s", "s", NativeArea::OFF),
            via("vr", "m2", "m3", None, None),
        ];
        g.segments = vec![
            segment("wire", "m3", "vq", "vp", RIGHT, 0, false),
            segment("stub_y", "m2", "r", "vr", RIGHT, 0, false),
            segment("wire_y", "m3", "vr", "s", RIGHT, 0, false),
        ];
        g.widths.push(graph::Width {
            name: "wide_y".into(),
            nets: vec!["y".into()],
            nm: 900,
            layers: vec!["m2".into(), "m3".into()],
            ..Default::default()
        });

        let (_, open_before) = left_open(&base, Choosing);
        let d0 = drawn(&base);
        let vp_room = d0
            .choices
            .rooms
            .iter()
            .find(|r| r.vias.iter().any(|v| v.via == "vp"))
            .expect("vp must have a room choice");
        assert_eq!(
            vp_room.way.as_known(),
            Some(lowering::cut_choice::Way::X),
            "vp must take TwoX so both via2 near pairs against vr are active: {vp_room:?}"
        );
        let matching: Vec<_> = d0
            .choices
            .sides
            .iter()
            .filter(|s| s.via == "vp" && s.layer == "via2" && s.other == "vr" && s.shape.is_none())
            .collect();
        assert_eq!(
            matching.len(),
            1,
            "two active open via2 pairs on (vp, vr) must be deduplicated to one key: {:?}",
            d0.choices.sides
        );

        let mut stated = base;
        stated.stated.push(Statement {
            kind: Some(statement::Kind::Sided(Box::new(Sided {
                via: matching[0].via.clone(),
                other: matching[0].other.clone(),
                relation: matching[0].relation,
                layer: matching[0].layer.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let (_, open_after) = left_open(&stated, Choosing);
        assert_eq!(
            open_before.pad_sides - open_after.pad_sides,
            2,
            "stating the single key (vp, via2, vr) must silence exactly 2 open near pairs \
             (before={}, after={})",
            open_before.pad_sides,
            open_after.pad_sides
        );
        let d1 = drawn(&stated);
        assert_eq!((&d1.points, &d1.shapes), (&d0.points, &d0.shapes));
    }

    #[test]
    fn a_side_that_the_lowering_cant_read_is_refused_at_its_statement() {
        // `near_obstacle`'s graph, each side refused in its statement's
        // words where the decide pass reads it: p, a pin, as the via; an
        // item that no node, segment or object is; vp's pads on m3, which
        // it has none on; q, a pin on m1, as an item on m2, as no rule
        // keeps m2 from m1; a side of vp's m2 pads and m.near stated
        // otherwise again; and, the wire split at a junction j into w1 and
        // w2, one straight run, its second segment, as the run's one
        // footprint is its first's. The same side stated twice is read
        // once and draws; a side of a via that the graph doesn't hold is
        // another lowering's, which draws too. A place names one of the
        // shapes drawn before the routing that an object holds: of a
        // segment's, refused; of m.near's one shape, 0 names it as no place
        // does, and 1 is past it.
        use ordered::Relation as R;
        let text = |via: &str, other: &str, relation: &str, layer: &str| {
            format!("side('{via}', '{other}', '{relation}', layer='{layer}')")
        };
        for (stated, words) in [
            (
                vec![("p", "m.near", R::BELOW, "m2")],
                format!(
                    "{}: p is no via of the routing",
                    text("p", "m.near", "below", "m2")
                ),
            ),
            (
                vec![("vp", "nothing", R::BELOW, "m2")],
                format!(
                    "{}: nothing is no node, segment or native object of the routing",
                    text("vp", "nothing", "below", "m2")
                ),
            ),
            (
                vec![("vp", "m.near", R::BELOW, "m3")],
                format!(
                    "{}: vp has no pad on m3",
                    text("vp", "m.near", "below", "m3")
                ),
            ),
            (
                vec![("vp", "q", R::BELOW, "m2")],
                format!(
                    "{}: q has no shape on m2, nor on a layer that the rules keep a space \
                     from it",
                    text("vp", "q", "below", "m2")
                ),
            ),
            (
                vec![
                    ("vp", "m.near", R::BELOW, "m2"),
                    ("vp", "m.near", R::ABOVE, "m2"),
                ],
                format!(
                    "{}: the side is stated already, by {}",
                    text("vp", "m.near", "above", "m2"),
                    text("vp", "m.near", "below", "m2")
                ),
            ),
        ] {
            refused(first_of(&sided(&stated)), &words);
        }
        let mut split = sided(&[("vp", "w2", R::BELOW, "m2")]);
        let g = graph(&mut split);
        g.nodes.push(junction("j", "m2", false));
        g.segments = vec![
            segment("w1", "m2", "vp", "j", RIGHT, 0, false),
            segment("w2", "m2", "j", "vq", RIGHT, 0, false),
        ];
        refused(
            first_of(&split),
            &format!(
                "{}: w2 is a segment of the straight run of w1, w2, which its first, w1, names",
                text("vp", "w2", "below", "m2")
            ),
        );
        // A place names a shape drawn before the routing; the wire, a
        // segment, is no item of places. m.near holds one shape there, at
        // place 0, which names it as no place does, and holds none at 1.
        refused(
            first_of(&sided_at(&[("vp", "wire", R::BELOW, "m2", Some(0))])),
            "side('vp', 'wire', 'below', layer='m2', shape=0): wire is a node or a \
             segment of the routing, whose shapes no place names; a place names one of \
             the shapes drawn before the routing that a native object or \
             \"existing geometry\" holds",
        );
        refused(
            first_of(&sided_at(&[("vp", "m.near", R::BELOW, "m2", Some(1))])),
            "side('vp', 'm.near', 'below', layer='m2', shape=1): m.near holds 1 shape on m2, \
             or on a layer that the rules keep a space from it, at places 0 to 0",
        );
        let named = drawn(&sided_at(&[("vp", "m.near", R::BELOW, "m2", Some(0))]));
        assert_eq!(
            named.points,
            drawn(&sided(&[("vp", "m.near", R::BELOW, "m2")])).points
        );
        let twice = sided(&[
            ("vp", "m.near", R::BELOW, "m2"),
            ("vp", "m.near", R::BELOW, "m2"),
        ]);
        assert!(matches!(first_of(&twice), Ok(Lowered::Drawn(_))));
        let elsewhere = drawn(&sided(&[("vz", "m.near", R::BELOW, "m2")]));
        assert!(!elsewhere.vias_found.contains(&"vz".to_string()));
    }

    #[test]
    fn a_room_is_open_where_its_solve_keeps_two_options_or_more() {
        // `obstacles`, with statements of the vias' cuts. A statement of
        // two cuts along x at vp leaves its choice one way, though the
        // decide pass holds every way of each choice, the others left out:
        // its room is not open, vq's is, as a record that counted the
        // choice's ways would not say.
        use statements_rust_proto::ledare::{Statement, TwoCuts, statement, two_cuts};
        let mut stated = obstacles();
        stated.stated.push(Statement {
            kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                at: vec!["vp".into()],
                along: two_cuts::Axis::X.into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let (_, open) = left_open(&stated, Choosing);
        assert_eq!(open.rooms, ["vq"]);
    }

    fn drawing_of(m: &lowering::Drawing) -> Result<Lowered, Stopped> {
        super::drawing(
            &messages::drawing_of_message(&pointed(m.clone())).expect("valid drawing request"),
            Limits::DEFAULT,
            &mut Vec::new(),
        )
    }

    #[test]
    fn chosen_orders_of_one_or_three_items_are_request_refusals() {
        // Graph orders can be chains, but a decision reports each chosen
        // order as one two-item statement. These disjoint objects admit
        // each chain geometrically, so its length is the only refusal.
        for count in [1, 2, 3] {
            let mut m = replay(&wire());
            let first = m.first.get_or_insert_default();
            first.objects.get_or_insert_default().objects.extend([
                object("A", rect(5000, 0, 5100, 100)),
                object("B", rect(6000, 0, 6100, 100)),
                object("C", rect(7000, 0, 7100, 100)),
            ]);
            m.decision
                .get_or_insert_default()
                .orders
                .push(order(Direction::LEFT_TO_RIGHT, &["A", "B", "C"][..count]));
            if count == 2 {
                let Ok(Lowered::Drawn(drawn)) = drawing_of(&m) else {
                    panic!("a pair draws")
                };
                assert_eq!(drawn.choices.orders.len(), 1);
                let taken = &drawn.choices.orders[0].order;
                assert_eq!(
                    (&taken.first, &taken.second),
                    (&"A".to_string(), &"B".to_string())
                );
            } else {
                refused(
                    drawing_of(&m),
                    &format!("chosen order 0: needs two items, got {count}"),
                );
            }
        }
    }

    #[test]
    fn a_named_width_layer_needs_metals_in_the_descriptor() {
        // An empty graph still reads width statements on nets of the pins
        // supplied by the request. No node or via can fail earlier for
        // lack of metals; the m2 layer and its rules remain present.
        let mut m = wire();
        graph(&mut m).widths.push(graph::Width {
            name: "wide".into(),
            nets: vec!["x".into()],
            nm: 400,
            layers: vec!["m2".into()],
            ..Default::default()
        });
        assert!(matches!(first_of(&m), Ok(Lowered::Drawn(_))));
        graph(&mut m).nodes.clear();
        graph(&mut m).segments.clear();
        m.rules
            .get_or_insert_default()
            .layout
            .get_or_insert_default()
            .metals
            .clear();
        let words =
            "width wide: min_width(\"x\", 400, layers=\"m2\"): sky130A's descriptor has no metals";
        for rows in [false, true] {
            if rows {
                native(&mut m).rows.push(placed::Row {
                    name: "base".into(),
                    envelope: buffa::MessageField::some(rect(-2000, -2000, 2000, -1000)),
                    ..Default::default()
                });
            }
            refused(first_of(&m), words);
            let converted = request(&m);
            refused(
                needed_room(&converted, Limits::DEFAULT, &mut Vec::new()),
                words,
            );
            if rows {
                // This entry rebuilds before consulting the conflict.
                // An empty conflict suffices to reach that build; no
                // search can create metals absent from the descriptor.
                let room = RoomRequest {
                    request: converted,
                    conflict: metric::Conflict {
                        rows: Vec::new(),
                        grid: 5,
                        factors: None,
                        of: 0,
                        stopped: String::new(),
                        off_grid: false,
                        chooses: false,
                        parts: Vec::new(),
                        sites: None,
                    },
                    orders: Vec::new(),
                    crossings: BTreeSet::new(),
                };
                refused(room_of(&room, Limits::DEFAULT, &mut Vec::new()), words);
            }
        }
        // A finished layout meets its own refusal first, which ends the
        // room's build as every refusal does, where it went on to no room
        // (decisions/routing.md, "A room's search and its builds go
        // on only past a conflict of the constraints, ...").
        m.placed.get_or_insert_default().frozen = true;
        let finished = "width wide: min_width(\"x\", 400, layers=\"m2\"): wire is finished";
        refused(first_of(&m), finished);
        refused(
            needed_room(&request(&m), Limits::DEFAULT, &mut Vec::new()),
            finished,
        );
    }

    #[test]
    fn matched_terminals_enclose_drawn_two_cuts_on_a_three_nm_grid() {
        use pdk_rust_proto::ledare::{CutEnclosure, MatchedCutRules, matched_cuts};
        use statements_rust_proto::ledare::{Statement, TwoCuts, statement, two_cuts};
        for transposed in [false, true] {
            let mut m = wire();
            let pdk = m.rules.get_or_insert_default();
            pdk.grid_nm = 3;
            let layout = pdk.layout.get_or_insert_default();
            // Keep the review's 6 nm minimum wires and zero minimum
            // area: normal 140 nm pads would force the cuts far enough
            // inside to hide a 2 nm error in their matched window.
            for layer in &mut layout.layers {
                if ["m1", "m2"].contains(&layer.name.as_str()) {
                    layer.min_width_nm = 6;
                    layer.min_area_nm2 = 0;
                }
            }
            let cut = layout
                .cuts
                .iter_mut()
                .find(|c| c.name == "via1")
                .expect("via1");
            cut.size_nm = 3;
            cut.space_nm = 3;
            for rule in &mut layout.rules {
                if rule.other == "via1" && ["m1", "m2"].contains(&rule.layer.as_str()) {
                    rule.enclosure_nm = Some(0);
                    rule.end_enclosure_nm = Some(0);
                }
            }
            pdk.signoff
                .get_or_insert_default()
                .matched_cuts
                .get_or_insert_default()
                .answer = Some(matched_cuts::Answer::Limits(Box::new(MatchedCutRules {
                enclosures: vec![CutEnclosure {
                    cut: "via1".into(),
                    layer: "m1".into(),
                    enclosure_nm: 9,
                    ..Default::default()
                }],
                ..Default::default()
            })));
            let at = |x0, y0, x1, y1| {
                if transposed {
                    rect(y0, x0, y1, x1)
                } else {
                    rect(x0, y0, x1, y1)
                }
            };
            for (pin, x0) in m.pins.iter_mut().zip([-298, 302]) {
                pin.shape.get_or_insert_default().rect =
                    buffa::MessageField::some(at(x0, -300, x0 + 300, 300));
            }
            m.placed.get_or_insert_default().matched_terminals = m
                .pins
                .iter()
                .map(|p| p.shape.as_option().expect("pin shape").clone())
                .collect();
            // Keep the reproducer's graph order p, vp, q, vq too.
            graph(&mut m).nodes.swap(1, 2);
            if transposed {
                graph(&mut m).segments[0].direction = UP.into();
            }
            m.stated = vec![Statement {
                kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                    at: vec!["vp".into(), "vq".into()],
                    along: if transposed {
                        two_cuts::Axis::Y
                    } else {
                        two_cuts::Axis::X
                    }
                    .into(),
                    ..Default::default()
                }))),
                ..Default::default()
            }];
            let d = drawn(&m);
            for (owner, pin) in ["vp", "vq"].into_iter().zip(&m.pins) {
                let terminal = &pin.shape.rect;
                let cuts: Vec<_> = d
                    .shapes
                    .iter()
                    .filter(|s| s.owner == owner && s.shape.layer == "via1")
                    .collect();
                assert_eq!(cuts.len(), 2);
                // The ideal two-cut bound [-4,5] snaps to [-6,3].
                // Each emitted cut must keep the required 9 nm at all
                // terminal edges, including the review's -298 nm edge.
                for cut in cuts {
                    let r = &cut.shape.rect;
                    assert!(r.x0 - terminal.x0 >= 9, "{owner}: {r:?}");
                    assert!(r.y0 - terminal.y0 >= 9, "{owner}: {r:?}");
                    assert!(terminal.x1 - r.x1 >= 9, "{owner}: {r:?}");
                    assert!(terminal.y1 - r.y1 >= 9, "{owner}: {r:?}");
                }
            }
        }
    }

    #[test]
    fn a_decisions_first_non_via_member_is_named() {
        for member in ["missing", "p", "wire"] {
            let mut m = replay(&wire());
            m.decision
                .get_or_insert_default()
                .choices
                .push(lowering::CutChoice {
                    name: "choice".into(),
                    members: vec![
                        lowering::Member {
                            via: member.into(),
                            ..Default::default()
                        },
                        lowering::Member {
                            via: "later".into(),
                            ..Default::default()
                        },
                    ],
                    options: vec![lowering::CutOption {
                        ways: vec![lowering::CutWay {
                            cut: "via1".into(),
                            way: lowering::cut_choice::Way::ONE_CUT.into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            m.decision
                .get_or_insert_default()
                .chosen
                .push(lowering::Chosen {
                    choice: "choice".into(),
                    option: 2,
                    ..Default::default()
                });
            // Membership is by graph kind, not mere presence of the name.
            refused(
                drawing_of(&m),
                &format!(
                    "wire: the decision's choice 'choice' has member '{member}', which names no via of the graph"
                ),
            );
        }
    }

    #[test]
    fn duplicate_shared_empty_and_unmentioned_via_members_keep_the_drawing() {
        for kind in ["duplicate", "shared", "empty", "other"] {
            let mut m = replay(&wire());
            let member = |via: &str| lowering::Member {
                via: via.into(),
                cuts: vec!["via1".into()],
                ..Default::default()
            };
            let choice = |name: &str, members| lowering::CutChoice {
                name: name.into(),
                members,
                options: vec![lowering::CutOption {
                    ways: vec![lowering::CutWay {
                        cut: "via1".into(),
                        way: lowering::cut_choice::Way::ONE_CUT.into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            let decision = m.decision.get_or_insert_default();
            decision.choices.push(choice(
                "one",
                match kind {
                    "duplicate" => vec![member("vp"), member("vp")],
                    "empty" => vec![],
                    "other" => vec![member("vq")],
                    _ => vec![member("vp")],
                },
            ));
            // every_way restores X,Y,ONE; option 2 pins one cut.
            decision.chosen.push(lowering::Chosen {
                choice: "one".into(),
                option: 2,
                ..Default::default()
            });
            if kind == "shared" {
                decision.choices.push(choice("two", vec![member("vp")]));
                decision.chosen.push(lowering::Chosen {
                    choice: "two".into(),
                    option: 2,
                    ..Default::default()
                });
            }
            let Ok(Lowered::Drawn(d)) = drawing_of(&m) else {
                panic!("legal {kind}: {:?}", drawing_of(&m));
            };
            // Duplicate membership is legal; empty/other membership cannot
            // erase either via. Each requested stack still draws one cut.
            let d = messages::drawn_message(&d);
            assert_eq!(
                d.shapes
                    .iter()
                    .filter(|s| s.shape.layer == "via1")
                    .map(|s| s.owner.as_str())
                    .collect::<Vec<_>>(),
                ["vp", "vq"]
            );
            // Each cut is the 150 nm square at its via's returned point;
            // preserving only its owner would miss a malformed rectangle.
            let points =
                ["vp", "vq"].map(|name| d.points.iter().find(|p| p.name == name).expect("via"));
            for p in &points {
                assert_eq!(
                    box_of(&d, &p.name, "via1"),
                    (p.x - 75, p.y - 75, p.x + 75, p.y + 75)
                );
            }
            assert_eq!(points[0].y, points[1].y);
            assert_eq!(
                box_of(&d, "wire", "m2"),
                (
                    points[0].x - 70,
                    points[0].y - 70,
                    points[1].x + 70,
                    points[0].y + 70
                )
            );
        }
    }

    #[test]
    fn exports_copy_the_selected_segment_or_native_pin_and_check_port_net_and_finish() {
        for run in [false, true] {
            let mut m = wire();
            // The 140 nm middle window fixes mid=(0,0), between the
            // disjoint end windows. Both collinear segments have positive
            // length, so exporting one and exporting the run differ.
            m.pins
                .push(request_pin("mid", shape("m2", "x", rect(-70, -70, 70, 70))));
            graph(&mut m).nodes.push(pin("mid", "mid", NativeArea::OFF));
            graph(&mut m).segments[0].end = "mid".into();
            graph(&mut m)
                .segments
                .push(segment("tail", "m2", "mid", "vq", RIGHT, 0, false));
            graph(&mut m).exports.push(graph::Export {
                net: "x".into(),
                segment: "wire".into(),
                run,
                ..Default::default()
            });
            let d = drawn(&m);
            let p = d.points.iter().find(|p| p.name == "vp").expect("vp");
            let q = d.points.iter().find(|p| p.name == "vq").expect("vq");
            // A wire's 70 nm caps extend beyond its endpoints; the run
            // goes from vp to vq, while the selected segment ends at mid.
            let selected = rect(p.x - 70, -70, 70, 70);
            let whole = rect(p.x - 70, -70, q.x + 70, 70);
            assert_eq!(
                d.runs,
                [lowering::Run {
                    name: "wire".into(),
                    segments: vec!["wire".into(), "tail".into()],
                    ..Default::default()
                }]
            );
            assert_eq!(
                d.pins
                    .iter()
                    .map(|p| (
                        p.net.as_str(),
                        p.shape.layer.as_str(),
                        p.shape.net.as_str(),
                        &*p.shape.rect
                    ))
                    .collect::<Vec<_>>(),
                [("x", "m2", "x", if run { &whole } else { &selected })]
            );
        }
        let mut m = wire();
        graph(&mut m).exports.push(graph::Export {
            net: "absent".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "export Export(net='absent', segment='wire', run=False): needs a selected segment or pin and module port",
        );
        let mut m = wire();
        m.circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .ports[0]
            .name = "other".into();
        graph(&mut m).exports.push(graph::Export {
            net: "other".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        refused(
            first_of(&m),
            "export Export(net='other', segment='wire', run=False): wire is on x",
        );
        let mut m = wire();
        // Dropping an export removes only its port, not the conductor.
        graph(&mut m).exports.push(graph::Export {
            net: "x".into(),
            segment: "wire".into(),
            ..Default::default()
        });
        let exported = drawn(&m);
        graph(&mut m).exports.clear();
        let dropped = drawn(&m);
        assert!(dropped.pins.is_empty());
        assert_eq!(dropped.shapes, exported.shapes);
        let conductor = box_of(&dropped, "wire", "m2");
        assert_eq!(conductor.3 - conductor.1, 140);
        m.placed.get_or_insert_default().frozen = true;
        let Err(Stopped::Failed(f)) = first_of(&m) else {
            panic!("drawing in a finished cell is refused");
        };
        assert_eq!(
            *f,
            Failure::Invalid {
                kind: InvalidKind::CellError,
                text: "wire is finished and can't change".into()
            }
        );
        for frozen in [false, true] {
            let mut m = wire();
            graph(&mut m).nodes.truncate(1);
            graph(&mut m).segments.clear();
            graph(&mut m).exports.push(graph::Export {
                net: "x".into(),
                segment: "p".into(),
                ..Default::default()
            });
            m.placed.get_or_insert_default().frozen = frozen;
            if frozen {
                let Err(Stopped::Failed(f)) = first_of(&m) else {
                    panic!("finished cell refuses a new port");
                };
                assert_eq!(
                    *f,
                    Failure::Invalid {
                        kind: InvalidKind::CellError,
                        text: "wire is finished and can't change".into()
                    }
                );
            } else {
                let d = drawn(&m);
                // Native export is precisely its supplied window, no wire.
                assert_eq!(
                    d.pins,
                    [lowering::NetShape {
                        net: "x".into(),
                        shape: m.pins[0].shape.clone(),
                        ..Default::default()
                    }]
                );
                assert!(d.shapes.is_empty());
                graph(&mut m).exports[0].run = true;
                refused(
                    first_of(&m),
                    "export Export(net='x', segment='p', run=True): a run's export names one of its segments",
                );
            }
        }
    }

    #[test]
    fn negative_grid_terminates_with_a_tech_error_within_twenty_seconds() {
        let mut m = wire();
        m.rules.get_or_insert_default().grid_nm = -5;
        let (sent, answered) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = sent.send(first_of(&m));
        });
        // A backstop for the formerly unbounded least-length loop on a
        // wire. This is not a time policy on the metric solver.
        let found = answered
            .recv_timeout(std::time::Duration::from_secs(20))
            .expect("negative-grid refusal within 20 s");
        let Err(Stopped::Failed(f)) = found else {
            panic!("rules refuse the grid");
        };
        assert_eq!(
            *f,
            Failure::Invalid {
                kind: InvalidKind::TechError,
                text: "sky130A's descriptor gives a grid of -5 nm, which isn't positive".into()
            }
        );
    }
    #[test]
    fn four_boundary_wires_end_at_the_cell_edges_with_their_half_width_inside() {
        use circuit_rust_proto::ledare::port::Edge;
        use graph::{boundary::Side, segment::Direction as Along};
        for (side, along, edge, bounds, point) in [
            (
                Side::RIGHT,
                Along::RIGHT,
                Edge::RIGHT,
                (-70, -70, 1300, 70),
                (1230, 0),
            ),
            (
                Side::LEFT,
                Along::LEFT,
                Edge::LEFT,
                (-1100, -70, 70, 70),
                (-1030, 0),
            ),
            (
                Side::TOP,
                Along::UP,
                Edge::TOP,
                (-70, -70, 70, 1900),
                (0, 1830),
            ),
            (
                Side::BOTTOM,
                Along::DOWN,
                Edge::BOTTOM,
                (-70, -1700, 70, 70),
                (0, -1630),
            ),
        ] {
            let mut m = wire();
            m.pins.truncate(1);
            m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
            let g = graph(&mut m);
            g.nodes.truncate(1);
            g.nodes.push(boundary("edge", "m1", side));
            g.segments = vec![segment("wire", "m1", "p", "edge", along, 0, false)];
            g.exports.push(graph::Export {
                net: "x".into(),
                segment: "wire".into(),
                ..Default::default()
            });
            m.placed.get_or_insert_default().extent =
                buffa::MessageField::some(rect(-1100, -1700, 1300, 1900));
            let d = drawn(&m);
            let r = box_of(&d, "wire", "m1");
            let endpoint = d
                .points
                .iter()
                .find(|p| p.name == "edge")
                .expect("boundary point");
            // The unequal cell bounds exceed minimum area in each
            // direction. Each endpoint is 70 nm inside its own edge;
            // the 140 nm pin window fixes the other endpoint at (0,0).
            // Distinct x/y bounds expose using the other axis's edge.
            assert_eq!(r, bounds);
            assert_eq!((endpoint.x, endpoint.y), point);
            let wire = &d
                .shapes
                .iter()
                .find(|s| s.owner == "wire")
                .expect("wire")
                .shape;
            assert_eq!((wire.layer.as_str(), wire.net.as_str()), ("m1", "x"));
            assert_eq!(
                d.to_edges,
                [lowering::ToEdge {
                    segment: "wire".into(),
                    side: edge.into(),
                    shape: wire.clone(),
                    ..Default::default()
                }]
            );
            assert_eq!(
                d.meeting,
                [lowering::Meeting {
                    side: edge.into(),
                    shape: wire.clone(),
                    unexported: false,
                    ..Default::default()
                }]
            );
        }
    }

    #[test]
    fn an_own_completed_order_replays_once_and_a_stated_order_is_reported_once() {
        let mut m = replay(&wire());
        let row_box = rect(-2000, -1000, 2000, -200);
        m.native_rows.get_or_insert_default().rows[0].envelope =
            buffa::MessageField::some(row_box.clone());
        m.first
            .get_or_insert_default()
            .placed
            .get_or_insert_default()
            .native_rows = m.native_rows.clone();
        let mut row = object("block", row_box);
        row.row = "base".into();
        row.role = placed::object::Role::BOUND.into();
        m.first
            .get_or_insert_default()
            .objects
            .get_or_insert_default()
            .objects
            .push(row);
        let mut own = order(Direction::BOTTOM_TO_TOP, &["block", "wire"]);
        own.own = true;
        own.name = "completed: block below wire".into();
        own.layers = vec!["m2".into()];
        m.decision.get_or_insert_default().orders.push(own.clone());
        let Ok(Lowered::Drawn(d)) = drawing_of(&m) else {
            panic!("completed order replay: {:?}", drawing_of(&m));
        };
        let d = messages::drawn_message(&d);
        assert_eq!(d.orders, [own]);
        // The native row ends at -200. Its layerless bound asks the
        // graph's largest space (140), then the track's half width (70):
        // track.y >= -200+140+70=10. Lowest coordinates attain it.
        assert_eq!(box_of(&d, "wire", "m2").1, -200 + 140);
        assert_eq!(
            d.points
                .iter()
                .find(|p| p.name == "vp")
                .expect("track start")
                .y,
            10
        );
        let mut m = wire();
        m.objects
            .get_or_insert_default()
            .objects
            .push(object("block", rect(-2000, -1000, 2000, -200)));
        m.stated.push(statements_rust_proto::ledare::Statement {
            kind: Some(statements_rust_proto::ledare::statement::Kind::Ordered(
                Box::new(statements_rust_proto::ledare::Ordered {
                    first: "block".into(),
                    second: "wire".into(),
                    relation: statements_rust_proto::ledare::ordered::Relation::BELOW.into(),
                    ..Default::default()
                }),
            )),
            ..Default::default()
        });
        let d = drawn(&m);
        assert_eq!(d.orders_found, m.stated);
        // The one order that it took is the one stated.
        let found: Vec<&statements_rust_proto::ledare::Ordered> = d
            .orders_found
            .iter()
            .map(|s| match &s.kind {
                Some(statements_rust_proto::ledare::statement::Kind::Ordered(o)) => &**o,
                other => panic!("an order found: {other:?}"),
            })
            .collect();
        let taken: Vec<&statements_rust_proto::ledare::Ordered> =
            d.choices.orders.iter().map(|o| &*o.order).collect();
        assert_eq!(taken, found);
        // The pins alone permit wire.bottom=-310 (one cut's m1 pad
        // reaches 160 nm in y, then the wire reaches another 70).
        // block.top=-200 instead requires wire.bottom >= -200+140=-60.
        // This is stronger than the pin bound; unlike the own order above,
        // a stated order also separates the endpoint pads and may put the
        // wire higher still.
        assert!(box_of(&d, "wire", "m2").1 >= -200 + 140);
    }

    #[test]
    fn a_failed_single_cut_pass_returns_its_conflict_and_empty_carried_orders_and_crossings() {
        let mut m = wire();
        // Make the two pin bounds unequal: replaying one twice must not
        // give the returned conflict's other bound.
        let q = m.pins[1]
            .shape
            .get_or_insert_default()
            .rect
            .get_or_insert_default();
        q.x0 += 300;
        q.x1 += 300;
        // Its pin windows force vp.x < vq.x; the opposite order
        // requires vp.x >= vq.x plus both pads and their spacing.
        graph(&mut m)
            .orders
            .push(order(Direction::LEFT_TO_RIGHT, &["vq", "vp"]));
        let Err(Stopped::Failed(f)) = first_of(&m) else {
            panic!("positive cycle");
        };
        let encoded = messages::failure_message(&f).expect("failure message");
        let Some(lowering::__buffa::oneof::failure::Failure::Conflict(c)) = encoded.failure else {
            panic!("conflict: {f:?}");
        };
        // One-cut m1 pads reach 75+55=130 nm in x, so the pin windows
        // give q.x >= 900+130=1030 and p.x <= -600-130=-730.
        // The attachments equate vq=q and vp=p. The reversed order's
        // m2 pads reach 75+85=160, hence vp.x-vq.x >= 2*160+140=460.
        // These five rows add to 0 >= 1030+460+730=2220 nm. Check their
        // actual terms and bounds: any nonempty conflict is insufficient.
        assert_eq!(c.conflict.grid, 5);
        assert_eq!(
            c.conflict
                .rows
                .iter()
                .map(|r| (
                    r.terms
                        .iter()
                        .map(|t| (t.variable.as_str(), t.coefficient))
                        .collect::<Vec<_>>(),
                    r.lower,
                    r.upper
                ))
                .collect::<Vec<_>>(),
            [
                (vec![("q.x", 1)], 1030 / 5, None),
                (vec![("vq.x", 1), ("q.x", -1)], 0, Some(0)),
                (vec![("vp.x", 1), ("vq.x", -1)], 460 / 5, None),
                (vec![("p.x", 1), ("vp.x", -1)], 0, Some(0)),
                (vec![("p.x", -1)], 730 / 5, None),
            ]
        );
        assert!(c.orders.is_empty());
        assert!(
            c.crossings
                .as_option()
                .expect("computed crossings, rather than unset")
                .crossings
                .is_empty()
        );
    }

    #[test]
    fn a_missing_width_precedes_a_later_empty_pad_for_first_and_needed_room() {
        for missing_width in [false, true] {
            let mut m = wire();
            graph(&mut m).nodes.truncate(3);
            graph(&mut m).segments.clear();
            if let Some(graph::node::Kind::Via(v)) = &mut graph(&mut m).nodes[2].kind {
                v.top = "m3".into();
            }
            let layout = m
                .rules
                .get_or_insert_default()
                .layout
                .get_or_insert_default();
            for r in &mut layout.rules {
                if r.layer == "m3" && r.other == "via2" {
                    r.enclosure_nm = Some(-100);
                    r.end_enclosure_nm = Some(-100);
                }
            }
            if missing_width {
                layout
                    .layers
                    .iter_mut()
                    .find(|l| l.name == "m2")
                    .expect("m2")
                    .min_width_nm = 0;
            }
            let first = first_of(&m);
            let needed = needed_room(&request(&m), Limits::DEFAULT, &mut Vec::new());
            // Via1's m2 pad reads its width before via2's m3 pad is
            // checked. The latter has 200+2*(-100)=0 nm on a side.
            if missing_width {
                for result in [first, needed] {
                    let Err(Stopped::Failed(f)) = result else {
                        panic!("rules error");
                    };
                    assert_eq!(
                        *f,
                        Failure::Invalid {
                            kind: InvalidKind::TechError,
                            text: "sky130A's layout rules don't give the m2 width".into()
                        }
                    );
                }
            } else {
                // The room that the request needs builds the same pads,
                // and ends at the same refusal, where it went on to no room.
                let empty = "vp: its m3 pad around its via2 cuts, enclosing them by -100 nm on their sides and -100 nm on their ends, empty";
                refused(first, empty);
                refused(needed, empty);
            }
        }
    }

    #[test]
    fn reversing_overflowing_vias_names_the_first_pad_that_cannot_be_drawn() {
        for reverse in [false, true] {
            let mut m = wire();
            let x = (i64::MAX / 5) * 5 - 75;
            for (p, y) in m.pins.iter_mut().zip([0, 1000]) {
                p.shape = buffa::MessageField::some(shape(
                    "m1",
                    "x",
                    rect(x - 75, y - 75, x + 75, y + 75),
                ));
            }
            let layout = m
                .rules
                .get_or_insert_default()
                .layout
                .get_or_insert_default();
            for r in &mut layout.rules {
                if r.other == "via1" && (r.layer == "m1" || r.layer == "m2") {
                    let e = if r.layer == "m1" { 0 } else { 85 };
                    r.enclosure_nm = Some(e);
                    r.end_enclosure_nm = Some(e);
                }
            }
            graph(&mut m).segments[0].direction = UP.into();
            if reverse {
                graph(&mut m).nodes.swap(2, 3);
            }
            // A 150 nm window fixes each via's centre. m2 encloses
            // its cut by 85, so its right edge is x+75+85, beyond i64.
            let edge = i128::from(x) + 75 + 85;
            let via = if reverse { "vq" } else { "vp" };
            refused(
                first_of(&m),
                &format!(
                    "m2 (x) of {via}: its right edge at {edge} nm, past the 64 bits in which a shape holds its rectangle"
                ),
            );
        }
    }
    #[test]
    fn discovery_reports_candidates_in_found_order_and_preserves_dotted_net_identity() {
        let mut m = wire();
        // Graph order vq,vp opposes lexical order vp,vq, so sorting the
        // returned groups cannot accidentally preserve the expectation.
        graph(&mut m).nodes.swap(2, 3);
        // A legal witness uses y=-310: the wire's upper edge is -240,
        // 140 nm below the obstacle. A two-cut X pad reaches 160 nm in
        // y on m1, so these windows contain it at that height.
        for p in &mut m.pins {
            p.shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default()
                .y0 = -600;
            p.shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default()
                .y1 = 600;
        }
        let obstacle = shape("m2", "other.net", rect(-100, -100, 100, 100));
        m.placed
            .get_or_insert_default()
            .shapes
            .push(obstacle.clone());
        let mut holder = object("metal.other.net", rect(-100, -100, 100, 100));
        holder.net = "other.net".into();
        holder.layers = vec!["m2".into()];
        m.objects.get_or_insert_default().objects.push(holder);
        let d = drawn(&m);
        let discovery = d.discovery.as_option().expect("discovery");
        // Unrelated vias at opposite pins make separate groups, in graph
        // order. The obstacle lies between the wire's x-constrained ends,
        // so only below/above can satisfy the final solve.
        assert_eq!(
            discovery
                .groups
                .iter()
                .map(|g| g.vias.clone())
                .collect::<Vec<_>>(),
            [vec!["vq"], vec!["vp"]]
        );
        assert_eq!(discovery.passes.len(), 2);
        for found in &discovery.passes {
            let candidates = found.candidates.as_option().expect("completion ran");
            assert!(candidates.forced.is_empty());
            assert_eq!(candidates.pairs.len(), 1);
            let relations = &candidates.pairs[0].relations;
            // The rule offers all four relations before the solve bars
            // the horizontal ones. Earlier graph item wire goes above
            // the holder first, then below, left and right.
            assert_eq!(
                relations
                    .iter()
                    .map(|r| (
                        r.direction.as_known(),
                        r.items.clone(),
                        r.layers.clone(),
                        r.own
                    ))
                    .collect::<Vec<_>>(),
                [
                    (
                        Some(Direction::BOTTOM_TO_TOP),
                        vec!["metal.other.net".into(), "wire".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::BOTTOM_TO_TOP),
                        vec!["wire".into(), "metal.other.net".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::LEFT_TO_RIGHT),
                        vec!["wire".into(), "metal.other.net".into()],
                        vec!["m2".into()],
                        true
                    ),
                    (
                        Some(Direction::LEFT_TO_RIGHT),
                        vec!["metal.other.net".into(), "wire".into()],
                        vec!["m2".into()],
                        true
                    )
                ]
            );
        }
        assert!(discovery.passes[0].clusters.as_option().is_none());
        assert!(discovery.passes[1].clusters.as_option().is_some());
        // There are no arrays under these rules, hence an explicit empty
        // selection. A dotted net remains whole in the returned order.
        assert!(discovery.passes[1].clusters.pairs.is_empty());
        // Both vertical separations have the same wire length; graph
        // order prefers wire above holder, so its bottom is at least
        // holder.top+140. Check the whole relation, not just one member.
        assert_eq!(
            d.orders
                .iter()
                .map(|o| (
                    o.direction.as_known(),
                    o.items.clone(),
                    o.layers.clone(),
                    o.own
                ))
                .collect::<Vec<_>>(),
            [(
                Some(Direction::BOTTOM_TO_TOP),
                vec!["metal.other.net".into(), "wire".into()],
                vec!["m2".into()],
                true
            )]
        );
        let r = box_of(&d, "wire", "m2");
        assert!(r.1 >= 100 + 140);
        // Without a completed order the proof's public failure must
        // carry the entire dotted net, as well as the holder's name.
        let bare = replay(&m);
        let Err(Stopped::Failed(f)) = drawing_of(&bare) else {
            panic!("missing order lacks a proof");
        };
        let Failure::Unproven(f) = *f else {
            panic!("unproven separation");
        };
        let failures::Lacking::Unseparated(pair) = f.lacking else {
            panic!("unseparated pair");
        };
        assert_eq!(
            (
                pair.first.as_str(),
                pair.first_net.as_str(),
                pair.second.as_str(),
                pair.second_net.as_str()
            ),
            ("wire", "x", "metal.other.net", "other.net")
        );
        let mut replay = replay(&m);
        replay.decision.get_or_insert_default().orders = d.orders.clone();
        replay.decision.get_or_insert_default().discovery = d.discovery.clone();
        let Ok(Lowered::Drawn(again)) = drawing_of(&replay) else {
            panic!("discovery replay");
        };
        assert_eq!(messages::drawn_message(&again).discovery, d.discovery);
    }
}

/// Result boundaries reached through the program's passes, on explicit geometry.
mod program_boundaries {
    use super::*;
    use circuit_rust_proto::ledare::{self as circuit, module};
    use request_testing::graph::{self, pin::NativeArea};
    use request_testing::{descriptor, pin, request_pin, shape, via};

    fn named(rows: &[&str]) -> placed::Align {
        placed::Align {
            align: Some(placed::align::Align::Rows(Box::new(placed::align::Named {
                rows: rows.iter().map(|r| r.to_string()).collect(),
                ..Default::default()
            }))),
            ..Default::default()
        }
    }

    /// A 140 nm m1 wire between two 140 nm square windows. Each window
    /// fixes its point, so the wire is [-70,1070] x [-70,70], 159600 nm².
    fn wire() -> lowering::Request {
        let mut m = lowering::Request {
            completion: lowering::request::Completion::RULE.into(),
            rules: buffa::MessageField::some(descriptor("sky130A")),
            ..Default::default()
        };
        let c = m.circuit.get_or_insert_default();
        c.name = "boundary".into();
        let module = c.module.get_or_insert_default();
        module.name = "boundary".into();
        module.kind = module::Kind::MANUFACTURABLE.into();
        module.body = Some(module::Body::Netlist(Box::new(circuit::Netlist {
            nets: vec!["x".into()],
            ..Default::default()
        })));
        for (name, x) in [("p", 0), ("q", 1000)] {
            let window = shape("m1", "x", rect(x - 70, -70, x + 70, 70));
            m.placed.get_or_insert_default().shapes.push(window.clone());
            m.pins.push(request_pin(name, window));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m)
            .segments
            .push(segment("wire", "m1", "p", "q", RIGHT, 0, false));
        m.objects.get_or_insert_default();
        m
    }

    fn netlist(m: &mut lowering::Request) -> &mut circuit::Netlist {
        let Some(module::Body::Netlist(n)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            panic!("a netlist");
        };
        n
    }

    fn first_of(m: &lowering::Request) -> Result<Lowered, Stopped> {
        first(&request(m), Limits::DEFAULT, &mut Vec::new())
    }

    pub(super) fn drawn(m: &lowering::Request) -> lowering::Drawn {
        let found = first_of(m);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}")
        };
        messages::drawn_message(&d)
    }

    fn refused(found: Result<Lowered, Stopped>, wanted: &str) {
        assert!(
            matches!(found, Err(Stopped::Failed(ref f)) if **f == Failure::Refused {
                kind: RefusedKind::Request, text: wanted.into()
            }),
            "{found:?}; wanted {wanted}"
        );
    }

    fn wire_box(d: &lowering::Drawn) {
        let wire = d.shapes.iter().find(|s| s.owner == "wire").expect("wire");
        assert_eq!(wire.shape.layer, "m1");
        assert_eq!(wire.shape.net, "x");
        assert_eq!(
            wire.shape.rect.as_option().unwrap(),
            &rect(-70, -70, 1070, 70)
        );
    }

    /// Two recognized one-finger MOSFET channels with an equal-metal intent.
    /// Poly spans the channel; the two adjacent net-labelled diff pieces
    /// identify source and drain without adding any conductor above it.
    fn gates(m: &mut lowering::Request, channels: [(i64, i64, i64, i64); 2]) {
        let n = netlist(m);
        n.nets
            .extend(["g", "s", "d1", "d2", "b", "z"].map(String::from));
        for (name, drain) in [("M1", "d1"), ("M2", "d2")] {
            n.devices.push(circuit::Device {
                name: name.into(),
                kind: Some(circuit::device::Kind::Mosfet(Box::new(circuit::Mosfet {
                    d: drain.into(),
                    g: "g".into(),
                    s: "s".into(),
                    b: "b".into(),
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                }))),
                ..Default::default()
            });
        }
        n.intents.push(circuit::Intent {
            kind: Some(circuit::intent::Kind::Match(Box::new(
                circuit::MatchGroup {
                    members: vec!["M1".into(), "M2".into()],
                    geometry: vec![circuit::match_group::Geometry::EQUAL_METAL_COVERAGE.into()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        graph(m).same_metals.push(graph::SameMetal {
            name: "equal".into(),
            members: vec!["M1".into(), "M2".into()],
            coverage: graph::same_metal::Coverage::EQUAL.into(),
            ..Default::default()
        });
        for ((x0, y0, x1, y1), drain) in channels.into_iter().zip(["d1", "d2"]) {
            for (layer, net, r) in [
                ("diff", "", rect(x0, y0, x1, y1)),
                ("poly", "g", rect(x0, y0 - 100, x1, y1 + 100)),
                ("diff", "s", rect(x0 - 200, y0, x0, y1)),
                ("diff", drain, rect(x1, y0, x1 + 200, y1)),
            ] {
                m.placed
                    .get_or_insert_default()
                    .shapes
                    .push(shape(layer, net, r));
            }
        }
    }

    #[test]
    fn a_wires_place_over_gates_of_equal_coverage_is_an_open_choice() {
        // One m3 wire, 300 nm wide, from a window 6 um wide below two
        // matched gates' channels to one above them, (0, 0)-(500, 1000) and
        // (1000, 0)-(1500, 1000), whose coverage is to be equal, its x free:
        // where it stands across the channels, its edges at x - 150 and x +
        // 150 meet the channels' edges, 0, 500, 1000 and 1500, at eight x,
        // -150, 150, 350, 650, 850, 1150, 1350 and 1650, so it stands in one
        // of nine places, a choice of the solve's, of its rows' own. At a
        // work limit of 1e-9 units the single-cut pass's solve meets it, and
        // names that one choice among the places by a matched group's gates:
        // a record that counted only `one_of`'s choices names none, and one
        // that counted the places nine.
        let mut m = wire();
        m.pins.clear();
        *graph(&mut m) = Default::default();
        m.placed = Default::default();
        for (name, y0, y1) in [("p", -500, -200), ("q", 1500, 1800)] {
            m.pins.push(request_pin(
                name,
                shape("m3", "x", rect(-3000, y0, 3000, y1)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m)
            .segments
            .push(segment("wire", "m3", "p", "q", UP, 0, false));
        gates(&mut m, [(0, 0, 500, 1000), (1000, 0, 1500, 1000)]);
        let tiny = Limits {
            work: 1e-9,
            ..Limits::DEFAULT
        };
        let found = first(&request(&m), tiny, &mut Vec::new());
        let Err(Stopped::Failed(failure)) = found else {
            panic!("a failure: {found:?}");
        };
        let Failure::WorkLimit {
            pass,
            open: Some(open),
            ..
        } = *failure
        else {
            panic!("a work limit that names what its pass left open: {failure:?}");
        };
        assert_eq!(pass, Pass::SingleCut);
        assert_eq!(
            open,
            failures::OpenChoices {
                same_metal: 1,
                ..Default::default()
            }
        );
    }

    #[test]
    fn huge_uncovered_equal_gates_leave_the_pinned_wire_unchanged() {
        let mut m = wire();
        let (w, h, x) = (1_i64 << 32, 1_i64 << 31, 1_000_000);
        // Each channel is 2^32 * 2^31 = 2^63 nm², beyond signed i64.
        // All routing ends by x=1070, before either gate's x=1,000,000:
        // both measured shares are exactly zero on every conductor.
        gates(
            &mut m,
            [(x, 0, x + w, h), (x, h + 1000, x + w, 2 * h + 1000)],
        );
        let d = drawn(&m);
        wire_box(&d);
        assert_eq!(d.kept.len(), 1);
        let Some(statements_rust_proto::ledare::statement::Kind::SameMetal(s)) = &d.kept[0].kind
        else {
            panic!("equal-metal statement")
        };
        assert_eq!(s.members, vec!["M1", "M2"]);
        assert_eq!(
            s.coverage.as_known(),
            Some(statements_rust_proto::ledare::same_metal::Coverage::EQUAL)
        );
    }

    fn covered(margin: i128) -> lowering::Request {
        let mut m = wire();
        let a = i64::MAX - 999;
        let top = a - 10_000_000;
        let y = top + 1000;
        gates(&mut m, [(-a, -a, a, top), (0, y, 1000, y + 1000)]);
        let width = 2 * i128::from(a);
        // Two disjoint pin squares already contribute 2*140²=39200.
        // Fill disjoint full-width bands and one remainder strip to give
        // M1 exactly i128::MAX-margin of fixed m1 coverage. No band is
        // within 930 nm of the new wire. M2 is half covered, so both
        // shares differ by much less than 1%, independent of the margin.
        let left = i128::MAX - margin - 39_200 - width * (i128::from(a) - 1000);
        let (rows, extra) = (left.div_euclid(width), left.rem_euclid(width));
        let rows = i64::try_from(rows).unwrap();
        let end = i64::try_from(-i128::from(a) + extra).unwrap();
        for r in [
            rect(-a, -a, a, -1000),
            rect(-a, 1000, a, 1000 + rows),
            rect(-a, 1000 + rows, end, 1001 + rows),
            rect(0, y, 500, y + 1000),
        ] {
            m.placed
                .get_or_insert_default()
                .shapes
                .push(shape("m1", "z", r));
        }
        m
    }

    #[test]
    fn drawing_checks_the_exact_128_bit_coverage_limit_after_adding_the_wire() {
        // The wire contributes 1140*140 - 2*140² = 120400 nm²
        // beyond the pin squares. Margin 120400 fits exactly; 120399
        // overflows by one. Measuring only the snapshot misses the latter;
        // refusing equality loses the former.
        wire_box(&drawn(&covered(120_400)));
        refused(
            first_of(&covered(120_399)),
            "equal: M1's gate at (-9.22337e+15, -9.22337e+15)-(9.22337e+15, 9.22337e+15) um: its area under m1, past the 128 bits in which the rules measure an area",
        );
    }

    #[test]
    fn a_missing_circuit_net_is_refused_when_the_wire_is_drawn() {
        let mut m = wire();
        netlist(&mut m).nets.clear();
        // Connectivity infers x from the pins, but drawing must check the
        // module's nets too, before accepting any generated x conductor.
        refused(first_of(&m), "boundary has no net 'x'");
    }

    #[test]
    fn benign_spacing_is_returned_with_the_derived_wire() {
        let mut m = wire();
        netlist(&mut m).nets.push("y".into());
        for (net, x) in [("x", -5140), ("y", 5000)] {
            m.placed.get_or_insert_default().shapes.push(shape(
                "m2",
                net,
                rect(x, -1000, x + 140, 1000),
            ));
        }
        graph(&mut m).spacings.push(graph::Spacing {
            name: "xy".into(),
            a: vec!["x".into()],
            b: vec!["y".into()],
            times: 2,
            ..Default::default()
        });
        let d = drawn(&m);
        wire_box(&d);
        // Fixed m2 bars have a 10,000 nm gap > 2*140=280; the m1
        // wire is unchanged. The caller still needs the spacing statement.
        assert_eq!(d.kept.len(), 1);
        let Some(statements_rust_proto::ledare::statement::Kind::Spaced(s)) = &d.kept[0].kind
        else {
            panic!("spacing")
        };
        assert_eq!(
            (s.a.clone(), s.b.clone(), s.times),
            (vec!["x".to_string()], vec!["y".to_string()], 2)
        );
    }

    #[test]
    fn extreme_shield_geometry_without_routed_m3_is_benign_even_without_a_wire() {
        use statements_rust_proto::ledare::{Shielded, Statement, statement};
        for r in [
            rect(i64::MAX - 999, 0, i64::MAX - 799, 5000),
            rect(-(1_i64 << 62) - 1000, 0, (1_i64 << 62) + 1000, 5000),
        ] {
            for routed in [true, false] {
                let mut m = wire();
                netlist(&mut m).nets.extend(["s".into(), "g".into()]);
                m.stated.push(Statement {
                    kind: Some(statement::Kind::Shielded(Box::new(Shielded {
                        net: "s".into(),
                        by: "g".into(),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
                m.placed
                    .get_or_insert_default()
                    .shapes
                    .push(shape("m3", "s", r.clone()));
                if !routed {
                    graph(&mut m).nodes.clear();
                    graph(&mut m).segments.clear();
                }
                let d = drawn(&m);
                // No generated m3 column asks for a shield gap: neither
                // the overflowing midpoint sum nor the >i64 span may
                // force a narrowing of this unused m3 rectangle.
                if routed {
                    wire_box(&d);
                } else {
                    assert!(d.shapes.is_empty());
                }
            }
        }
    }

    #[test]
    fn discovery_returns_ordered_nonempty_selection_on_both_cut_layers() {
        let mut m = wire();
        m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
        // Stack encounter order is via2 then via1, opposite lexical order.
        // Give the upper cut distinct, grid-aligned array figures too.
        for cut in &mut m
            .rules
            .get_or_insert_default()
            .layout
            .get_or_insert_default()
            .cuts
        {
            match cut.name.as_str() {
                "via1" => cut.name = "via2".into(),
                "via2" => {
                    cut.name = "via1".into();
                    cut.array_space_nm = 380;
                    cut.array_reach_nm = 420;
                }
                _ => {}
            }
        }
        for rule in &mut m
            .rules
            .get_or_insert_default()
            .layout
            .get_or_insert_default()
            .rules
        {
            match rule.other.as_str() {
                "via1" => rule.other = "via2".into(),
                "via2" => rule.other = "via1".into(),
                _ => {}
            }
        }
        m.pins.clear();
        m.placed = Default::default();
        *graph(&mut m) = Default::default();
        for (name, y) in [("z.lower", 0), ("a.upper", 3300)] {
            let window = shape("m1", "x", rect(-3000, y - 1150, 3000, y + 1150));
            let rows = native(&mut m);
            rows.rows.insert(
                0,
                placed::Row {
                    name: name.into(),
                    offset: y,
                    envelope: buffa::MessageField::some(window.rect.as_option().unwrap().clone()),
                    rail: buffa::MessageField::some(placed::Contact {
                        name: name.into(),
                        shape: buffa::MessageField::some(window.clone()),
                        region: window.rect.clone(),
                        kind: placed::contact::Kind::RAIL.into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            m.pins.push(request_pin(name, window));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
            graph(&mut m)
                .nodes
                .push(via(&format!("v.{name}"), "m1", "m3", Some(name), None));
        }
        native(&mut m).least = vec![0];
        native(&mut m).stated = vec![gap(1000, false)];
        graph(&mut m).segments.push(segment(
            "column",
            "m3",
            "v.z.lower",
            "v.a.upper",
            UP,
            2300,
            false,
        ));
        graph(&mut m).widths.push(graph::Width {
            name: "array".into(),
            nets: vec!["x".into()],
            nm: 2300,
            ..Default::default()
        });
        let d = drawn(&m);
        let discovery = d.discovery.as_option().expect("discovery");
        // A 2300-nm region inset by 60 holds four cuts on each axis:
        // via2: 4*260+3*360=2120; via1: 4*260+3*380=2180.
        // Discovery frees the 1000-nm stated row gap to its least 0.
        // The cut-box gaps are 2300-2120=180 and 2300-2180=120,
        // within their respective reaches 400 and 420. Each via is an
        // array at its own space, so neither is tight. Pair layers and
        // members sort lexically, opposite stack and node encounter;
        // the gap mapping keeps stack encounter order. Its past bounds
        // are reach+grid: 400+5=405 and 420+5=425.
        assert_eq!(discovery.passes.len(), 2);
        assert!(discovery.passes[0].clusters.as_option().is_none());
        let clusters = discovery.passes[1].clusters.as_option().expect("selection");
        assert_eq!(
            clusters
                .pairs
                .iter()
                .map(|p| (p.layer.as_str(), p.vias.clone()))
                .collect::<Vec<_>>(),
            [
                (
                    "via1",
                    vec!["v.a.upper".to_string(), "v.z.lower".to_string()]
                ),
                (
                    "via2",
                    vec!["v.a.upper".to_string(), "v.z.lower".to_string()]
                )
            ]
        );
        assert_eq!(
            clusters
                .gaps
                .iter()
                .map(|g| (g.layer.as_str(), g.space, g.past))
                .collect::<Vec<_>>(),
            [("via2", 360, 405), ("via1", 380, 425)]
        );
        assert!(clusters.tight.is_empty());
        assert!(clusters.before.is_empty());
    }

    /// The room request needs only the failure's y-axis eligibility here.
    /// Its two rows are wire.y >= row.upper and wire.y <= row.upper-5,
    /// a positive cycle of one 5 nm grid step. No recorded fields are read.
    fn room_entry(m: &lowering::Request) -> Result<Lowered, Stopped> {
        room_carrying(m, Vec::new())
    }

    /// `room_entry`, the failed lowering having stated `orders`, which a
    /// room of frames side by side builds again on the rows as placed.
    fn room_carrying(
        m: &lowering::Request,
        orders: Vec<graph::SpatialOrder>,
    ) -> Result<Lowered, Stopped> {
        let r = request::RoomRequest {
            request: request(m),
            conflict: metric::Conflict {
                rows: vec![
                    metric::Row::new(&[("wire.y", 1), ("$row.upper", -1)], 0, None, "above"),
                    metric::Row::new(&[("$row.upper", 1), ("wire.y", -1)], 1, None, "below"),
                ],
                grid: 5,
                factors: None,
                of: 2,
                stopped: String::new(),
                off_grid: false,
                chooses: false,
                parts: Vec::new(),
                sites: None,
            },
            orders,
            crossings: BTreeSet::new(),
        };
        room_of(&r, Limits::DEFAULT, &mut Vec::new())
    }

    fn needed(m: &lowering::Request) -> Result<Lowered, Stopped> {
        needed_room(&request(m), Limits::DEFAULT, &mut Vec::new())
    }

    /// Two empty 200 nm rows, 800 nm apart, whose least gap is 200.
    /// No routing, contacts or shapes can hide a preamble/row refusal.
    fn stack() -> lowering::Request {
        let mut m = wire();
        m.pins.clear();
        *graph(&mut m) = Default::default();
        m.placed = Default::default();
        for (name, y) in [("upper", 1000), ("lower", 0)] {
            native(&mut m).rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(rect(-500, y, 500, y + 200)),
                ..Default::default()
            });
        }
        native(&mut m).least = vec![200];
        native(&mut m).stated = vec![gap(800, false)];
        m
    }

    fn framed_rows() -> lowering::Request {
        let mut m = stack();
        *native(&mut m) = request_testing::frames_rows();
        netlist(&mut m).nets.extend(["left".into(), "right".into()]);
        m
    }

    fn no_room(found: Result<Lowered, Stopped>) {
        assert!(matches!(found, Ok(Lowered::NoRoom)), "{found:?}");
    }

    fn row_gap(found: Result<Lowered, Stopped>, least: i64) {
        let Ok(Lowered::Room(r)) = found else {
            panic!("a room: {found:?}")
        };
        let gaps = r.gaps.as_ref().expect("determined gaps");
        assert_eq!(gaps.len(), 1);
        assert_eq!(
            (
                gaps[0].upper.as_str(),
                gaps[0].lower.as_str(),
                gaps[0].placed,
                gaps[0].least
            ),
            ("upper", "lower", 800, least)
        );
    }

    fn frame_room(found: Result<Lowered, Stopped>) {
        let Ok(Lowered::Room(r)) = found else {
            panic!("a frame room: {found:?}")
        };
        // Envelopes [0,100] and [1000,1100] leave 1000-100=900.
        // A room keeps that placed floor, above the 140 nm m1 space.
        assert!(r.framed);
        assert_eq!(r.frames.len(), 1);
        assert_eq!((r.frames[0].placed, r.frames[0].least), (900, 900));
        assert!(r.gaps.as_ref().unwrap().is_empty());
        assert!(r.conflict.is_none());
    }

    #[test]
    fn a_carried_order_that_the_framed_build_refuses_ends_the_room() {
        // Frames side by side whose failed lowering stated an order of
        // objects that the request doesn't hold: the room builds again,
        // after the single-cut pass's constraints, which don't read it,
        // those of the graph with that order on the rows as placed
        // (`room_made`'s `built`), which refuse it in its words, as the
        // first request with the order stated refuses it. That ends the
        // room (`room_failed`), where it went on to the single-cut pass's
        // room, which the room carrying no order still gives; a build that
        // a conflict stops goes on to it (the handler's control,
        // `a_rooms_builds_go_on_only_past_a_conflict_and_end_at_any_other_failure`).
        let m = framed_rows();
        let unknown = graph::SpatialOrder {
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["row.lower".into(), "row.upper".into()],
            ..Default::default()
        };
        let words = "orders[0]: unknown or empty object row.lower";
        frame_room(room_entry(&m));
        refused(room_carrying(&m, vec![unknown.clone()]), words);
        let mut ordered = m;
        graph(&mut ordered).orders.push(unknown);
        refused(first_of(&ordered), words);
    }

    /// Three empty rows of `m`, 200 nm tall, 1 um apart, `upper` from y =
    /// 5000, `middle` from 4000 and `lower` from 3000, whose least gaps
    /// are 200 nm: upper's gap to middle pinned at 800 nm, middle's to
    /// lower at least 0 nm.
    fn three_rows(m: &mut lowering::Request) {
        for (name, y) in [("upper", 5000), ("middle", 4000), ("lower", 3000)] {
            native(m).rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(rect(-500, y, 500, y + 200)),
                ..Default::default()
            });
        }
        native(m).least = vec![200, 200];
        native(m).stated = vec![gap(800, false), gap(0, true)];
    }

    /// What `m`'s first request left open where its first call of the
    /// metric's solver ran out of a budget of 1e-9 units, less than loading
    /// a model takes, and the pass whose solve made it.
    fn out_of_budget(m: &lowering::Request) -> (Pass, failures::OpenChoices) {
        let tiny = Limits {
            budget: 1e-9,
            ..Limits::DEFAULT
        };
        let found = first(&request(m), tiny, &mut Vec::new());
        let Err(Stopped::Failed(failure)) = found else {
            panic!("a failure: {found:?}");
        };
        let Failure::WorkLimit {
            pass,
            limited,
            open: Some(open),
        } = *failure
        else {
            panic!("a work limit that names what its pass left open: {failure:?}");
        };
        assert_eq!(limited.limit, Limit::Budget(1e-9));
        (pass, open)
    }

    #[test]
    fn a_gap_is_open_where_the_pass_widens_it() {
        // Three empty rows, their gaps upper to middle pinned and middle to
        // lower at least 0 nm (`three_rows`), and frames side by side, their
        // gap at least 0 nm (`frames_rows`), each alone: the single-cut
        // pass, which frees every gap, solves the rows' span with the
        // metric, whose first call runs out of a tiny budget, and names its
        // gaps open, both of the rows', the pinned among them, and the one
        // between the frames, whose one row each holds no gap between rows.
        // A record that counted the gaps that the layout leaves free in
        // every pass says 1 of the rows'; one that counted the rows whose
        // offsets the solve decides says 1 of the frames' rows, the right
        // frame's, and, below, 2 of the decide pass's.
        let mut rows = stack();
        *native(&mut rows) = placed::Rows::default();
        three_rows(&mut rows);
        let (pass, open) = out_of_budget(&rows);
        assert_eq!(
            (pass, open.row_gaps, open.frame_gaps),
            (Pass::SingleCut, 2, 0)
        );
        let (pass, open) = out_of_budget(&framed_rows());
        assert_eq!(
            (pass, open.row_gaps, open.frame_gaps),
            (Pass::SingleCut, 0, 1)
        );
        // The one via between the pins, its m2 wire to `q`'s m2 window,
        // whose cuts the decide pass chooses, beside the three rows: it
        // draws at a build's limits; where its decide pass's solve, which
        // holds the via's binaries, stops at its work limit (`Choosing`),
        // it names the via's room and the one gap that the layout lets
        // widen, middle to lower, as the pinned one isn't.
        let mut via = super::program_wiring::wire();
        graph(&mut via).nodes.pop();
        graph(&mut via).segments[0].end = "q".into();
        via.pins[1].shape.get_or_insert_default().layer = "m2".into();
        three_rows(&mut via);
        assert!(matches!(first_of(&via), Ok(Lowered::Drawn(_))));
        let (pass, open) = super::program_wiring::left_open(&via, super::program_wiring::Choosing);
        assert_eq!(pass, Pass::Decide);
        assert_eq!(
            open,
            failures::OpenChoices {
                rooms: vec!["vp".into()],
                row_gaps: 1,
                ..Default::default()
            }
        );
    }

    #[test]
    fn room_entries_distinguish_pinned_free_empty_and_absent_stacks() {
        let m = stack();
        // No routing asks more than the PDK's 200. The first request
        // leaves the pinned 800 gap; both room entries keep the placed
        // floor, even when reporting frees a pinned dimension.
        assert!(matches!(first_of(&m), Ok(Lowered::Drawn(_))));
        row_gap(room_entry(&m), 800);
        row_gap(needed(&m), 800);
        let mut free = m.clone();
        native(&mut free).stated = vec![gap(0, true)];
        row_gap(needed(&free), 800);
        // A free gap may widen, never shrink below its placed floor.
        assert!(matches!(first_of(&free), Ok(Lowered::Drawn(_))));
        for absent in [false, true] {
            let mut empty = m.clone();
            empty.placed.get_or_insert_default().native_rows = if absent {
                Default::default()
            } else {
                buffa::MessageField::some(placed::Rows::default())
            };
            assert!(matches!(first_of(&empty), Ok(Lowered::Drawn(_))));
            no_room(room_entry(&empty));
            no_room(needed(&empty));
        }
    }

    #[test]
    fn native_pad_refusal_is_not_replayed_as_a_room_build_failure() {
        let mut m = stack();
        let window = shape("m1", "x", rect(-200, -500, 200, 500));
        m.placed.get_or_insert_default().shapes.push(window.clone());
        m.pins.push(request_pin("p", window));
        graph(&mut m).nodes = vec![
            pin("p", "p", NativeArea::REQUIRED),
            via("v", "m1", "m2", Some("p"), None),
        ];
        m.stated.push(statements_rust_proto::ledare::Statement {
            kind: Some(statements_rust_proto::ledare::statement::Kind::TwoCuts(
                Box::new(statements_rust_proto::ledare::TwoCuts {
                    at: vec!["v".into()],
                    along: statements_rust_proto::ledare::two_cuts::Axis::X.into(),
                    ..Default::default()
                }),
            )),
            ..Default::default()
        });
        // One cut's 260-nm m1 pad fits the 400-nm window; two X cuts
        // span 470+2*55=580 nm, so the only stated room cannot fit.
        // The 400000 nm² prior rectangle meets m1 minimum area itself.
        for state in ["stack", "empty", "absent"] {
            let mut m = m.clone();
            if state == "empty" {
                m.placed.get_or_insert_default().native_rows =
                    buffa::MessageField::some(placed::Rows::default());
            } else if state == "absent" {
                m.placed.get_or_insert_default().native_rows = Default::default();
            }
            let found = first_of(&m);
            assert!(
                matches!(found, Err(Stopped::Failed(ref f)) if **f==Failure::Refused {
                    kind:RefusedKind::Geometry,
                    text:"v: native metal rules out every room for its cuts: p's native pin window holds no pad of x".into()
                }),
                "{found:?}"
            );
            // The room honors the stated TwoCuts(X) without replaying the
            // native-pad option filter refusal: on a stack it reports an
            // unsatisfiable room (no gap makes the 580-nm pad fit p's 400-nm
            // pin window); empty or absent rows have no room.
            if state == "stack" {
                for found in [room_entry(&m), needed(&m)] {
                    let Ok(Lowered::Room(r)) = found else {
                        panic!("an unsatisfiable room, not a build failure: {found:?}");
                    };
                    assert!(r.gaps.is_none() && r.conflict.is_some(), "{r:?}");
                }
            } else {
                no_room(room_entry(&m));
                no_room(needed(&m));
            }
        }
    }

    /// The refusal of a junction that joins no terminal, which the reading
    /// of a build meets where no preamble refuses it first.
    const UNATTACHED: &str = "['existing geometry']: graph component needs terminals on exactly one named net, or none and exports on one, got []";

    #[test]
    fn preamble_precedence_and_the_three_entries_own_checks() {
        let reserved = "the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise";
        for kind in ["node", "segment", "object"] {
            let mut m = stack();
            match kind {
                "node" => graph(&mut m)
                    .nodes
                    .push(junction("existing geometry", "m1", false)),
                "segment" => {
                    let w = wire();
                    m.pins = w.pins;
                    m.placed.get_or_insert_default().shapes = w.placed.shapes.clone();
                    *graph(&mut m) = w.graph.as_option().unwrap().clone();
                    graph(&mut m).segments[0].name = "existing geometry".into();
                }
                _ => m
                    .objects
                    .get_or_insert_default()
                    .objects
                    .push(object("existing geometry", rect(0, 0, 10, 10))),
            }
            let words = format!("{kind} 'existing geometry': {reserved}");
            refused(first_of(&m), &words);
            refused(room_entry(&m), &words);
            // needed_room has no reserved-name preamble. An unattached
            // junction has no net, which its build refuses, ending the
            // entry, where it went on to no room; a valid reserved segment
            // or unused obstacle leaves the stack unchanged.
            if kind != "node" {
                row_gap(needed(&m), 800);
            } else {
                refused(needed(&m), UNATTACHED);
            }
        }
        let mut m = stack();
        let old = shape("m1", "x", rect(-70, 0, 70, 140));
        native(&mut m).pins.push(request_pin("p", old.clone()));
        let mut now = old;
        now.rect.get_or_insert_default().y1 += 5;
        m.pins.push(request_pin("p", now));
        graph(&mut m)
            .nodes
            .push(junction("existing geometry", "m1", false));
        // current precedes unreserved in first; room_of starts directly
        // at unreserved; needed_room tries to build an unattached point.
        refused(
            first_of(&m),
            "boundary: p is where a native row stood before a lowering placed the rows again, wider: take the pins and objects from layout.native_rows, as the rows stand now",
        );
        refused(
            room_entry(&m),
            &format!("node 'existing geometry': {reserved}"),
        );
        refused(needed(&m), UNATTACHED);
        // Removing the reserved point exposes the independent build
        // error: p is no rail, so it cannot continue one.
        // Each room's build refuses it, which ends the entry, where it went
        // on to no room.
        graph(&mut m).nodes = vec![
            pin("p", "p", NativeArea::OFF),
            request_testing::boundary("edge", "m1", graph::boundary::Side::RIGHT),
        ];
        graph(&mut m).segments = vec![segment("continue", "m1", "p", "edge", RIGHT, 0, true)];
        let rail = "continue: continues p, which is no rail, a tap row's or a cell's pin that spans the cell: only a rail is continued, on to the cell's edge";
        refused(room_entry(&m), rail);
        refused(needed(&m), rail);
        let mut m = stack();
        let mut own = object("bound", rect(0, 1000, 100, 1100));
        own.row = "upper".into();
        native(&mut m).objects.push(own.clone());
        own.rect.get_or_insert_default().y1 += 5;
        m.objects.get_or_insert_default().objects.push(own);
        // Objects compare rectangles too, but only first checks staleness.
        refused(
            first_of(&m),
            "boundary: bound is where a native row stood before a lowering placed the rows again, wider: take the pins and objects from layout.native_rows, as the rows stand now",
        );
        row_gap(room_entry(&m), 800);
        row_gap(needed(&m), 800);
    }

    fn backwards_alike(m: &mut lowering::Request) {
        use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};
        m.stated.push(Statement {
            kind: Some(statement::Kind::Alike(Box::new(Alike {
                gaps: vec![
                    AlikeGap {
                        upper: "upper".into(),
                        lower: "lower".into(),
                        ..Default::default()
                    },
                    AlikeGap {
                        upper: "lower".into(),
                        lower: "upper".into(),
                        ..Default::default()
                    },
                ],
                why: "reverse".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }

    #[test]
    fn rules_then_alike_then_graph_errors_keep_their_entry_precedence() {
        let alike = "alike(('upper', 'lower'), ('lower', 'upper'), why='reverse'): lower and upper aren't two adjacent rows of one frame, the first above the second";
        for (bad_rules, bad_alike, bad_segment) in [
            (true, false, false),
            (false, true, false),
            (true, true, false),
            (false, true, true),
        ] {
            let mut m = stack();
            if bad_rules {
                m.rules = buffa::MessageField::some(pdk_rust_proto::ledare::Pdk {
                    name: "toy".into(),
                    family: "toy".into(),
                    grid_nm: 5,
                    ..Default::default()
                });
            }
            if bad_alike {
                backwards_alike(&mut m);
                graph(&mut m)
                    .nodes
                    .push(pin("lost", "gone", NativeArea::OFF));
            }
            if bad_segment {
                graph(&mut m).segments.push(segment(
                    "existing geometry",
                    "m1",
                    "gone",
                    "also gone",
                    RIGHT,
                    0,
                    false,
                ));
                // The missing terminal remains later than the alike check.
            }
            for (entry, result) in [
                ("first", first_of(&m)),
                ("room", room_entry(&m)),
                ("needed", needed(&m)),
            ] {
                if bad_segment && entry != "needed" {
                    refused(
                        result,
                        "segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise",
                    );
                } else if bad_rules {
                    assert!(
                        matches!(result,Err(Stopped::Failed(ref f)) if **f==Failure::Invalid {
                            kind:InvalidKind::TechError,text:"toy's descriptor has no layout rules".into()
                        }),
                        "{entry}: {result:?}"
                    );
                } else {
                    refused(result, alike);
                }
            }
        }
        // A segment precedes a reserved object in both preambles. Neither
        // preamble runs in needed_room: reading refuses the collision
        // between a graph segment and an object's name, which ends it,
        // where it went on to no room.
        let mut m = stack();
        let w = wire();
        m.pins = w.pins;
        m.placed.get_or_insert_default().shapes = w.placed.shapes.clone();
        *graph(&mut m) = w.graph.as_option().unwrap().clone();
        graph(&mut m).segments[0].name = "existing geometry".into();
        m.objects
            .get_or_insert_default()
            .objects
            .push(object("existing geometry", rect(0, 0, 10, 10)));
        let words = "segment 'existing geometry': the name is the lowering's own, for the shapes drawn before the routing that no object holds; name it otherwise";
        refused(first_of(&m), words);
        refused(room_entry(&m), words);
        refused(
            needed(&m),
            "graph objects need unique, nonempty names without a $ prefix",
        );
    }

    #[test]
    fn needed_room_refuses_a_grid_that_isnt_positive_before_it_reads_the_rows() {
        // Grids of 0 and of 5 nm below 0, sent through needed_room's entry,
        // which builds its rules (`rules`) first: each refused in the rules'
        // words, the descriptor's name, sky130A, and the grid as given; with
        // no event, as nothing was built or solved before the refusal; and
        // ahead of the alike check, which refuses a backwards alike
        // (`backwards_alike`) only once the rules are taken. Rules built
        // without the grid's check would give the alike's refusal, or with no
        // alike go on to build the stack's room on that grid; a check after
        // the build would leave its events.
        for grid in [0, -5] {
            for alike in [true, false] {
                let mut m = stack();
                m.rules.get_or_insert_default().grid_nm = grid;
                if alike {
                    backwards_alike(&mut m);
                }
                let mut events: Vec<trace::Event> = Vec::new();
                let found = needed_room(&request(&m), Limits::DEFAULT, &mut events);
                let Err(Stopped::Failed(failure)) = found else {
                    panic!("grid {grid}, alike {alike}: refused, not {found:?}");
                };
                assert_eq!(
                    *failure,
                    Failure::Invalid {
                        kind: InvalidKind::TechError,
                        text: format!(
                            "sky130A's descriptor gives a grid of {grid} nm, which isn't positive"
                        )
                    },
                    "grid {grid}, alike {alike}"
                );
                assert!(events.is_empty(), "grid {grid}, alike {alike}: {events:?}");
            }
        }
        // At sky130A's own grid, 5 nm, the entry goes on: the discovery
        // pass solves the stack's constraints, recording its events, and its
        // room is the gap pinned at the 800 nm placed. So no event above is
        // a refusal before the build, not what the stack gives anyway.
        let mut events: Vec<trace::Event> = Vec::new();
        row_gap(
            needed_room(&request(&stack()), Limits::DEFAULT, &mut events),
            800,
        );
        assert!(!events.is_empty());
    }

    #[test]
    fn missing_order_pin_and_overwide_spacing_refusals_end_the_rooms_builds() {
        // A refusal of the graph that each room's build meets as the first
        // request's passes do, in its reading: the failed lowering's room
        // in the single-cut pass's build through its completion
        // (`single_room`), the room that the request needs in the
        // crossings' discovery (`discovery_crossings`). Each ends its entry
        // with the first request's refusal, in its words and of kind
        // REQUEST (`room_failed`, `crossings_failed`), where both went on
        // to no room (decisions/routing.md, "A room's search and
        // its builds go on only past a conflict of the constraints, ...").
        // Beside it, a conflict that the same reading meets, a run cycle,
        // gives no room, as before
        // (`a_run_cycle_is_a_reading_conflict_and_not_a_room`).
        for kind in ["order", "pin", "spacing"] {
            let mut m = stack();
            let words = match kind {
                "order" => {
                    graph(&mut m).orders.push(graph::SpatialOrder {
                        direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
                        items: vec!["gone".into(), "also gone".into()],
                        ..Default::default()
                    });
                    "orders[0]: unknown or empty object gone"
                }
                "pin" => {
                    graph(&mut m)
                        .nodes
                        .push(pin("lost", "gone", NativeArea::OFF));
                    "lost: unknown terminal gone"
                }
                _ => {
                    netlist(&mut m).nets.push("y".into());
                    for (net, x) in [("x", -5000), ("y", 5000)] {
                        m.placed.get_or_insert_default().shapes.push(shape(
                            "m2",
                            net,
                            rect(x, 0, x + 140, 1000),
                        ));
                    }
                    // 2^62*140=645636042579834306560 > i64::MAX.
                    // Validation of the dimension precedes whether a pair
                    // on m2 is present, so the first upper metal names it.
                    graph(&mut m).spacings.push(graph::Spacing {
                        name: "huge".into(),
                        a: vec!["x".into()],
                        b: vec!["y".into()],
                        times: 1 << 62,
                        ..Default::default()
                    });
                    "spacing huge: times=4611686018427387904 times m2's least spacing, 0.14 um, is past the 64 bits of a layout's lengths"
                }
            };
            refused(first_of(&m), words);
            refused(room_entry(&m), words);
            refused(needed(&m), words);
        }
    }

    #[test]
    fn the_room_that_a_request_needs_completes_its_orders_as_the_first_request_does() {
        // A pin p of net a, its m1 window 10 um wide, its left edge 3 nm
        // inside -2^31 nm, and a via v at it; m1 of net b over the window,
        // 150 to 1000 nm into it and taller than it, which the object
        // `obstacle` holds. The completion orders obstacle left of v on m1,
        // which keeps v's m1 pad m1's least space, 140 nm, right of the
        // obstacle, and the first request draws. Uncompleted, the single-cut
        // pass's tie-breaks take v as far left as its window lets it, its
        // m1 pad's left edge at -2^31 + 3 nm, under the obstacle, where no
        // lowering of the request stands it. The room that the request
        // needs solves the same single-cut pass for its crossings'
        // discovery, completed as the first request's: its `discovered`
        // event, the pass's first, is the first request's, the pair of
        // obstacle and v among its candidates, where an uncompleted pass
        // has none. Its room is the stack's: its rows empty, the pinned gap
        // as placed, 800 nm. The request's extent holds what it draws, the
        // obstacle and the rows, so that the cell's box, which the decide
        // pass pulls in, holds v wherever the window lets it stand, and
        // its tie stands it as far left as it can be.
        let mut m = stack();
        let x = -(1_i64 << 31) + 3;
        netlist(&mut m).nets = vec!["a".into(), "b".into()];
        let obstacle = rect(x + 150, -2000, x + 1000, 2000);
        m.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m1", "b", obstacle.clone()));
        m.placed.get_or_insert_default().extent =
            buffa::MessageField::some(rect(x + 150, -2000, 500, 2000));
        let mut held = object("obstacle", obstacle);
        held.layers = vec!["m1".into()];
        held.net = "b".into();
        m.objects.get_or_insert_default().objects.push(held);
        m.pins.push(request_pin(
            "p",
            shape("m1", "a", rect(x, -1000, x + 10_000, 1000)),
        ));
        graph(&mut m).nodes = vec![
            pin("p", "p", NativeArea::OFF),
            via("v", "m1", "m2", Some("p"), None),
        ];
        let d = drawn(&m);
        let completed: Vec<_> = d
            .orders
            .iter()
            .map(|o| (o.direction.as_known(), o.items.clone(), o.layers.clone()))
            .collect();
        assert_eq!(
            completed,
            [(
                Some(graph::spatial_order::Direction::LEFT_TO_RIGHT),
                vec!["obstacle".to_string(), "v".into()],
                vec!["m1".to_string()]
            )]
        );
        let pad = d
            .shapes
            .iter()
            .find(|s| s.owner == "v" && s.shape.layer == "m1")
            .expect("v's m1 pad");
        assert_eq!(pad.shape.rect.x0, x + 1000 + 140);
        row_gap(needed(&m), 800);
        let discovered =
            |entry: fn(&Request, Limits, &mut dyn Events) -> Result<Lowered, Stopped>| {
                use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
                let mut events: Vec<trace::Event> = Vec::new();
                let _ = entry(&request(&m), Limits::DEFAULT, &mut events);
                events
                    .into_iter()
                    .find_map(|e| match e.kind {
                        Some(Kind::Discovered(d)) => Some(*d),
                        _ => None,
                    })
                    .expect("the single-cut pass's discovered event")
            };
        let (of_first, of_room) = (discovered(first), discovered(needed_room));
        let pairs: Vec<Vec<String>> = of_room
            .candidates
            .pairs
            .iter()
            .map(|p| {
                let mut items: Vec<String> =
                    p.orders.iter().flat_map(|o| o.items.clone()).collect();
                items.sort();
                items.dedup();
                items
            })
            .collect();
        assert!(
            pairs.contains(&vec!["obstacle".to_string(), "v".into()]),
            "{pairs:?}"
        );
        assert_eq!(of_room, of_first);
    }

    #[test]
    fn a_room_whose_least_gaps_stand_past_half_the_box_is_undetermined() {
        // The stack moved up: its upper row's offset at u, the gap pinned at
        // u - 200 nm, and room_entry's conflict on y. The room holds the gap
        // as placed, so the upper row's least offset is u; a room of
        // differences counts where every variable at its least stands within
        // half the solver's box, 2^30 grid steps of 5 nm, 5,368,709,120 nm
        // (decisions/routing.md, "A lowering that can't hold on
        // native rows says what room between them it needs"). At half the
        // box the room is the stack's, the gap placed and least u - 200; at
        // u = 6,000,000,000 nm, past it, the room can't be determined, which
        // the room's solve answers, as a room that says so and names nothing
        // (no solve of its is unanchored), not as the entry's failure.
        let half = (1_i64 << 30) * 5;
        for u in [half, 6_000_000_000] {
            let mut m = stack();
            let upper = &mut native(&mut m).rows[0];
            upper.offset = u;
            upper.envelope = buffa::MessageField::some(rect(-500, u, 500, u + 200));
            native(&mut m).stated = vec![gap(u - 200, false)];
            let found = room_entry(&m);
            let Ok(Lowered::Room(r)) = found else {
                panic!("a room at {u}: {found:?}")
            };
            assert!(r.conflict.is_none(), "{u}");
            if u == half {
                let gaps = r.gaps.as_ref().expect("the stack's gaps");
                assert_eq!(
                    gaps.iter().map(|g| (g.placed, g.least)).collect::<Vec<_>>(),
                    [(u - 200, u - 200)]
                );
                assert!(r.undetermined.is_none());
            } else {
                assert!(r.gaps.is_none());
                assert_eq!(r.undetermined, Some(results::Undetermined { names: None }));
            }
        }
    }

    #[test]
    fn a_run_cycle_is_a_reading_conflict_and_not_a_room() {
        // The control of
        // `missing_order_pin_and_overwide_spacing_refusals_end_the_rooms_builds`:
        // the same builds meet a conflict in the same reading, which they go
        // on past to no room, as they go on past every conflict of the
        // constraints.
        let mut m = stack();
        m.pins
            .push(request_pin("p", shape("m1", "x", rect(-70, -70, 70, 70))));
        graph(&mut m).nodes = vec![
            pin("p", "p", NativeArea::OFF),
            junction("a", "m1", false),
            junction("b", "m1", false),
        ];
        graph(&mut m).segments = vec![
            segment("h", "m1", "p", "a", UP, 0, false),
            segment("ab", "m1", "a", "b", RIGHT, 0, false),
            segment("ba", "m1", "b", "a", RIGHT, 0, false),
        ];
        // Both runs require a positive length in the same direction;
        // a < b < a is refused in reading before a placement is built.
        let found = first_of(&m);
        let Err(Stopped::Failed(f)) = found else {
            panic!("a run-cycle failure")
        };
        let Failure::Constraint(c) = *f else {
            panic!("a constraint failure")
        };
        assert_eq!(c.held, Some(metric::Held::RunCycle));
        assert!(c.conflict.is_none());
        assert!(c.orders.is_empty());
        assert!(c.crossings.is_none());
        no_room(room_entry(&m));
        no_room(needed(&m));
    }

    #[test]
    fn frame_alignment_and_first_frame_eligibility_are_named_before_geometry() {
        for kind in ["short", "other", "none", "empty", "first empty"] {
            let mut m = framed_rows();
            let words = match kind {
                "short" => {
                    native(&mut m).align = buffa::MessageField::some(named(&["left"]));
                    "frame right: the frames' alignment names no row of it, where each frame's rows are aligned with the first frame's"
                }
                "other" => {
                    native(&mut m).align = buffa::MessageField::some(named(&["right", "left"]));
                    "frame left: the frames' alignment names right, which is no row of it, where each frame's rows are aligned with the first frame's"
                }
                "none" => {
                    native(&mut m).align = Default::default();
                    "frame left: the frames' alignment names no row of it, where each frame's rows are aligned with the first frame's"
                }
                "empty" => {
                    native(&mut m).frames[1].rows.clear();
                    native(&mut m).rows[1].frame = "left".into();
                    native(&mut m).least = vec![0];
                    "frame right holds no row, where each frame's rows are aligned with the first frame's"
                }
                _ => {
                    native(&mut m).frames[0].rows.clear();
                    native(&mut m).rows[0].frame = "right".into();
                    native(&mut m).least = vec![0];
                    "frame left holds no row, where the first frame's bottom row stays where it stands as the rows are placed again"
                }
            };
            // The rooms' builds read the alignment as the first request's
            // passes do, and end at the same refusal, where they went on to
            // no room.
            refused(first_of(&m), words);
            refused(room_entry(&m), words);
            refused(needed(&m), words);
        }
    }

    #[test]
    fn frame_shape_ownership_edges_and_wide_bounds_have_distinct_controls() {
        let why = "frames left and right: their shapes apart by the rules between them";
        for kind in ["owner", "missing", "flat", "empty", "edge", "across"] {
            let mut m = framed_rows();
            let r = native(&mut m);
            let text = match kind {
                "owner" => {
                    r.owners[1].row = "left".into();
                    format!(
                        "{why}: frame right's shape 0, on m1, is of row left, which isn't the frame's"
                    )
                }
                "missing" => {
                    r.owners.remove(0);
                    format!("{why}: frame left's shape 0, on m1, is of no row and has no edges")
                }
                "flat" | "empty" | "edge" => {
                    r.owners.remove(0);
                    let top = if kind == "flat" {
                        -180
                    } else if kind == "empty" {
                        -200
                    } else {
                        i64::MAX
                    };
                    r.rows[0].offset = if kind == "edge" { 100 } else { 120 };
                    r.rows[1].offset = -40;
                    let at = |row: &str, above| {
                        buffa::MessageField::some(placed::Edge {
                            row: row.into(),
                            above,
                            ..Default::default()
                        })
                    };
                    // right is outside the left frame, so its offset is 0:
                    // bottom = 0-60 = -60; tops = 120-200 = -80 or
                    // 120-180 = -60. A global offset lookup would give
                    // bottom=-40-60=-100 and miss both empty cases.
                    r.edges.push(placed::Edges {
                        shape: 0,
                        bottom: at("right", -60),
                        top: at("left", top),
                        ..Default::default()
                    });
                    if kind == "edge" {
                        format!(
                            "{why}: frame left's shape 0, on m1, has an edge at {} nm where the rows stand, past the 64 bits in which the rules take a coordinate",
                            i128::from(i64::MAX) + 100
                        )
                    } else {
                        format!(
                            "{why}: frame left's shape 0, on m1, is empty between its edges where the rows stand"
                        )
                    }
                }
                _ => {
                    for s in [&mut r.frames[0].shapes[0], &mut r.shapes[0]] {
                        s.layer = "nwell".into();
                        s.rect =
                            buffa::MessageField::some(rect(i64::MAX - 200, 0, i64::MAX - 100, 100));
                    }
                    // nwell's obstacle space is 1270; its layer-pair
                    // space to m1 is 0. Only the obstacle contributes:
                    // (MAX-100)+1270=MAX+1170.
                    format!(
                        "{why}: {} nm across, as far as the rules between their shapes reach, past the 64 bits in which the rules take a distance",
                        i128::from(i64::MAX) + 1170
                    )
                }
            };
            refused(first_of(&m), &text);
            // The room that the request needs solves its single-cut pass to
            // find the crossings, which meets the same refusal and ends
            // there, where it went on to no room.
            refused(needed(&m), &text);
            // The failed lowering's room builds the single-cut pass's
            // constraints alone, which stop before the frames' checks of
            // the solve: the single-cut room and its derived placed floor.
            frame_room(room_entry(&m));
        }
    }

    #[test]
    fn frame_minima_keep_pinned_and_unstated_gaps_and_a_third_row() {
        for pinned in [false, true] {
            let mut m = framed_rows();
            if pinned {
                native(&mut m).frame_gaps = vec![gap(300, false)];
            }
            let Ok(Lowered::Decision(d)) = first_of(&m) else {
                panic!("frames move")
            };
            // The two 100-nm m1 boxes have different nets. Their 140-nm
            // least space wins over envelope nonoverlap; a stated 300
            // gap wins over that rule. Their original gap was 900.
            assert_eq!(d.apart, vec![if pinned { 300 } else { 140 }]);
            for found in [room_entry(&m), needed(&m)] {
                let Ok(Lowered::Room(r)) = found else {
                    panic!("a frame room")
                };
                assert_eq!(r.frames.len(), 1);
                assert_eq!((r.frames[0].placed, r.frames[0].least), (900, 900));
            }
        }
        let mut m = framed_rows();
        let r = native(&mut m);
        r.rows.insert(
            1,
            placed::Row {
                name: "low".into(),
                frame: "left".into(),
                offset: -1000,
                envelope: buffa::MessageField::some(rect(0, -1000, 100, -900)),
                ..Default::default()
            },
        );
        r.frames[0].rows.push("low".into());
        r.frames[0].envelope = buffa::MessageField::some(rect(0, -1000, 100, 100));
        r.frames[0].extent = r.frames[0].envelope.clone();
        r.least = vec![0];
        // With no need to widen, the placed floor is 900 either way.
        // The enlargement control below distinguishes pinning from free.
        let Ok(Lowered::Decision(d)) = first_of(&m) else {
            panic!("two rows in left")
        };
        assert_eq!(d.gaps, vec![900]);
        assert_eq!(d.apart, vec![140]);
        for found in [room_entry(&m), needed(&m)] {
            let Ok(Lowered::Room(r)) = found else {
                panic!("a room")
            };
            assert_eq!(r.gaps.as_ref().unwrap()[0].least, 900);
        }
        // Force left.offset-low.offset >=1200 with one latch-up option.
        // The 100-nm row height requires gap >=1200-100=1100. Omission
        // pins the placed difference 1000 (gap 900), so it cannot hold.
        native(&mut m).stepped.push(placed::Stepped {
            row: "left".into(),
            steps: vec![placed::StepReach {
                limit: 2000,
                reach: buffa::MessageField::some(placed::Reach {
                    lower: "low".into(),
                    upper: "left".into(),
                    most: 2000,
                    reason: "row reach".into(),
                    ..Default::default()
                }),
                apart: vec![placed::Apart {
                    lower: "low".into(),
                    upper: "left".into(),
                    least: 1200,
                    reason: "row separation".into(),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        assert!(matches!(first_of(&m), Err(Stopped::Failed(f))
            if matches!(*f, Failure::Constraint(_))));
        // Explicitly freeing the same gap lets exactly that bound win.
        native(&mut m).stated = vec![gap(0, true)];
        let Ok(Lowered::Decision(d)) = first_of(&m) else {
            panic!("the free gap can grow")
        };
        assert_eq!(d.gaps, vec![1100]);
        assert_eq!(d.apart, vec![140]);
    }

    fn step(lower: &str, upper: &str, most: i64, least: i64) -> placed::StepReach {
        placed::StepReach {
            limit: most,
            reach: buffa::MessageField::some(placed::Reach {
                lower: lower.into(),
                upper: upper.into(),
                most,
                reason: "tap reach".into(),
                ..Default::default()
            }),
            apart: vec![placed::Apart {
                lower: "lower".into(),
                upper: "upper".into(),
                least,
                reason: "well space".into(),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn stepped_reaches_are_active_and_conflicting_duplicate_step_counts_are_refused() {
        let mut m = stack();
        native(&mut m).stated = vec![gap(0, true)];
        native(&mut m).stepped.push(placed::Stepped {
            row: "upper".into(),
            steps: vec![
                step("lower", "upper", 700, 800),
                step("lower", "upper", 1400, 1100),
            ],
            ..Default::default()
        });
        // First option requires 800 <= offset difference <= 700, empty.
        // Second requires 1100 <= difference <= 1400. Row heights 200
        // give the optimum gap 1100-200=900, rather than the least 200.
        let Ok(Lowered::Decision(d)) = first_of(&m) else {
            panic!("second step")
        };
        assert_eq!(d.gaps, vec![900]);
        // Build-only room reconstruction stops before solve-only steps;
        // its placed floor is 800, which does not enforce the step.
        row_gap(room_entry(&m), 800);
        row_gap(needed(&m), 800);
        let mut r = step("upper", "lower", 1400, 0);
        r.apart.clear();
        native(&mut m).stepped[0].steps[1] = r;
        native(&mut m).stepped.push(placed::Stepped {
            row: "upper".into(),
            ..Default::default()
        });
        // The reversed second reach makes these statements share the
        // row's step choice. Two steps versus zero cannot index together.
        let words = "rows upper, upper at a step of their latch-up distance: row upper's limit is stated with 2 steps and with 0, which one choice of a step can't hold";
        refused(first_of(&m), words);
        // The room that the request needs solves its single-cut pass to
        // find the crossings, which meets the same refusal and ends there,
        // where it went on to no room; the failed lowering's room builds
        // only, which stops before the steps are read.
        refused(needed(&m), words);
        row_gap(room_entry(&m), 800);
    }

    #[test]
    fn an_impossible_fixed_order_returns_a_conflict_and_an_unsatisfiable_room() {
        let mut m = stack();
        let w = wire();
        m.pins = w.pins;
        m.placed.get_or_insert_default().shapes = w.placed.shapes.clone();
        *graph(&mut m) = w.graph.as_option().unwrap().clone();
        graph(&mut m).orders.push(graph::SpatialOrder {
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["q".into(), "p".into()],
            ..Default::default()
        });
        // Windows fix p.x=0 and q.x=1000. Putting q left of p would
        // require 0 >= 1000+70+140+70=1280. No row gap changes x.
        let found = first_of(&m);
        let Err(Stopped::Failed(f)) = found else {
            panic!("positive cycle")
        };
        let Failure::Constraint(c) = *f else {
            panic!("constraint failure")
        };
        let conflict = c.conflict.as_ref().expect("fixed-order conflict");
        // q.x>=1000, p.x<=0 and p.x-q.x>=70+140+70=280
        // add to 0>=1280 nm. On the 5 nm grid the bounds are 200,
        // 0 and 56, respectively. Compare the terms as well as the sum.
        assert_eq!(conflict.grid, 5);
        assert_eq!(conflict.rows.len(), 3);
        let rows = conflict
            .rows
            .iter()
            .map(|r| {
                let mut terms = r.terms.clone();
                terms.sort();
                (terms, r.lower, r.upper)
            })
            .collect::<BTreeSet<_>>();
        assert_eq!(
            rows,
            BTreeSet::from([
                (vec![("q.x".into(), 1)], 200, None),
                (vec![("p.x".into(), -1)], 0, None),
                (vec![("p.x".into(), 1), ("q.x".into(), -1)], 56, None),
            ])
        );
        for found in [room_entry(&m), needed(&m)] {
            let Ok(Lowered::Room(r)) = found else {
                panic!("unsatisfiable room")
            };
            assert!(r.gaps.is_none());
            assert!(r.conflict.is_some());
        }
    }
}

/// The IR's withins through the passes (decisions/routing.md, "A
/// column written within a band's ends is held there by the IR's own
/// relation, ..."), on small requests whose geometry each case states: a
/// via's pads within an object, flush at its ends on and off the grid, a
/// landing at the end of a rail that a wire continues, a column wider than
/// its object, a rail shorter than its landing, a within against an
/// order, and frames side by side, whose decision the within leaves the
/// same derived and pinned; and a within by its points (`Within.points`):
/// a column and a via that stand past an object that holds their points,
/// a wire's two ends, a point inside an edge off the grid, and the
/// candidates of the discovery problem, which holds the points as every
/// pass does.
mod withins {
    use super::*;
    use circuit_rust_proto::ledare::{Netlist, module};
    use request_testing::graph::{self, pin::NativeArea, within::End};
    use request_testing::{
        boundary, descriptor, junction, pin, rail_rows, request_pin, shape, via,
    };

    fn within(name: &str, item: &str, object: &str, end: End, layers: &[&str]) -> graph::Within {
        graph::Within {
            name: name.into(),
            item: item.into(),
            object: object.into(),
            end: end.into(),
            layers: layers.iter().map(|l| l.to_string()).collect(),
            ..Default::default()
        }
    }

    /// A within named `name` of `item`'s points in `object`.
    fn by_points(name: &str, item: &str, object: &str) -> graph::Within {
        graph::Within {
            points: true,
            ..within(name, item, object, End::NEITHER, &[])
        }
    }

    pub(super) fn objects(m: &mut lowering::Request) -> &mut Vec<placed::Object> {
        &mut m.objects.get_or_insert_default().objects
    }

    pub(super) fn first_of(m: &lowering::Request) -> Result<Lowered, Stopped> {
        first(&request(m), Limits::DEFAULT, &mut Vec::new())
    }

    pub(super) fn drawn(m: &lowering::Request) -> lowering::Drawn {
        let found = first_of(m);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}")
        };
        messages::drawn_message(&d)
    }

    /// The left, bottom, right and top edges of `owner`'s shape on
    /// `layer`, the first that `d` draws.
    pub(super) fn box_of(d: &lowering::Drawn, owner: &str, layer: &str) -> (i64, i64, i64, i64) {
        let s = d
            .shapes
            .iter()
            .find(|s| s.owner == owner && s.shape.layer == layer)
            .unwrap_or_else(|| panic!("{owner}'s {layer}"));
        let r = &s.shape.rect;
        (r.x0, r.y0, r.x1, r.y1)
    }

    /// The conflict that `found` fails with.
    fn conflict(found: Result<Lowered, Stopped>) -> metric::Conflict {
        let Err(Stopped::Failed(f)) = found else {
            panic!("a conflict: {found:?}")
        };
        let Failure::Constraint(c) = *f else {
            panic!("a conflict: {f:?}")
        };
        c.conflict.expect("its rows")
    }

    /// A request on sky130A of `nets`, its graph and pins empty.
    pub(super) fn bare(nets: &[&str]) -> lowering::Request {
        let mut m = lowering::Request {
            rules: buffa::MessageField::some(descriptor("sky130A")),
            completion: lowering::request::Completion::RULE.into(),
            ..Default::default()
        };
        let circuit = m.circuit.get_or_insert_default();
        circuit.name = "within".into();
        let module = circuit.module.get_or_insert_default();
        module.name = "within".into();
        module.kind = module::Kind::MANUFACTURABLE.into();
        module.body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: nets.iter().map(|n| n.to_string()).collect(),
            ..Default::default()
        })));
        m.graph.get_or_insert_default();
        m.placed.get_or_insert_default();
        m.objects.get_or_insert_default();
        m
    }

    #[test]
    fn a_via_held_within_an_object_stands_its_pads_on_its_layers_between_the_edges() {
        // program_wiring's wire: vp at p's window, -1400 to -600, joined
        // by m2 to vq at q's, each at two cuts along y, its m1 pad 260 nm
        // wide, its m2 pad 320. Nothing else placing it, the wire length
        // takes vp's x as near vq as its window lets it, its m1 pad's right
        // edge at the window's, -600, its left at -860.
        let m = program_wiring::wire();
        let (x0, _, x1, _) = box_of(&drawn(&m), "vp", "m1");
        assert_eq!((x0, x1), (-860, -600));
        // Held on m1 within a band from -1300 to -650, its m1 pad stands
        // there, as near vq as the band lets it, its right edge at the
        // band's, -650, its point at -780. Its m2 pad, wider along x, isn't
        // held: it stands past the edge, to -780 + 160 = -620. Held on
        // every layer, the m2 pad would stand at the edge, and the m1 pad
        // inside it.
        let mut held = m.clone();
        objects(&mut held).push(object("band", rect(-1300, -400, -650, 400)));
        graph(&mut held)
            .withins
            .push(within("c", "vp", "band", End::NEITHER, &["m1"]));
        let d = drawn(&held);
        assert_eq!(box_of(&d, "vp", "m1").2, -650);
        assert_eq!(box_of(&d, "vp", "m2").2, -620);
    }

    #[test]
    fn an_end_holds_the_pad_flush_or_within_a_grid_step_where_the_end_is_off_it() {
        // vp held on m1 within a band from -1303 to -697, and vq within
        // one from 697 to 1303: the wire length takes each as near the
        // other as its band lets it, vp's pad's right edge at -700, the
        // greatest multiple of the 5 nm grid at or left of -697 (a pad's
        // edge stands at one, as the via's point and the pad's half-width
        // do), and vq's left edge at 700, the least at or right of 697.
        let banded = |ends: [End; 2]| {
            let mut m = program_wiring::wire();
            objects(&mut m).extend([
                object("left", rect(-1303, -400, -697, 400)),
                object("right", rect(697, -400, 1303, 400)),
            ]);
            graph(&mut m).withins.extend([
                within("a", "vp", "left", ends[0], &["m1"]),
                within("b", "vq", "right", ends[1], &["m1"]),
            ]);
            drawn(&m)
        };
        let d = banded([End::NEITHER, End::NEITHER]);
        assert_eq!(
            (box_of(&d, "vp", "m1").2, box_of(&d, "vq", "m1").0),
            (-700, 700)
        );
        // At the bands' outer ends, vp at the left and vq at the right,
        // each pad's outer edge stands at the multiple of 5 nearest the
        // band's edge inside it, -1300 and 1300, 3 nm in. Rounded outward,
        // -1305 and 1305, which the windows allow, they would stand outside
        // the bands; held to -1303 and 1303 exactly, the solve would have
        // no point. The right end moves vq's pad from the band's left edge
        // to its right.
        let d = banded([End::LEFT, End::RIGHT]);
        assert_eq!(
            (box_of(&d, "vp", "m1").0, box_of(&d, "vq", "m1").2),
            (-1300, 1300)
        );
    }

    /// One tap row whose rail, of vss on m1, stands from -1000 to 1000
    /// across and -170 to 170 up, with its object; and a via L at another
    /// pin of the rail, joined on m2 up to a pin t, 1000 to 1400 nm up,
    /// whose window spans the rail.
    fn landing(rail_x1: i64) -> lowering::Request {
        let mut m = bare(&["vss"]);
        rail_rows(&mut m, -170, 170);
        let rows = native(&mut m);
        let rail = rows.rows[0].rail.get_or_insert_default();
        for r in [
            rail.shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default(),
            rail.region.get_or_insert_default(),
        ] {
            r.x1 = rail_x1;
        }
        let pin_rect = m.pins[0]
            .shape
            .get_or_insert_default()
            .rect
            .get_or_insert_default();
        pin_rect.x1 = rail_x1;
        let mut rail_object = object("native.tap.rail", rect(-1000, -170, rail_x1, 170));
        rail_object.row = "tap".into();
        rail_object.role = placed::object::Role::RAIL.into();
        rail_object.net = "vss".into();
        objects(&mut m).push(rail_object);
        m.pins.push(request_pin(
            "t",
            shape("m2", "vss", rect(-1000, 1000, 1000, 1400)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r2", "tap.rail", NativeArea::OFF),
            pin("t", "t", NativeArea::OFF),
            via("L", "m1", "m2", Some("r2"), None),
        ]);
        g.segments.push(segment("s", "m2", "L", "t", UP, 0, false));
        m
    }

    #[test]
    fn a_landing_at_its_rails_end_stands_there_beside_the_wire_that_continues_the_rail() {
        // The rail continued on m1 from its right end to the cell's edge
        // (`continues`): the wire starts at the rail's end, its middle at
        // 1000 - 170, as tall as the rail, 340 nm, so its metal from 660.
        // The landing L, held on m1 at the rail's right end, its pad's
        // right edge at 1000, the rail's object's edge, not the drawn
        // metal's, which the wire takes on to the cell's edge. Its metal
        // overlaps the wire's, of one net, which the proof takes as one
        // conductor; no two segments continue the rail from one point.
        let mut m = landing(1000);
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r", "tap.rail", NativeArea::OFF),
            boundary("e", "m1", graph::boundary::Side::RIGHT),
        ]);
        g.segments
            .push(segment("c", "m1", "r", "e", RIGHT, 0, true));
        g.withins
            .push(within("w", "L", "native.tap.rail", End::RIGHT, &["m1"]));
        let d = drawn(&m);
        assert_eq!(box_of(&d, "L", "m1").2, 1000);
        assert_eq!(box_of(&d, "c", "m1").0, 660);
        // Unheld, the landing stands anywhere along the rail: the solve
        // breaks the tie elsewhere than at the end.
        graph(&mut m).withins.clear();
        assert_ne!(box_of(&drawn(&m), "L", "m1").2, 1000);
    }

    #[test]
    fn a_rail_shorter_than_its_landing_conflicts_alike_with_the_within() {
        // A rail 200 nm long, from -1000 to -800, where the landing's
        // narrowest m1 pad, one cut's, 260 nm across, 130 either side of
        // its point, fits nowhere: the pin's window holds the pad within
        // the rail, L.x - 130 >= -1000 and L.x + 130 <= -800, so L.x >=
        // -870 and -L.x >= 930, which no point meets; on the 5 nm grid,
        // -174 and 186. The within at the rail's right end states the
        // same two bounds of its own: its left edge's row, and its end's
        // L.x + 130 = -800. The conflict holds two rows that bound the
        // point so, each the window's or the within's, which name what
        // they hold; a refusal before the solve would hold neither.
        let bounds = |found: metric::Conflict| -> BTreeSet<(i64, i64, bool)> {
            found
                .rows
                .iter()
                .map(|r| {
                    let window = r.names == ["r2"] && r.source.is_empty();
                    let within = r.names == ["L", "native.tap.rail"] && r.source == "w";
                    assert!(window || within, "{r:?}");
                    (r.terms[0].1, r.lower, r.terms.len() == 1)
                })
                .collect()
        };
        let wanted = BTreeSet::from([(1, -174, true), (-1, 186, true)]);
        assert_eq!(bounds(conflict(first_of(&landing(-800)))), wanted);
        let mut m = landing(-800);
        graph(&mut m)
            .withins
            .push(within("w", "L", "native.tap.rail", End::RIGHT, &["m1"]));
        assert_eq!(bounds(conflict(first_of(&m))), wanted);
    }

    /// Two empty rows, upper from 1000 to 1200 and lower from 0 to 200,
    /// their gap pinned; an object of the upper row 100 nm wide, `narrow`,
    /// from 0 to 100; and a column `col` up m1 from a pin p below the rows
    /// to a pin q above them, each window 2000 nm wide, its wire 140 nm
    /// wide, from p.x - 70 to p.x + 70.
    fn narrow_column() -> lowering::Request {
        let mut m = bare(&["x"]);
        for (name, y) in [("upper", 1000), ("lower", 0)] {
            native(&mut m).rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(rect(-500, y, 500, y + 200)),
                ..Default::default()
            });
        }
        native(&mut m).least = vec![200];
        native(&mut m).stated = vec![gap(800, false)];
        objects(&mut m).push(object("narrow", rect(0, 1000, 100, 1200)));
        for (name, y) in [("p", -1000), ("q", 2000)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "x", rect(-1000, y, 1000, y + 140)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m)
            .segments
            .push(segment("col", "m1", "p", "q", UP, 0, false));
        m
    }

    #[test]
    fn a_column_wider_than_its_object_conflicts_by_the_withins_two_rows() {
        // narrow_column's column held within its object by its shapes:
        // p.x - 70 >= 0 and p.x + 70 <= 100, which no p.x meets: 0 >= 140
        // - 100. On the 5 nm grid, p.x >= 14 and -p.x >= -6, each row
        // naming the column and the object, its source the within.
        let mut m = narrow_column();
        graph(&mut m)
            .withins
            .push(within("c", "col", "narrow", End::NEITHER, &[]));
        let found = conflict(first_of(&m));
        let rows: BTreeSet<_> = found
            .rows
            .iter()
            .map(|r| {
                (
                    r.terms.clone(),
                    r.lower,
                    r.upper,
                    r.reason.as_str(),
                    r.names.clone(),
                    r.source.as_str(),
                )
            })
            .collect();
        let names = vec!["col".to_string(), "narrow".to_string()];
        assert_eq!(
            rows,
            BTreeSet::from([
                (
                    vec![("p.x".to_string(), 1)],
                    14,
                    None,
                    "within c: col within narrow, at or right of its left end",
                    names.clone(),
                    "c",
                ),
                (
                    vec![("p.x".to_string(), -1)],
                    -6,
                    None,
                    "within c: col within narrow, at or left of its right end",
                    names,
                    "c",
                ),
            ])
        );
        // No gap between the rows would do: they meet across x alone.
        let Ok(Lowered::Room(room)) = needed_room(&request(&m), Limits::DEFAULT, &mut Vec::new())
        else {
            panic!("a room")
        };
        assert!(room.gaps.is_none());
        assert!(room.conflict.is_some());
    }

    #[test]
    fn a_column_held_by_its_points_stands_its_wire_past_an_object_narrower_than_it() {
        // narrow_column's column, whose 140 nm wire fits nowhere in its
        // 100 nm object (the case above), held by its points: its ends'
        // points, p.x and q.x, which its run up holds equal, each at or
        // right of the object's left edge, 0, and at or left of its right
        // edge, 100. The graph's order takes them as low as they can be,
        // 0, so that the wire stands from -70 to 70, half its width past
        // the left edge. Held by its shapes, as an implementation that
        // ignored `points` would hold it, the same request is the case
        // above's conflict, of the within's rows.
        let mut m = narrow_column();
        graph(&mut m).withins.push(by_points("c", "col", "narrow"));
        let d = drawn(&m);
        assert_eq!((x_of(&d, "p"), x_of(&d, "q")), (0, 0));
        let (x0, _, x1, _) = box_of(&d, "col", "m1");
        assert_eq!((x0, x1), (-70, 70));
        graph(&mut m).withins[0].points = false;
        let found = conflict(first_of(&m));
        assert!(!found.rows.is_empty());
        assert!(found.rows.iter().all(|r| r.source == "c"), "{found:?}");
    }

    #[test]
    fn a_wire_held_by_its_points_holds_both_its_ends_between_the_edges() {
        // program_wiring's wire, its pins' windows 6000 nm wide, p's from
        // -4000 to 2000 and q's from -2000 to 4000, so that each via's m1
        // pad, 260 nm across, stands anywhere along most of them; held by
        // its points within a band from 0 to 1000. Both its ends' points,
        // vp.x and vq.x, stand at or right of 0; the wire's length, vq.x -
        // vp.x, is least wherever vq stands its least length right of vp,
        // and of those points the graph's order takes vp, the left one, as
        // low as it can be: at 0, the band's edge, and vq right of it,
        // within the band. The wire runs right from vp and left from vq, so
        // that its start is the left end in one and the right end in the
        // other: an implementation that held its start alone would leave vp
        // free in the second, and one that held its end alone in the first,
        // and vq, held, at 0, the lowest that the band lets it, with vp its
        // least length left of it, past the band; one that held its shapes,
        // the wire from vp.x - 70, would stand vp at 70.
        use request_testing::graph::segment::Direction::LEFT;
        for (start, end, towards) in [("vp", "vq", RIGHT), ("vq", "vp", LEFT)] {
            let mut m = program_wiring::wire();
            for (pin, x) in m.pins.iter_mut().zip([-1000, 1000]) {
                pin.shape = buffa::MessageField::some(shape(
                    "m1",
                    "x",
                    rect(x - 3000, -400, x + 3000, 400),
                ));
            }
            objects(&mut m).push(object("band", rect(0, -400, 1000, 400)));
            let g = graph(&mut m);
            g.segments = vec![segment("wire", "m2", start, end, towards, 0, false)];
            g.withins.push(by_points("c", "wire", "band"));
            let d = drawn(&m);
            assert_eq!(x_of(&d, "vp"), 0, "{start} to {end}");
            let right = x_of(&d, "vq");
            assert!(0 < right && right <= 1000, "{start} to {end}: {right}");
        }
    }

    #[test]
    fn a_via_held_by_its_point_stands_its_pads_past_an_object_narrower_than_them() {
        // vp's two cuts stated along y, so that every pass but the
        // single-cut one draws its pads exactly as they stay: its m1 pad
        // 260 nm across, a 150 nm cut and 55 nm of m1 either side, 130
        // about its point. In a band from -1000 to -900, 100 nm, the pad
        // fits nowhere. Held by its point, vp.x stands at or right of
        // -1000 and at or left of -900, and the wire's length, vq.x - vp.x,
        // takes vp.x as high as it can be, nearest vq, -900: its pad stands
        // from -1030 to -770, past both edges, 130 nm, half its width, past
        // the right one, at its point, and 30 nm past the left one. Held by
        // its m1 pad, as a pass that drew the pads exactly and ignored
        // `points` would hold it, the same request is the solve's conflict,
        // of the within's rows among others.
        use statements_rust_proto::ledare::two_cuts::Axis;
        let mut m = program_wiring::wire();
        two_cuts(&mut m, Axis::Y);
        objects(&mut m).push(object("band", rect(-1000, -400, -900, 400)));
        graph(&mut m).withins.push(by_points("c", "vp", "band"));
        let d = drawn(&m);
        let pad = box_of(&d, "vp", "m1");
        assert_eq!((x_of(&d, "vp"), pad.0, pad.2), (-900, -1030, -770));
        let w = &mut graph(&mut m).withins[0];
        w.points = false;
        w.layers = vec!["m1".into()];
        let found = conflict(first_of(&m));
        assert!(found.rows.iter().any(|r| r.source == "c"), "{found:?}");
    }

    #[test]
    fn a_point_is_held_inside_an_edge_off_the_grid() {
        // vp held by its point within a band from -1003 to -897, and vq
        // within one from 897 to 1003, their edges off the 5 nm grid, on
        // which the points stand: inside them, vp at or left of -900, the
        // greatest multiple of 5 at or left of -897, and vq at or right of
        // 900, the least at or right of 897. The wire's length, vq.x -
        // vp.x, takes vp as high and vq as low as they can be, each against
        // the band's edge nearer the other: -900 and 900. Rounded outward,
        // the right edge of vp's band would let it take -895, and the left
        // of vq's let vq take 895, each past its band.
        let mut m = program_wiring::wire();
        objects(&mut m).extend([
            object("left", rect(-1003, -400, -897, 400)),
            object("right", rect(897, -400, 1003, 400)),
        ]);
        graph(&mut m)
            .withins
            .extend([by_points("c", "vp", "left"), by_points("d", "vq", "right")]);
        let d = drawn(&m);
        assert_eq!((x_of(&d, "vp"), x_of(&d, "vq")), (-900, 900));
        // A band from -1003 to -1001 holds no multiple of 5, so the point
        // stands nowhere: vp.x >= -1000 and vp.x <= -1005, on the grid
        // vp.x >= -200 and -vp.x >= 201, which the solve's conflict holds,
        // the within's two rows alone. Rounded outward on either side, the
        // band would hold -1005 or -1000, and the solve would draw. Their
        // reasons say "its point": the single-cut pass, the first, states
        // a within by its points as every pass does, where its form of a
        // via's shapes would add "whatever its cuts".
        let mut m = program_wiring::wire();
        objects(&mut m).push(object("band", rect(-1003, -400, -1001, 400)));
        graph(&mut m).withins.push(by_points("c", "vp", "band"));
        let found = conflict(first_of(&m));
        let rows: BTreeSet<_> = found
            .rows
            .iter()
            .map(|r| {
                (
                    r.terms.clone(),
                    r.lower,
                    r.upper,
                    r.reason.as_str(),
                    r.names.clone(),
                    r.source.as_str(),
                )
            })
            .collect();
        let names = vec!["vp".to_string(), "band".to_string()];
        assert_eq!(
            rows,
            BTreeSet::from([
                (
                    vec![("vp.x".to_string(), 1)],
                    -200,
                    None,
                    "within c: vp within band, its point at or right of its left end",
                    names.clone(),
                    "c",
                ),
                (
                    vec![("vp.x".to_string(), -1)],
                    201,
                    None,
                    "within c: vp within band, its point at or left of its right end",
                    names,
                    "c",
                ),
            ])
        );
    }

    /// program_wiring's wire split at a junction j on its m2, from vp to
    /// j and on to vq, each part running right.
    fn bent_wire() -> lowering::Request {
        let mut m = program_wiring::wire();
        let g = graph(&mut m);
        g.nodes.push(junction("j", "m2", false));
        g.segments = vec![
            segment("wire", "m2", "vp", "j", RIGHT, 0, false),
            segment("rest", "m2", "j", "vq", RIGHT, 0, false),
        ];
        m
    }

    #[test]
    fn a_junction_held_by_its_point_stands_inside_the_edges() {
        // bent_wire's junction j held by its point within a band from
        // -603 to -597, whose edges stand off the 5 nm grid, on which j
        // stands: inside them, at or right of -600, the least multiple of
        // 5 at or right of -603, and at or left of -600, the greatest at
        // or left of -597, so at -600 alone. Unheld, nothing places it
        // there. The junction has no shape of its own, so its point is
        // what the within holds, as a via's.
        let unheld = drawn(&bent_wire());
        assert_ne!(x_of(&unheld, "j"), -600);
        let mut m = bent_wire();
        objects(&mut m).push(object("band", rect(-603, -400, -597, 400)));
        graph(&mut m).withins.push(by_points("c", "j", "band"));
        assert_eq!(x_of(&drawn(&m), "j"), -600);
        // A band from -603 to -601 holds no multiple of 5, so j stands
        // nowhere: the solve's conflict, the within's two rows alone, in
        // the single-cut pass, the first, which states it by its point as
        // every pass does ("its point", with nothing of a via's cuts).
        // Rounded outward on either side, the band would hold -605 or
        // -600, and the solve would draw.
        let mut m = bent_wire();
        objects(&mut m).push(object("band", rect(-603, -400, -601, 400)));
        graph(&mut m).withins.push(by_points("c", "j", "band"));
        let found = conflict(first_of(&m));
        let rows: BTreeSet<_> = found
            .rows
            .iter()
            .map(|r| {
                (
                    r.terms.clone(),
                    r.lower,
                    r.reason.as_str(),
                    r.names.clone(),
                    r.source.as_str(),
                )
            })
            .collect();
        let names = vec!["j".to_string(), "band".to_string()];
        assert_eq!(
            rows,
            BTreeSet::from([
                (
                    vec![("j.x".to_string(), 1)],
                    -120,
                    "within c: j within band, its point at or right of its left end",
                    names.clone(),
                    "c",
                ),
                (
                    vec![("j.x".to_string(), -1)],
                    121,
                    "within c: j within band, its point at or left of its right end",
                    names,
                    "c",
                ),
            ])
        );
    }

    #[test]
    fn a_within_against_an_order_of_its_item_beyond_its_object_conflicts_by_both() {
        // vp held on m1 within a band from -1400 to -1000, and ordered
        // right of it: its pads stand at or left of the band's right edge,
        // and right of it by a space, which no point meets. The single-cut
        // pass, the first, which holds vp by its point, as it doesn't know
        // its room, meets it: its point at or left of the band's right edge
        // and its pads right of it. The conflict holds that row of the
        // within's and the order's.
        let mut m = program_wiring::wire();
        objects(&mut m).push(object("band", rect(-1400, -400, -1000, 400)));
        let g = graph(&mut m);
        g.withins
            .push(within("c", "vp", "band", End::NEITHER, &["m1"]));
        g.orders.push(graph::SpatialOrder {
            direction: graph::spatial_order::Direction::LEFT_TO_RIGHT.into(),
            items: vec!["band".into(), "vp".into()],
            ..Default::default()
        });
        let found = conflict(first_of(&m));
        let reasons: Vec<(&str, &str)> = found
            .rows
            .iter()
            .map(|r| (r.reason.as_str(), r.source.as_str()))
            .collect();
        assert!(
            reasons.contains(&(
                "within c: vp within band, its point at or left of its right end, whatever its \
                 cuts",
                "c"
            )),
            "{reasons:?}"
        );
        assert!(
            reasons
                .iter()
                .any(|(reason, _)| reason.starts_with("orders[0]: band left of vp")),
            "{reasons:?}"
        );
    }

    /// The point at which `d` draws `node`.
    fn x_of(d: &lowering::Drawn, node: &str) -> i64 {
        d.points
            .iter()
            .find(|p| p.name == node)
            .unwrap_or_else(|| panic!("{node}'s point"))
            .x
    }

    /// `m` with vp's two cuts stated along `along`.
    fn two_cuts(m: &mut lowering::Request, along: statements_rust_proto::ledare::two_cuts::Axis) {
        use statements_rust_proto::ledare::{Statement, TwoCuts, statement};
        m.stated.push(Statement {
            kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                at: vec!["vp".into()],
                along: along.into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }

    #[test]
    fn two_ends_hold_the_pad_of_the_room_that_spans_the_band() {
        // vp held on m1 at both ends of a band from -1300 to -720, 580 nm:
        // one cut's m1 pad and two along y's are 260 nm across, two along
        // x's 470 + 2 * 55 = 580, which alone stands at both ends, its
        // point at -1010. The single-cut pass, which draws vp at one cut,
        // would have no point if it held one cut's pad at both ends,
        // -1170 and -850; it holds vp's point within the band, and the
        // decide pass each room's pads at both ends where it takes that
        // room. Stated, two cuts along x draw the same.
        for stated in [false, true] {
            let mut m = program_wiring::wire();
            objects(&mut m).push(object("band", rect(-1300, -400, -720, 400)));
            graph(&mut m).withins.extend([
                within("left", "vp", "band", End::LEFT, &["m1"]),
                within("right", "vp", "band", End::RIGHT, &["m1"]),
            ]);
            if stated {
                two_cuts(&mut m, statements_rust_proto::ledare::two_cuts::Axis::X);
            }
            let d = drawn(&m);
            let pad = box_of(&d, "vp", "m1");
            assert_eq!(
                (x_of(&d, "vp"), pad.0, pad.2),
                (-1010, -1300, -720),
                "{stated}"
            );
        }
    }

    #[test]
    fn an_end_holds_the_pad_of_whichever_room_flush() {
        // vp held on m1 at the right end of a band from -1400 to -720: its
        // pad's right edge at -720 whatever its room, its point 290 inside
        // at two cuts along x, -1010, and 130 inside at two along y, -850.
        // One form for both rooms, of either's pad, would stand the other's
        // 160 nm off the end.
        use statements_rust_proto::ledare::two_cuts::Axis;
        for (along, point) in [(Axis::X, -1010), (Axis::Y, -850)] {
            let mut m = program_wiring::wire();
            objects(&mut m).push(object("band", rect(-1400, -400, -720, 400)));
            graph(&mut m)
                .withins
                .push(within("c", "vp", "band", End::RIGHT, &["m1"]));
            two_cuts(&mut m, along);
            let d = drawn(&m);
            assert_eq!(
                (x_of(&d, "vp"), box_of(&d, "vp", "m1").2),
                (point, -720),
                "{along:?}"
            );
        }
    }

    #[test]
    fn a_via_is_held_by_its_own_pads_not_the_square_of_a_wire_that_meets_it() {
        // The wire from vp 500 nm wide, its end a 500 nm square about vp's
        // point, wider than vp's own m2 pad, 150 + 2 * 85 = 320 nm at one
        // cut or two along y (two along x's, 640, is wider than the band).
        // Held on m2 within a band from -1400 to -1000, vp's pad fits for
        // vp.x from -1240 to -1160, and the wire length takes the greatest,
        // nearest vq, the pad from -1320 to -1000; the square, which is the
        // wire's, would fit nowhere: 500 nm in a 400 nm band.
        let wide = || {
            let mut m = program_wiring::wire();
            graph(&mut m).segments[0].width = 500;
            m
        };
        let mut m = wide();
        objects(&mut m).push(object("band", rect(-1400, -400, -1000, 400)));
        graph(&mut m)
            .withins
            .push(within("c", "vp", "band", End::NEITHER, &["m2"]));
        let d = drawn(&m);
        let pad = box_of(&d, "vp", "m2");
        assert_eq!((x_of(&d, "vp"), pad.0, pad.2), (-1160, -1320, -1000));
        // At the right end of a band from -1400 to -600, the pad's right
        // edge at -600, its point 160 inside, -760: the square's right edge
        // stands at another offset, 250, which an end of both would refuse
        // as edges apart.
        let mut m = wide();
        objects(&mut m).push(object("band", rect(-1400, -400, -600, 400)));
        graph(&mut m)
            .withins
            .push(within("c", "vp", "band", End::RIGHT, &["m2"]));
        let d = drawn(&m);
        assert_eq!((x_of(&d, "vp"), box_of(&d, "vp", "m2").2), (-760, -600));
    }

    #[test]
    fn a_pad_off_the_grid_is_held_by_its_exact_edges() {
        // sky130A with m1's enclosure of via1 56 nm, not 55, the grid 5 nm:
        // one cut's m1 pad and two along y's stand 75 + 56 = 131 nm either
        // side of the via's point, off the grid. Within a band from -1261
        // to -999, 262 nm, the pad fits at one point, vp.x = -1130, its
        // edges at the band's, which holds it within, at the left end and
        // at the right end alike. The decide pass's footprints of a via
        // whose cuts it chooses round its pads out to the grid, 135 nm,
        // which would fit nowhere.
        for end in [End::NEITHER, End::LEFT, End::RIGHT] {
            let mut m = program_wiring::wire();
            for rule in &mut m
                .rules
                .get_or_insert_default()
                .layout
                .get_or_insert_default()
                .rules
            {
                if rule.layer == "m1" && rule.other == "via1" {
                    rule.enclosure_nm = rule.enclosure_nm.map(|nm| nm + 1);
                }
            }
            objects(&mut m).push(object("band", rect(-1261, -400, -999, 400)));
            graph(&mut m)
                .withins
                .push(within("c", "vp", "band", end, &["m1"]));
            let d = drawn(&m);
            let pad = box_of(&d, "vp", "m1");
            assert_eq!(
                (x_of(&d, "vp"), pad.0, pad.2),
                (-1130, -1261, -999),
                "{end:?}"
            );
        }
    }

    #[test]
    fn a_within_keeps_nothing_apart() {
        // A column up m1 on net x from a pin below to one above, held
        // within an object whose m1 metal, of net y, spans the object's
        // width, drawn before the routing: the column must cross it, and
        // the within, which only holds the column between the object's
        // edges, proves it apart from that metal on no side. The
        // completion can take no relation (left of it or right of it the
        // within rules out, below or above it the column's run), so the
        // proof lacks the pair: Unproven, naming the column and the
        // object. A within taken as a separation would let it draw.
        let mut m = bare(&["x", "y"]);
        for (name, y) in [("p", -1000), ("q", 1000)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "x", rect(-1000, y, 1000, y + 140)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        let mut obstacle = object("obstacle", rect(-500, -100, 500, 100));
        obstacle.layers = vec!["m1".into()];
        obstacle.role = placed::object::Role::METAL.into();
        obstacle.net = "y".into();
        objects(&mut m).push(obstacle);
        m.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m1", "y", rect(-500, -100, 500, 100)));
        let g = graph(&mut m);
        g.segments
            .push(segment("col", "m1", "p", "q", UP, 0, false));
        g.withins
            .push(within("held", "col", "obstacle", End::NEITHER, &[]));
        let found = first_of(&m);
        let Err(Stopped::Failed(f)) = found else {
            panic!("unproven: {found:?}")
        };
        let Failure::Unproven(f) = *f else {
            panic!("unproven: {f:?}")
        };
        let failures::Lacking::Unseparated(pair) = f.lacking else {
            panic!("an unseparated pair")
        };
        assert_eq!(
            (
                pair.first.as_str(),
                pair.first_net.as_str(),
                pair.second.as_str(),
                pair.second_net.as_str()
            ),
            ("col", "x", "obstacle", "y")
        );
    }

    /// Two frames side by side, left from 0 to 100 nm and right from
    /// 1000 to 2000, each one row 100 nm tall of its name, aligned at
    /// their tops, their gap at least 0, each with an m1 box of its net
    /// at its left, held by an object of its metal (`metal.<frame>`); an
    /// object `box` of the right row from 1300 to 1700; and a column up m1
    /// from a pin p below the rows to a pin q above them, each window
    /// 6000 nm wide.
    pub(super) fn frames() -> lowering::Request {
        use placed::__buffa::oneof::align::Align;
        let mut m = bare(&["x", "left", "right"]);
        let rows = native(&mut m);
        for (name, x, x1) in [("left", 0, 100), ("right", 1000, 2000)] {
            let envelope = rect(x, 0, x1, 100);
            let metal = shape("m1", name, rect(x, 0, x + 100, 100));
            rows.rows.push(placed::Row {
                name: name.into(),
                frame: name.into(),
                envelope: buffa::MessageField::some(envelope.clone()),
                ..Default::default()
            });
            rows.frames.push(placed::Frame {
                name: name.into(),
                rows: vec![name.into()],
                offset: x,
                envelope: buffa::MessageField::some(envelope.clone()),
                extent: buffa::MessageField::some(envelope),
                shapes: vec![metal.clone()],
                ..Default::default()
            });
            rows.owners.push(placed::Owner {
                shape: i32::try_from(rows.shapes.len()).expect("a few shapes"),
                row: name.into(),
                ..Default::default()
            });
            rows.shapes.push(metal);
        }
        let metals = rows.shapes.clone();
        m.placed.get_or_insert_default().shapes = metals;
        let rows = native(&mut m);
        rows.frame_gaps.push(gap(0, true));
        rows.align = buffa::MessageField::some(placed::Align {
            align: Some(Align::Side(placed::align::Side::TOP.into())),
            ..Default::default()
        });
        for (name, x) in [("left", 0), ("right", 1000)] {
            let mut metal = object(&format!("metal.{name}"), rect(x, 0, x + 100, 100));
            metal.row = name.into();
            metal.role = placed::object::Role::METAL.into();
            metal.layers = vec!["m1".into()];
            metal.net = name.into();
            objects(&mut m).push(metal);
        }
        let mut held = object("box", rect(1300, 0, 1700, 100));
        held.row = "right".into();
        objects(&mut m).push(held);
        for (name, y) in [("p", -1000), ("q", 1100)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "x", rect(-3000, y, 3000, y + 140)),
            ));
            graph(&mut m).nodes.push(pin(name, name, NativeArea::OFF));
        }
        graph(&mut m)
            .segments
            .push(segment("col", "m1", "p", "q", UP, 0, false));
        m
    }

    fn decision(m: &lowering::Request) -> lowering::Decision {
        let found = first_of(m);
        let Ok(Lowered::Decision(d)) = found else {
            panic!("a decision: {found:?}")
        };
        messages::decision_message(&d)
    }

    #[test]
    fn a_within_of_a_frames_object_is_held_alike_with_the_frames_gap_derived_or_pinned() {
        // Unheld, the column may stand anywhere across the 6000 nm
        // windows, so its order against each frame's metal is open: the
        // discovery's candidates hold both pairs.
        let mut m = frames();
        let open = decision(&m);
        let pairs = |d: &lowering::Decision| -> Vec<Vec<String>> {
            let found = d.discovery.as_option().expect("a discovery");
            let candidates = found.passes[0].candidates.as_option().expect("candidates");
            candidates
                .pairs
                .iter()
                .map(|p| {
                    let mut items = p.relations[0].items.clone();
                    items.sort();
                    items
                })
                .collect()
        };
        assert_eq!(
            pairs(&open),
            [
                vec!["col".to_string(), "metal.left".to_string()],
                vec!["col".to_string(), "metal.right".to_string()],
            ]
        );
        // Held within the right frame's box, the column stands, before the
        // solve, 200 nm right of that frame's metal, more than m1's 140 nm
        // space, and, the frames' envelopes at least 0 apart, at least
        // 1300 - 1000 + 100 - 100 = 300 nm right of the left frame's:
        // the differences prove both pairs apart, and no candidate stays.
        graph(&mut m)
            .withins
            .push(within("c", "col", "box", End::NEITHER, &[]));
        let derived = decision(&m);
        assert!(pairs(&derived).is_empty());
        // The frames' gap, derived at the boxes' 140 nm space, and pinned
        // there: the same decision, the within's rows relating the column
        // to the frame's offset alike, and the discovery the same; but its
        // work, which is of the solve, not of what it decided: the pinned
        // gap's decide pass solves another problem to the same answer.
        assert_eq!(derived.apart, [140]);
        native(&mut m).frame_gaps = vec![gap(140, false)];
        let without_work = |mut d: lowering::Decision| {
            d.work = buffa::MessageField::none();
            d
        };
        assert_eq!(without_work(decision(&m)), without_work(derived));
    }

    #[test]
    fn the_single_cut_pass_and_the_discovery_problem_hold_a_column_by_its_points() {
        // frames()'s column held by its points within the right frame's
        // box, from 300 to 700 nm right of the frame's offset: its point
        // p.x at least 300 right of it, so its wire's left edge, p.x - 70,
        // at least 230 right of it, and 130 right of that frame's metal,
        // from 0 to 100 of it, short of m1's 140 nm space, which the
        // differences don't prove: that pair stays a candidate. The left
        // frame's metal, from 0 to 100, its envelope's right edge at 100,
        // which the right frame's offset stands at least 0 right of, is at
        // least 330 - 100 = 230 nm left of the wire, which they prove. So
        // of each pass whose discovery the decision reports, the
        // single-cut pass's and the decide pass's, whose discovery problem
        // holds every room, the one candidate. A pass that held the
        // column's wire, as its shapes, would find none (the case above),
        // and one that held nothing both.
        let mut m = frames();
        graph(&mut m).withins.push(by_points("c", "col", "box"));
        let found = decision(&m);
        let discovery = found.discovery.as_option().expect("a discovery");
        assert_eq!(discovery.passes.len(), 2);
        for (k, pass) in discovery.passes.iter().enumerate() {
            let candidates = pass.candidates.as_option().expect("candidates");
            let pairs: Vec<Vec<String>> = candidates
                .pairs
                .iter()
                .map(|p| {
                    let mut items = p.relations[0].items.clone();
                    items.sort();
                    items
                })
                .collect();
            assert_eq!(
                pairs,
                [vec!["col".to_string(), "metal.right".to_string()]],
                "pass {k}"
            );
        }
    }
}

/// The IR's distance (graph.proto's `Distance`; decisions/routing.md, "Two
/// items of the graph are held at most a distance apart, across x or across
/// y, by the IR's own relation, ..."): two items' points at most a distance
/// apart across x, or across y, in the one solve, drawn and decided; a bound
/// that the free drawing meets drawing the same cell; one that can't hold
/// the solve's conflict, which names it; and across y, a bound that only a
/// wider gap between the rows meets, which a free gap widens to and a
/// pinned one's room says.
mod distances {
    use super::rooms::{
        failed_request, least, move_upper, room_of_request, stacked_request, track_request,
        track_room,
    };
    use super::withins::{bare, drawn, first_of};
    use super::*;
    use request_testing::graph::{self, pin::NativeArea};
    use request_testing::{pin, request_pin, shape};

    /// A distance named `d` of `first` and `second`, at most `most` nm.
    fn distance(first: &str, second: &str, most: i64) -> graph::Distance {
        graph::Distance {
            name: "d".into(),
            first: first.into(),
            second: second.into(),
            most,
            ..Default::default()
        }
    }

    /// Two m1 columns on sky130A across two native rows that a pinned gap
    /// holds where they stand: a, of net x, from a pin below the rows to one
    /// above, each window from 2000 to 3000 nm; and b, of net y, from pins
    /// further out, each window from -3000 to 1000, so that neither column
    /// meets the other's pins, and the windows keep them apart. a's x is
    /// free across its windows, right of the rows, where the cell's box
    /// holds it wherever it stands: the graph's order takes it as low as it
    /// can be, at 2070, half its 140 nm wire inside its windows' left edge.
    /// b's would widen the box left of the rows' envelopes, -500, which
    /// bound it as nothing else is drawn: at -430, its wire's left edge at
    /// theirs, 2500 nm from a.
    pub(super) fn two_columns() -> lowering::Request {
        let mut m = bare(&["x", "y"]);
        for (name, y) in [("upper", 1000), ("lower", 0)] {
            native(&mut m).rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(rect(-500, y, 500, y + 200)),
                ..Default::default()
            });
        }
        native(&mut m).least = vec![200];
        native(&mut m).stated = vec![gap(800, false)];
        for (column, net, x0, x1, low, high) in [
            ("a", "x", 2000, 3000, -1000, 2000),
            ("b", "y", -3000, 1000, -2000, 3000),
        ] {
            let ends = [format!("{column}0"), format!("{column}1")];
            for (end, y) in ends.iter().zip([low, high]) {
                m.pins
                    .push(request_pin(end, shape("m1", net, rect(x0, y, x1, y + 140))));
                graph(&mut m).nodes.push(pin(end, end, NativeArea::OFF));
            }
            graph(&mut m)
                .segments
                .push(segment(column, "m1", &ends[0], &ends[1], UP, 0, false));
        }
        m
    }

    /// The x at which `d` draws `node`.
    fn x_of(d: &lowering::Drawn, node: &str) -> i64 {
        d.points
            .iter()
            .find(|p| p.name == node)
            .unwrap_or_else(|| panic!("{node}'s point"))
            .x
    }

    /// `m` with `distances`.
    fn with(m: &lowering::Request, distances: Vec<graph::Distance>) -> lowering::Request {
        let mut m = m.clone();
        graph(&mut m).distances = distances;
        m
    }

    /// The conflict that `found` fails with.
    fn conflict(found: Result<Lowered, Stopped>) -> metric::Conflict {
        let Err(Stopped::Failed(f)) = found else {
            panic!("a conflict: {found:?}")
        };
        let Failure::Constraint(c) = *f else {
            panic!("a conflict: {f:?}")
        };
        c.conflict.expect("its rows")
    }

    #[test]
    fn a_distance_holds_its_two_points_within_it_either_way_round() {
        // two_columns' a at 2070 and b at -430, free. Held at most 1500
        // apart, b's point stands at or right of 2070 - 1500 = 570, which
        // its windows allow, up to 930, and the graph's order takes it as
        // low as it can be: 570, its wire's ends with it. Named either way
        // round, the same: each of the distance's two differences holds,
        // so that an implementation that stated one, the first's at most
        // the distance past the second's or the other, would leave b free
        // one way round.
        let m = two_columns();
        let free = drawn(&m);
        assert_eq!((x_of(&free, "a0"), x_of(&free, "b0")), (2070, -430));
        for (first, second) in [("a", "b"), ("b", "a")] {
            let d = drawn(&with(&m, vec![distance(first, second, 1500)]));
            let at = ["a0", "a1", "b0", "b1"].map(|n| x_of(&d, n));
            assert_eq!(at, [2070, 2070, 570, 570], "{first} and {second}");
        }
        // A bound off the 5 nm grid is rounded down to it, so that the
        // points, which stand on it, stand within the bound: at most 1497
        // apart, b stands at 575, 1495 from a, where a bound rounded up
        // would stand it at 570, 1500 from a.
        let d = drawn(&with(&m, vec![distance("a", "b", 1497)]));
        assert_eq!((x_of(&d, "a0"), x_of(&d, "b0")), (2070, 575));
    }

    #[test]
    fn a_distance_the_free_drawing_meets_draws_the_same_cell() {
        // The best of a set is the best of any part of it that holds it:
        // two_columns' columns, 2500 nm apart free, held at most that far
        // apart, or further, draw every point and shape where they stand
        // free.
        let m = two_columns();
        let free = drawn(&m);
        for most in [2500, 2503, 6000, 1_000_000] {
            let d = drawn(&with(&m, vec![distance("a", "b", most)]));
            assert_eq!(d.points, free.points, "{most}");
            assert_eq!(d.shapes, free.shapes, "{most}");
        }
    }

    #[test]
    fn a_distance_that_cant_hold_is_the_solves_conflict_naming_it() {
        // Held at most 1000 nm apart, b's point would stand at or right of
        // 2070 - 1000 = 1070, past its windows' 930: the solve's conflict,
        // the distance's row among its rows, which names both columns, its
        // source the distance by its name and its reason by its label; and
        // the room of the failure the same conflict, which no gap between
        // the rows would mend, as they meet across x alone.
        let m = with(&two_columns(), vec![distance("a", "b", 1000)]);
        let found = conflict(first_of(&m));
        let named: Vec<_> = found.rows.iter().filter(|r| r.source == "d").collect();
        assert_eq!(named.len(), 1, "{found:?}");
        // b0.x - a0.x >= -1000, in the conflict's 5 nm grid steps.
        assert_eq!(
            (
                named[0].reason.as_str(),
                named[0].names.clone(),
                named[0].lower,
                found.grid
            ),
            (
                "distance d: b at most 1000 nm left of a, by their points",
                vec!["a".to_string(), "b".to_string()],
                -200,
                5
            )
        );
        let mut terms = named[0].terms.clone();
        terms.sort();
        assert_eq!(terms, [("a0.x".to_string(), -1), ("b0.x".to_string(), 1)]);
        let Ok(Lowered::Room(room)) = needed_room(&request(&m), Limits::DEFAULT, &mut Vec::new())
        else {
            panic!("a room")
        };
        assert!(room.gaps.is_none());
        let rows = room.conflict.expect("its conflict").rows;
        assert!(rows.iter().any(|r| r.source == "d"), "{rows:?}");
    }

    #[test]
    fn a_distance_that_leaves_two_columns_no_relation_is_unproven_naming_it() {
        // two_columns with b's windows from -3000 to 3000, so that its x may
        // stand at a's, held at most 0 apart: no difference contradicts it,
        // b at a, and the distance keeps nothing apart, so that the two
        // columns, which overlap in height, have no relation that keeps them
        // apart: left or right of each other the distance rules out, below
        // or above their runs. The completion finds every relation of the
        // pair ruled out, and the lowering fails as Unproven, naming the
        // pair, the distance's row among the rows that rule out each
        // relation across x, as a within that leaves two shapes no relation
        // does (decisions/routing.md, "A column written within a band's ends
        // is held there by the IR's own relation, ...").
        let mut m = two_columns();
        for pin in m.pins.iter_mut().filter(|p| p.name.starts_with('b')) {
            let r = pin
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            r.x1 = 3000;
        }
        let m = with(&m, vec![distance("a", "b", 0)]);
        let found = first_of(&m);
        let Err(Stopped::Failed(f)) = found else {
            panic!("unproven: {found:?}")
        };
        let Failure::Unproven(u) = *f else {
            panic!("unproven: {f:?}")
        };
        let ruled = u.ruled_out.expect("a pair ruled out");
        let mut items = ruled.items.clone();
        items.sort();
        assert_eq!(items, ["a", "b"]);
        let across: Vec<_> = ruled
            .relations
            .iter()
            .filter(|r| {
                r.order.direction.as_known() == Some(graph::spatial_order::Direction::LEFT_TO_RIGHT)
            })
            .collect();
        assert_eq!(across.len(), 2, "{ruled:?}");
        for r in across {
            assert!(r.conflict.rows.iter().any(|row| row.source == "d"), "{r:?}");
        }
    }

    /// two_columns with a via v of m1 to m2 at b's upper pin, b1, made
    /// 540 nm tall to hold v's m1, so that a distance holds a pin, a0,
    /// whose point the solve places within its window, against a via. Free,
    /// a stands where it did, at 2070, and b, v with it, at -180, v's m1
    /// pad's left edge at the rows' envelopes', -500, as the cell's box,
    /// which nothing else drawn bounds there, would widen left of them.
    fn pin_and_via() -> lowering::Request {
        let mut m = two_columns();
        for pin in m.pins.iter_mut().filter(|p| p.name == "b1") {
            let r = pin
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            r.y1 += 400;
        }
        graph(&mut m)
            .nodes
            .push(request_testing::via("v", "m1", "m2", Some("b1"), None));
        m
    }

    #[test]
    fn a_distance_holds_a_pin_within_it_of_a_via_either_way_round() {
        // A pin's point, where the graph's segments meet it, is a variable
        // of the solve within its window, as a via's is: held at most 1500
        // nm from a0, v's point stands at or right of 2070 - 1500 = 570,
        // which b1's window allows, and the graph's order takes it as low
        // as it can be, b's column with it; a0 where it stood. Named either
        // way round, the same.
        let m = pin_and_via();
        let points = |d: &lowering::Drawn| ["a0", "a1", "b0", "b1", "v"].map(|n| x_of(d, n));
        assert_eq!(points(&drawn(&m)), [2070, 2070, -180, -180, -180]);
        for (first, second) in [("a0", "v"), ("v", "a0")] {
            let d = drawn(&with(&m, vec![distance(first, second, 1500)]));
            assert_eq!(
                points(&d),
                [2070, 2070, 570, 570, 570],
                "{first} and {second}"
            );
        }
    }

    #[test]
    fn a_distance_of_a_pin_the_free_drawing_meets_draws_the_same_cell() {
        // pin_and_via's a0 and v, 2250 nm apart free, held at most that far
        // apart, or further, either way round: every point and shape where
        // it stands free.
        let m = pin_and_via();
        let free = drawn(&m);
        assert_eq!(x_of(&free, "a0") - x_of(&free, "v"), 2250);
        for most in [2250, 2253, 6000, 1_000_000] {
            for (first, second) in [("a0", "v"), ("v", "a0")] {
                let d = drawn(&with(&m, vec![distance(first, second, most)]));
                assert_eq!(d.points, free.points, "{most}: {first} and {second}");
                assert_eq!(d.shapes, free.shapes, "{most}: {first} and {second}");
            }
        }
    }

    #[test]
    fn a_distance_of_a_pin_that_cant_hold_is_the_solves_conflict_naming_it() {
        // Held at most 1000 nm from a0, v's point would stand at or right of
        // 1070, past where b1's window holds v's m1: the solve's conflict,
        // the distance's row among its rows, of the pin's point, a0.x, and
        // the via's, v.x, naming both items in the distance's order, its
        // source the distance by its name.
        for (first, second) in [("a0", "v"), ("v", "a0")] {
            let m = with(&pin_and_via(), vec![distance(first, second, 1000)]);
            let found = conflict(first_of(&m));
            let named: Vec<_> = found.rows.iter().filter(|r| r.source == "d").collect();
            assert_eq!(named.len(), 1, "{found:?}");
            // v.x - a0.x >= -1000, in the conflict's 5 nm grid steps.
            assert_eq!(
                (
                    named[0].reason.as_str(),
                    named[0].names.clone(),
                    named[0].lower,
                    found.grid
                ),
                (
                    "distance d: v at most 1000 nm left of a0, by their points",
                    vec![first.to_string(), second.to_string()],
                    -200,
                    5
                )
            );
            let mut terms = named[0].terms.clone();
            terms.sort();
            assert_eq!(terms, [("a0.x".to_string(), -1), ("v.x".to_string(), 1)]);
        }
    }

    /// `m`'s first request's decision, and the drawing request of it, on
    /// the rows placed again at its gap (`rooms::stacked_request`'s),
    /// whose first request is `drawn_by`.
    fn decided_then_drawn(
        m: &lowering::Request,
        drawn_by: &lowering::Request,
    ) -> (Decision, Result<Lowered, Stopped>) {
        let mut decision = match first(&request(m), Limits::DEFAULT, &mut traces::Untraced) {
            Ok(Lowered::Decision(decision)) => *decision,
            found => panic!("a decision: {found:?}"),
        };
        decision.work = Default::default();
        let mut again = drawn_by.clone();
        move_upper(&mut again, decision.gaps[0] - 400);
        let placed = request(&again).placed;
        let asked = Drawing {
            first: request(drawn_by),
            decision: decision.clone(),
            native_rows: placed.native_rows.expect("the rows"),
            shapes: placed.shapes,
            extent: placed.extent,
        };
        let found = drawing(&asked, Limits::DEFAULT, &mut traces::Untraced);
        (decision, found)
    }

    #[test]
    fn the_decided_point_holds_a_distance_which_the_drawing_request_checks() {
        // stacked_request's vias p and q, at their pins, whose gap the
        // first request decides, the drawing request drawing its point on
        // the rows as placed again (docs/proposals/done/lowering_objective.md,
        // "The drawing request draws the decided point"). Held at most
        // their decided distance apart, the same decision, which its
        // drawing checks and draws: a bound that the point meets changes
        // nothing.
        let m = stacked_request(600);
        let (decision, _) = decided_then_drawn(&m, &m);
        let x = |d: &Decision, node: &str| *d.point.get(format!("{node}.x").as_str()).expect("x");
        let apart = (x(&decision, "q") - x(&decision, "p")).abs();
        let held = with(&m, vec![distance("p", "q", apart)]);
        let (again, found) = decided_then_drawn(&held, &held);
        // Its choices, its gaps, its levels and its point the same; what
        // its discovery records of a pair that its differences prove apart
        // may cite the distance's rows among them, as they are rows of its
        // model.
        let decided = |d: &Decision| {
            let mut m = messages::decision_message(d);
            m.discovery = Default::default();
            m
        };
        assert_eq!(decided(&again), decided(&decision));
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}")
        };
        let d = messages::drawn_message(&d);
        assert_eq!(
            x_of(&d, "q") - x_of(&d, "p"),
            x(&decision, "q") - x(&decision, "p")
        );
        // A drawing request whose first request holds p and q nearer than
        // the decision stood them is a fault that names the distance's
        // row: the check reads the distance as the model does, and the
        // drawing solves nothing to mend it.
        let nearer = with(&m, vec![distance("p", "q", apart - 5)]);
        let (_, found) = decided_then_drawn(&m, &nearer);
        let Err(Stopped::Failed(f)) = found else {
            panic!("a fault: {found:?}")
        };
        let Failure::Refused {
            kind: RefusedKind::Fault,
            text,
        } = *f
        else {
            panic!("a fault: {f:?}")
        };
        assert!(
            text.contains("distance d: ")
                && text.contains(": the decision's point breaks it on the rows as placed, "),
            "{text}"
        );
    }

    #[test]
    fn the_decided_point_holds_a_distance_of_a_pin_which_the_drawing_request_checks() {
        // stacked_request's pin p0, at which the via p stands, and the via
        // q, held at most their decided distance apart, either way round:
        // the same decision, which its drawing checks and draws; held nearer
        // than the decision stood them, a fault of the drawing request that
        // names the distance's row, which reads the pin's point as the
        // model does.
        let m = stacked_request(600);
        let (decision, _) = decided_then_drawn(&m, &m);
        let x = |d: &Decision, node: &str| *d.point.get(format!("{node}.x").as_str()).expect("x");
        let apart = (x(&decision, "q") - x(&decision, "p0")).abs();
        let decided = |d: &Decision| {
            let mut m = messages::decision_message(d);
            m.discovery = Default::default();
            m
        };
        for (first, second) in [("p0", "q"), ("q", "p0")] {
            let held = with(&m, vec![distance(first, second, apart)]);
            let (again, found) = decided_then_drawn(&held, &held);
            assert_eq!(decided(&again), decided(&decision), "{first} and {second}");
            let Ok(Lowered::Drawn(d)) = found else {
                panic!("a drawing: {found:?}")
            };
            let d = messages::drawn_message(&d);
            assert_eq!(
                x_of(&d, "q") - x_of(&d, "p0"),
                x(&decision, "q") - x(&decision, "p0")
            );
            let nearer = with(&m, vec![distance(first, second, apart - 5)]);
            let (_, found) = decided_then_drawn(&m, &nearer);
            let Err(Stopped::Failed(f)) = found else {
                panic!("a fault: {found:?}")
            };
            let Failure::Refused {
                kind: RefusedKind::Fault,
                text,
            } = *f
            else {
                panic!("a fault: {f:?}")
            };
            assert!(
                text.contains("distance d: ")
                    && text.contains(": the decision's point breaks it on the rows as placed, "),
                "{text}"
            );
        }
    }

    /// A distance named `d` of `first` and `second` across y
    /// (`Distance.across_y`), at most `most` nm.
    fn across_y(first: &str, second: &str, most: i64) -> graph::Distance {
        graph::Distance {
            across_y: true,
            ..distance(first, second, most)
        }
    }

    /// The y at which `d` draws `node`.
    fn y_of(d: &lowering::Drawn, node: &str) -> i64 {
        d.points
            .iter()
            .find(|p| p.name == node)
            .unwrap_or_else(|| panic!("{node}'s point"))
            .y
    }

    /// two_columns turned a quarter: two m1 tracks on sky130A beside the
    /// same two native rows, held where they stand: a, of net x, from a pin
    /// left of the rows to one right of them, each window from 2000 to 3000
    /// nm up; and b, of net y, from pins further out, each window from
    /// -3000 to 1000, so that neither track meets the other's pins, and the
    /// windows keep them apart. a's y is free across its windows, above the
    /// rows, where the cell's box holds it: the graph's order takes it as
    /// low as it can be, at 2070, half its 140 nm wire inside its windows'
    /// lower edge. b's would widen the box below the rows' envelopes, 0,
    /// which bound it as nothing else is drawn: at 70, its wire's lower edge
    /// at theirs, 2000 nm below a.
    fn two_tracks() -> lowering::Request {
        let mut m = bare(&["x", "y"]);
        for (name, y) in [("upper", 1000), ("lower", 0)] {
            native(&mut m).rows.push(placed::Row {
                name: name.into(),
                offset: y,
                envelope: buffa::MessageField::some(rect(-500, y, 500, y + 200)),
                ..Default::default()
            });
        }
        native(&mut m).least = vec![200];
        native(&mut m).stated = vec![gap(800, false)];
        for (track, net, y0, y1, left, right) in [
            ("a", "x", 2000, 3000, -1000, 2000),
            ("b", "y", -3000, 1000, -2000, 3000),
        ] {
            let ends = [format!("{track}0"), format!("{track}1")];
            for (end, x) in ends.iter().zip([left, right]) {
                m.pins
                    .push(request_pin(end, shape("m1", net, rect(x, y0, x + 140, y1))));
                graph(&mut m).nodes.push(pin(end, end, NativeArea::OFF));
            }
            graph(&mut m)
                .segments
                .push(segment(track, "m1", &ends[0], &ends[1], RIGHT, 0, false));
        }
        m
    }

    #[test]
    fn a_distance_across_y_holds_its_two_points_within_it_either_way_round() {
        // two_tracks' a at 2070 and b at 70, free. Held at most 1500 apart
        // across y, b's point stands at or above 2070 - 1500 = 570, which
        // its windows allow, up to 930, and the graph's order takes it as
        // low as it can be: 570, its wire's ends with it, every x where it
        // stood. Named either way round, the same: each of the distance's two
        // differences holds.
        let m = two_tracks();
        let free = drawn(&m);
        assert_eq!((y_of(&free, "a0"), y_of(&free, "b0")), (2070, 70));
        for (first, second) in [("a", "b"), ("b", "a")] {
            let d = drawn(&with(&m, vec![across_y(first, second, 1500)]));
            let at = ["a0", "a1", "b0", "b1"].map(|n| y_of(&d, n));
            assert_eq!(at, [2070, 2070, 570, 570], "{first} and {second}");
            for n in ["a0", "a1", "b0", "b1"] {
                assert_eq!(x_of(&d, n), x_of(&free, n), "{n}");
            }
        }
        // A bound off the 5 nm grid is rounded down to it, as across x.
        let d = drawn(&with(&m, vec![across_y("a", "b", 1497)]));
        assert_eq!((y_of(&d, "a0"), y_of(&d, "b0")), (2070, 575));
    }

    #[test]
    fn a_distance_holds_x_unless_it_is_across_y() {
        // two_tracks' pins a0 and b0, whose windows are their wires' width
        // across x, 1000 nm apart there, and 2000 nm apart up and down. The
        // same distance of them at most 1500 nm: unset, across x, which they
        // meet, the free cell; across y, b0 raised to 570. A distance that
        // read its axis wrong would draw one where the other draws.
        let m = two_tracks();
        let free = drawn(&m);
        assert_eq!(x_of(&free, "a0") - x_of(&free, "b0"), 1000);
        let unset = drawn(&with(&m, vec![distance("a0", "b0", 1500)]));
        assert_eq!(unset.points, free.points);
        assert_eq!(unset.shapes, free.shapes);
        let up = drawn(&with(&m, vec![across_y("a0", "b0", 1500)]));
        assert_eq!((y_of(&up, "a0"), y_of(&up, "b0")), (2070, 570));
    }

    #[test]
    fn a_distance_across_y_the_free_drawing_meets_draws_the_same_cell() {
        // two_tracks' tracks, 2000 nm apart free, held at most that far
        // apart across y, or further, draw every point and shape where they
        // stand free.
        let m = two_tracks();
        let free = drawn(&m);
        for most in [2000, 2003, 6000, 1_000_000] {
            let d = drawn(&with(&m, vec![across_y("a", "b", most)]));
            assert_eq!(d.points, free.points, "{most}");
            assert_eq!(d.shapes, free.shapes, "{most}");
        }
    }

    #[test]
    fn a_distance_across_y_that_cant_hold_is_the_solves_conflict_naming_it() {
        // Held at most 1000 nm apart across y, b's point would stand at or
        // above 2070 - 1000 = 1070, past its windows' 930: the solve's
        // conflict, the distance's row among its rows, of the two tracks'
        // starts' y, its reason saying "below" where across x it says "left
        // of", its source the distance by its name; and the room of the
        // failure the same conflict, which no gap between the rows mends,
        // as neither track moves with them.
        let m = with(&two_tracks(), vec![across_y("a", "b", 1000)]);
        let found = conflict(first_of(&m));
        let named: Vec<_> = found.rows.iter().filter(|r| r.source == "d").collect();
        assert_eq!(named.len(), 1, "{found:?}");
        assert_eq!(
            (
                named[0].reason.as_str(),
                named[0].names.clone(),
                named[0].lower,
                found.grid
            ),
            (
                "distance d: b at most 1000 nm below a, by their points",
                vec!["a".to_string(), "b".to_string()],
                -200,
                5
            )
        );
        let mut terms = named[0].terms.clone();
        terms.sort();
        assert_eq!(terms, [("a0.y".to_string(), -1), ("b0.y".to_string(), 1)]);
        let Ok(Lowered::Room(room)) = needed_room(&request(&m), Limits::DEFAULT, &mut Vec::new())
        else {
            panic!("a room")
        };
        assert!(room.gaps.is_none());
        let rows = room.conflict.expect("its conflict").rows;
        assert!(rows.iter().any(|r| r.source == "d"), "{rows:?}");
    }

    #[test]
    fn a_distance_across_y_that_leaves_two_tracks_no_relation_is_unproven_naming_it() {
        // two_tracks with b's windows from -3000 to 3000, so that its y may
        // stand at a's, held at most 0 apart across y: no difference
        // contradicts it, and the two tracks, which overlap across x, have
        // no relation that keeps them apart: above or below each other the
        // distance rules out, left or right their pins. The lowering fails as
        // Unproven, naming the pair, the distance's row among the rows that
        // rule out each relation up and down.
        let mut m = two_tracks();
        for pin in m.pins.iter_mut().filter(|p| p.name.starts_with('b')) {
            let r = pin
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            r.y1 = 3000;
        }
        let m = with(&m, vec![across_y("a", "b", 0)]);
        let found = first_of(&m);
        let Err(Stopped::Failed(f)) = found else {
            panic!("unproven: {found:?}")
        };
        let Failure::Unproven(u) = *f else {
            panic!("unproven: {f:?}")
        };
        let ruled = u.ruled_out.expect("a pair ruled out");
        let mut items = ruled.items.clone();
        items.sort();
        assert_eq!(items, ["a", "b"]);
        let up_and_down: Vec<_> = ruled
            .relations
            .iter()
            .filter(|r| {
                r.order.direction.as_known() != Some(graph::spatial_order::Direction::LEFT_TO_RIGHT)
            })
            .collect();
        assert_eq!(up_and_down.len(), 2, "{ruled:?}");
        for r in up_and_down {
            assert!(r.conflict.rows.iter().any(|row| row.source == "d"), "{r:?}");
        }
    }

    /// rooms' track_request, the 1000 nm m3 track `wide` between the two
    /// rows pinned 400 nm apart, with a via t of m1 to m2, of net x, at its
    /// pin t0 on m2, a 320 nm square off the rows at `y` nm up, which moves
    /// with neither row.
    fn track_and_via(y: i64) -> lowering::Request {
        let mut m = track_request();
        m.pins.push(request_pin(
            "t0",
            shape("m2", "x", rect(-8000, y, -7680, y + 320)),
        ));
        graph(&mut m).nodes.extend([
            pin("t0", "t0", NativeArea::OFF),
            request_testing::via("t", "m1", "m2", Some("t0"), None),
        ]);
        m
    }

    #[test]
    fn a_distance_across_y_that_only_a_wider_gap_meets_widens_a_free_one_and_is_a_pinned_ones_room()
    {
        // The track needs the rows track_room apart, 1600 nm on sky130A,
        // which the pinned 400 doesn't give: the room's least gap. Held
        // across y at most 6000 nm from t, at 10000 nm up, the track's point
        // stands at or above t's less 6000, past where the least gap stands
        // it: the room's least gap is the one at which the track, as low as
        // the bound lets it, keeps m3's space from the upper row's bound, the
        // bound pulling the gap wider than the track alone asks. Free, the
        // first request decides that gap, and draws the track within the
        // bound. A room that left the distance out would say track_room; a
        // decision that did would stand the track lower.
        let alone = failed_request(&track_request());
        let room = track_room(&alone.request);
        assert_eq!(least(&room_of_request(&alone)), [room]);
        let mut m = track_and_via(10000);
        graph(&mut m).distances = vec![across_y("wide", "t", 6000)];
        let failed = failed_request(&m);
        assert!(
            failed.conflict.rows.iter().any(|r| r.source == "d"),
            "{:?}",
            failed.conflict
        );
        let found = least(&room_of_request(&failed));
        let tech = rules(&failed.request).expect("rules");
        let space = tech.space("m3", None).expect("m3 space");
        let mut free = m.clone();
        native(&mut free).stated[0] = gap(400, true);
        let decision = match first(&request(&free), Limits::DEFAULT, &mut traces::Untraced) {
            Ok(Lowered::Decision(decision)) => *decision,
            found => panic!("a decision: {found:?}"),
        };
        // t's point as low as its pad lets it stand in its pin, the track's
        // at t's less 6000; the track's upper edge 500 above that, the
        // upper row's bound m3's space above it, which stands at the gap
        // above the lower row's top, 100.
        let at = *decision.point.get("t.y").expect("t's y");
        let wide = *decision.point.get("wide0.y").expect("the track's y");
        assert!((10000..10320).contains(&at), "{at}");
        assert_eq!(wide, at - 6000);
        let wider = (at - 6000) + 500 + space - 100;
        assert!(wider > room, "{wider} {room}");
        assert_eq!(found, [wider]);
        assert_eq!(decision.gaps, [wider]);
    }

    #[test]
    fn a_distance_across_y_that_no_gap_meets_is_a_conflict_whatever_the_gaps() {
        // t at 10000 nm below the rows, and the track, which stands above
        // the lower row, the one that the room keeps where it stands, held
        // at most 6000 nm from it across y: no gap between the rows lets it
        // hold, and only a narrower gap could bring it nearer, which the
        // room, whose gaps are at least as placed, never gives. Its room is
        // of no gaps, and its conflict, what can't hold whatever the gaps,
        // names the distance; the same with the gap free, as the first
        // request's own conflict.
        let mut m = track_and_via(-10000);
        graph(&mut m).distances = vec![across_y("wide", "t", 6000)];
        let failed = failed_request(&m);
        let room = room_of_request(&failed);
        assert_eq!(room.gaps, None, "{room:?}");
        let rows = room
            .conflict
            .expect("what can't hold whatever the gaps")
            .rows;
        assert!(rows.iter().any(|r| r.source == "d"), "{rows:?}");
        native(&mut m).stated[0] = gap(400, true);
        let found = conflict(first_of(&m));
        assert!(found.rows.iter().any(|r| r.source == "d"), "{found:?}");
    }

    #[test]
    fn the_decided_point_holds_a_distance_across_y_which_the_drawing_request_checks() {
        // stacked_request's vias p and q, and the pin p0, held across y at
        // most their decided distance apart, either way round: the same
        // decision, which its drawing checks and draws. Held nearer than the
        // decision stood them, the drawing request fails naming the
        // distance's row, which it reads of the points' y as the model does:
        // its point breaks the row, a fault, or, where the decision stood the
        // two as near as the stated order p below q lets them, as it stands
        // p and q, the row contradicts that order, the solve's conflict.
        let m = stacked_request(600);
        let (decision, _) = decided_then_drawn(&m, &m);
        let y = |d: &Decision, node: &str| *d.point.get(format!("{node}.y").as_str()).expect("y");
        let decided = |d: &Decision| {
            let mut m = messages::decision_message(d);
            m.discovery = Default::default();
            m
        };
        for (first, second) in [("p", "q"), ("q", "p"), ("p0", "q"), ("q", "p0")] {
            let apart = (y(&decision, second) - y(&decision, first)).abs();
            assert!(apart > 0, "{first} and {second}");
            let held = with(&m, vec![across_y(first, second, apart)]);
            let (again, found) = decided_then_drawn(&held, &held);
            assert_eq!(decided(&again), decided(&decision), "{first} and {second}");
            let Ok(Lowered::Drawn(d)) = found else {
                panic!("a drawing: {found:?}")
            };
            let d = messages::drawn_message(&d);
            assert_eq!(
                y_of(&d, second) - y_of(&d, first),
                y(&decision, second) - y(&decision, first)
            );
            let nearer = with(&m, vec![across_y(first, second, apart - 5)]);
            let (_, found) = decided_then_drawn(&m, &nearer);
            let Err(Stopped::Failed(f)) = found else {
                panic!("a failure: {found:?}")
            };
            match *f {
                Failure::Refused {
                    kind: RefusedKind::Fault,
                    text,
                } => assert!(
                    text.contains("distance d: ")
                        && text
                            .contains(": the decision's point breaks it on the rows as placed, "),
                    "{text}"
                ),
                Failure::Constraint(c) => {
                    let rows = c.conflict.expect("its rows").rows;
                    assert!(rows.iter().any(|r| r.source == "d"), "{rows:?}");
                }
                f => panic!("a failure naming the distance: {f:?}"),
            }
        }
    }
}

/// An exported pin piece held a pad long wherever it is a pad wide
/// (decisions/routing.md, "A block whose pins a parent lands on draws its
/// pin columns a via's pad wide, ..."): a child's stub to its cell's edge
/// lengthened in every pass, a parent's via landing on it, which the
/// stub as short as its metal allows refuses, and the drawing request's
/// check of the row.
mod pin_lengths {
    use super::withins::{bare, box_of, drawn, first_of};
    use super::*;
    use request_testing::graph::{
        self,
        boundary::Side,
        pin::NativeArea,
        segment::Direction::{DOWN, LEFT},
    };
    use request_testing::{boundary, descriptor, junction, pin, request_pin, shape, via};

    /// A child on `pdk`: its port x's m2 pin p, 800 by 400 nm about the
    /// origin, on metal drawn before the routing, which holds the stub's
    /// area and is the cell's extent so far,
    /// from which the m2 stub, `width` wide (0: m2's least), runs down to
    /// the cell's bottom edge, x's pin where `exported`. Nothing but the
    /// stub's metal, its one grid step of length and the rule holds the
    /// edge below p's point, which the objective pulls in.
    pub(super) fn child(pdk: &str, width: i64, exported: bool) -> lowering::Request {
        let mut m = bare(&["x"]);
        m.rules = buffa::MessageField::some(descriptor(pdk));
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        module.ports.push(circuit_rust_proto::ledare::Port {
            name: "x".into(),
            direction: circuit_rust_proto::ledare::port::Direction::INOUT.into(),
            ..Default::default()
        });
        let metal = shape("m2", "x", rect(-400, -200, 400, 200));
        m.pins.push(request_pin("p", metal.clone()));
        let placed = m.placed.get_or_insert_default();
        placed.shapes.push(metal);
        placed.extent = buffa::MessageField::some(rect(-400, -200, 400, 200));
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::REQUIRED),
            boundary("edge", "m2", Side::BOTTOM),
        ];
        g.segments = vec![segment("stub", "m2", "p", "edge", DOWN, width, false)];
        if exported {
            g.exports.push(graph::Export {
                net: "x".into(),
                segment: "stub".into(),
                ..Default::default()
            });
        }
        m
    }

    /// The stub's m2 as `d` draws it.
    fn stub(d: &lowering::Drawn) -> (i64, i64, i64, i64) {
        box_of(d, "stub", "m2")
    }

    #[test]
    fn a_pin_piece_a_pad_wide_is_held_a_pad_long_and_one_narrower_isnt() {
        // On gf180mcuD m2's least width, 280 nm, is a via2's pad on m2
        // across, its 260 nm cut and 10 nm each side, and the pad is
        // 380 nm along, its 60 nm end enclosures. Not exported, the stub is
        // as short as its metal and its one grid step of length allow,
        // 285 nm, as the gf180mcuD blocks' input stubs were: the cell's
        // edge at its extent's, -200, and p's point 145 nm above it, at
        // -55. Exported, it is 380 nm long, as wide as before: the edge
        // where it was, p's point 95 nm further up.
        let free = stub(&drawn(&child("gf180mcuD", 0, false)));
        let held = stub(&drawn(&child("gf180mcuD", 0, true)));
        assert_eq!(free, (-400, -200, -120, 85));
        assert_eq!(held, (-400, -200, -120, 180));
        // On sky130A m2's least, 140 nm, holds no via2's pad across, 280
        // by 370 nm, so its pin no parent's via lands on is drawn as it
        // was, exported or not.
        assert_eq!(
            stub(&drawn(&child("sky130A", 0, true))),
            stub(&drawn(&child("sky130A", 0, false)))
        );
        // At 380 nm wide on gf180mcuD it holds the pad either way round,
        // and so needs only the pad's 280 nm along, which its own width
        // and a grid step already exceed: as drawn without the rule.
        assert_eq!(
            stub(&drawn(&child("gf180mcuD", 380, true))),
            stub(&drawn(&child("gf180mcuD", 380, false)))
        );
    }

    #[test]
    fn a_pin_of_a_straight_runs_pieces_is_held_a_pad_long_as_a_whole() {
        // The stub split at a junction j into two pieces, the upper from p
        // and the lower to the edge, exported as one pin, the lower among
        // the upper's parts (`Export.parts`, a straight run's segments in
        // turn): the rule holds the union a pad long, 380 nm, from the
        // upper's start to the lower's end, as it holds the stub whole,
        // where unexported the two are shorter, as short as their metal and
        // their grid steps allow. The pin is the run as drawn, one
        // rectangle.
        let split = |exported: bool| {
            let mut m = child("gf180mcuD", 0, false);
            let g = graph(&mut m);
            g.nodes.push(junction("j", "m2", false));
            g.segments = vec![
                segment("upper", "m2", "p", "j", DOWN, 0, false),
                segment("lower", "m2", "j", "edge", DOWN, 0, false),
            ];
            if exported {
                g.exports.push(graph::Export {
                    net: "x".into(),
                    segment: "upper".into(),
                    parts: vec!["lower".into()],
                    ..Default::default()
                });
            }
            m
        };
        let length = |b: (i64, i64, i64, i64)| b.3 - b.1;
        // The run's m2 as drawn, one shape of its pieces' owner, which
        // the drawing names by one of them.
        let run = |d: &lowering::Drawn| {
            let boxes: Vec<(i64, i64, i64, i64)> = d
                .shapes
                .iter()
                .filter(|s| ["upper", "lower"].contains(&s.owner.as_str()) && s.shape.layer == "m2")
                .map(|s| {
                    let r = &s.shape.rect;
                    (r.x0, r.y0, r.x1, r.y1)
                })
                .collect();
            assert!(!boxes.is_empty(), "the run's m2");
            boxes.iter().fold(boxes[0], |a, b| {
                (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3))
            })
        };
        let free = run(&drawn(&split(false)));
        assert!(length(free) < 380, "{free:?}");
        let d = drawn(&split(true));
        let held = run(&d);
        assert_eq!(held, stub(&drawn(&child("gf180mcuD", 0, true))));
        assert_eq!(length(held), 380);
        let pins: Vec<(i64, i64, i64, i64)> = d
            .pins
            .iter()
            .filter(|p| p.net == "x")
            .map(|p| {
                let r = &p.shape.rect;
                (r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        assert_eq!(pins, vec![held]);
    }

    #[test]
    fn every_pass_states_the_pin_pieces_length() {
        // Each pass's assembly holds the row, in the differences that its
        // discovery and its solve read: the single-cut pass's and the
        // decide pass's, which draws, as nothing is open. Of the stub, its
        // edge 100 nm below p's point, the pad's 380 nm less its own 280;
        // of the rail's pin, c's end at most -45 nm, the rail's right end,
        // 285, less the pad's 380, less half c's width, 140.
        use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind;
        for (m, row) in [
            (child("gf180mcuD", 0, true), ("edge.y", "p.y", 100)),
            (rail_child(true), ("w.x", "$zero", -45)),
        ] {
            let mut events: Vec<trace::Event> = Vec::new();
            let found = first(&request(&m), Limits::DEFAULT, &mut events);
            assert!(matches!(found, Ok(Lowered::Drawn(_))), "{found:?}");
            let rows: Vec<Vec<(String, String, i64)>> = events
                .iter()
                .filter_map(|e| match &e.kind {
                    Some(Kind::Assembled(a)) => Some(
                        a.constraints
                            .differences
                            .iter()
                            .filter(|d| d.reason.starts_with("pin of x"))
                            .map(|d| (d.before.clone(), d.after.clone(), d.distance))
                            .collect(),
                    ),
                    _ => None,
                })
                .collect();
            let row = vec![(row.0.to_string(), row.1.to_string(), row.2)];
            assert_eq!(rows, vec![row.clone(), row]);
        }
    }

    /// A parent on gf180mcuD that lands on `at`, a child's m2 pin as
    /// placed, by a via vc from m3 at it, from which an m3 wire runs up to
    /// the parent's top edge.
    fn parent(at: (i64, i64, i64, i64)) -> lowering::Request {
        let mut m = child("gf180mcuD", 0, false);
        let metal = shape("m2", "x", rect(at.0, at.1, at.2, at.3));
        m.pins = vec![request_pin("c", metal.clone())];
        let placed = m.placed.get_or_insert_default();
        placed.shapes = vec![metal];
        placed.extent = buffa::MessageField::some(rect(at.0, at.1, at.2, at.3));
        let g = graph(&mut m);
        g.nodes = vec![
            pin("c", "c", NativeArea::OFF),
            via("vc", "m2", "m3", Some("c"), None),
            boundary("top", "m3", Side::TOP),
        ];
        g.segments = vec![segment("up", "m3", "vc", "top", UP, 0, false)];
        m
    }

    #[test]
    fn a_parent_lands_on_the_lengthened_pin_and_not_on_the_short_one() {
        // The child's pin, held 380 nm long, holds the parent's via2 pad
        // on m2 along it, 280 by 380 nm, turned a quarter from m2's way
        // (`fits_pin`); the stub that the child draws without the rule,
        // 285 nm long, holds it neither way, and the parent's lowering
        // refuses the landing: the pad's rows within the pin's window
        // contradict.
        let held = stub(&drawn(&child("gf180mcuD", 0, true)));
        let d = drawn(&parent(held));
        let pad = box_of(&d, "vc", "m2");
        assert_eq!((pad.2 - pad.0, pad.3 - pad.1), (280, 380));
        assert!(pad.0 >= held.0 && pad.1 >= held.1 && pad.2 <= held.2 && pad.3 <= held.3);
        let short = stub(&drawn(&child("gf180mcuD", 0, false)));
        let found = first_of(&parent(short));
        let Err(Stopped::Failed(f)) = found else {
            panic!("a conflict: {found:?}")
        };
        assert!(matches!(*f, Failure::Constraint(_)), "{f:?}");
    }

    /// The drawing request of `first`, its decision the point of
    /// `decided`'s draw pass, on its own rows, or where it has none on a
    /// row above the cells that no edge reads, as a drawing request carries
    /// native rows.
    fn drawn_at(
        first: &lowering::Request,
        decided: &lowering::Request,
    ) -> Result<Lowered, Stopped> {
        let rowed = |m: &lowering::Request| {
            let mut m = m.clone();
            let rows = &mut m
                .placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default()
                .rows;
            if rows.is_empty() {
                rows.push(placed::Row {
                    name: "base".into(),
                    envelope: buffa::MessageField::some(rect(-2000, 1000, 2000, 2000)),
                    ..Default::default()
                });
            }
            m
        };
        let message = |m: lowering::Request| lowering::Drawing {
            native_rows: m.placed.native_rows.clone(),
            shapes: m.placed.shapes.clone(),
            extent: m.placed.extent.clone(),
            decision: buffa::MessageField::some(lowering::Decision {
                clusters: buffa::MessageField::some(lowering::Clusters::default()),
                discovery: buffa::MessageField::some(lowering::Discovery::default()),
                work: buffa::MessageField::some(lowering::Work::default()),
                levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
                bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
                ..Default::default()
            }),
            first: buffa::MessageField::some(m),
            ..Default::default()
        };
        let mut given = pointed(message(rowed(decided)));
        assert!(!given.decision.point.is_empty(), "a decided point");
        given.first = buffa::MessageField::some(rowed(first));
        let asked = messages::drawing_of_message(&given).expect("a drawing request");
        drawing(&asked, Limits::DEFAULT, &mut traces::Untraced)
    }

    #[test]
    fn the_drawing_request_checks_the_decided_point_against_the_pin_pieces_length() {
        // The drawing of the exported child at its own decided point draws
        // its stub 380 nm long, as its first request does; at the point
        // decided without the export, the stub 285 nm long, its check
        // finds the row broken, a fault that names it: the decide pass's
        // model held what the drawing's holds, and the drawing solves
        // nothing to mend it.
        let held = child("gf180mcuD", 0, true);
        let found = drawn_at(&held, &held);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}")
        };
        assert_eq!(stub(&messages::drawn_message(&d)), stub(&drawn(&held)));
        // And the rail's pin, at its own decided point, as its first
        // request draws it.
        let rail = rail_child(true);
        let found = drawn_at(&rail, &rail);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}")
        };
        assert_eq!(only_pin(&messages::drawn_message(&d)), (-95, 0, 285, 280));
        let found = drawn_at(&held, &child("gf180mcuD", 0, false));
        let Err(Stopped::Failed(f)) = found else {
            panic!("a fault: {found:?}")
        };
        let Failure::Refused {
            kind: RefusedKind::Fault,
            text,
        } = *f
        else {
            panic!("a fault: {f:?}")
        };
        assert!(
            text.contains("pin of x, stub: 0.38 um long at least")
                && text.contains(": the decision's point breaks it on the rows as placed, "),
            "{text}"
        );
    }

    /// A child on gf180mcuD whose one tap row's rail, its port x's, is m2,
    /// 285 nm along x by 280 across, from 0 to 285, as commit 0a1bfd2bd
    /// drew it, continued left by c to the cell's left edge, and exported
    /// with c as one pin where `exported`. The rail stands on m2 drawn
    /// before the routing, 400 nm deeper, which holds the run's area, so
    /// that nothing but c's metal, its one grid step of length and the rule
    /// holds the edge, which the objective pulls in.
    fn rail_child(exported: bool) -> lowering::Request {
        let mut m = bare(&["x"]);
        m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        module.ports.push(circuit_rust_proto::ledare::Port {
            name: "x".into(),
            direction: circuit_rust_proto::ledare::port::Direction::INOUT.into(),
            ..Default::default()
        });
        let rail = shape("m2", "x", rect(0, 0, 285, 280));
        let placed = m.placed.get_or_insert_default();
        placed.native_rows = buffa::MessageField::some(placed::Rows {
            rows: vec![placed::Row {
                name: "tap".into(),
                envelope: buffa::MessageField::some(rect(0, 0, 285, 280)),
                rail: buffa::MessageField::some(placed::Contact {
                    name: "tap.rail".into(),
                    shape: buffa::MessageField::some(rail.clone()),
                    region: buffa::MessageField::some(rect(0, 0, 285, 280)),
                    kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        });
        placed
            .shapes
            .push(shape("m2", "x", rect(0, -400, 285, 280)));
        placed.extent = buffa::MessageField::some(rect(0, -400, 285, 280));
        m.pins.push(request_pin("tap.rail", rail));
        let g = graph(&mut m);
        g.nodes = vec![
            pin("r", "tap.rail", NativeArea::REQUIRED),
            boundary("w", "m2", Side::LEFT),
        ];
        g.segments = vec![segment("c", "m2", "r", "w", LEFT, 0, true)];
        if exported {
            g.exports.push(graph::Export {
                net: "x".into(),
                segment: "r".into(),
                parts: vec!["c".into()],
                ..Default::default()
            });
        }
        m
    }

    /// The one pin that `d` draws, its left, bottom, right and top edges.
    fn only_pin(d: &lowering::Drawn) -> (i64, i64, i64, i64) {
        assert_eq!(d.pins.len(), 1, "{:?}", d.pins);
        let r = &d.pins[0].shape.rect;
        (r.x0, r.y0, r.x1, r.y1)
    }

    #[test]
    fn a_rails_pin_and_its_continuation_are_held_a_pad_long_together() {
        // rail_child's rail, 285 by 280 nm on gf180mcuD's m2, holds a via2's
        // pad across, 280 nm, which is 380 nm along. Continued left by c
        // and exported with it, the rail and c are one pin, which the rule
        // holds 380 nm long from c's far edge to the rail's right end: c
        // runs to -95, where its metal and its grid step alone take it to
        // -5, 290 nm in all, as commit 0a1bfd2bd found it. Not
        // exported, c is drawn as short as before, no pin.
        let held = drawn(&rail_child(true));
        assert_eq!(only_pin(&held), (-95, 0, 285, 280));
        assert_eq!(box_of(&held, "c", "m2").0, -95);
        let free = drawn(&rail_child(false));
        assert_eq!(box_of(&free, "c", "m2").0, -5);
        // A parent's via2 lands on the 380 nm pin, its pad on m2 as m2
        // runs, 380 by 280; on the 290 nm one it can't, its pad's rows in
        // the pin's window contradicting.
        let d = drawn(&parent(only_pin(&held)));
        let pad = box_of(&d, "vc", "m2");
        assert_eq!(pad, (-95, 0, 285, 280));
        let found = first_of(&parent((-5, 0, 285, 280)));
        let Err(Stopped::Failed(f)) = found else {
            panic!("a conflict: {found:?}")
        };
        assert!(matches!(*f, Failure::Constraint(_)), "{f:?}");
    }
}

/// A cell's rail pin continued through the passes (decisions/routing.md,
/// "A wire that continues a rail ..."), on the row of cells written by hand
/// (testdata/cells.txtpb): a rail pin as drawn and one turned a quarter,
/// each taken on at its own width to the cell's edge.
mod cell_rails {
    use super::withins::{bare, box_of, drawn};
    use super::*;
    use request_testing::graph::boundary::Side;
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::segment::Direction::LEFT;
    use request_testing::{boundary, pin, request_pin, shape, via, with_cells};
    use statements_rust_proto::ledare::{Statement, TwoCuts, statement, two_cuts};

    #[test]
    fn a_cells_rail_pin_goes_on_at_its_own_width_to_the_cells_edge_turned_or_not() {
        // X1's vss rail pin lies along its cell's bottom, -5000 to -1000
        // by 0 to 340; X2's, turned a quarter, stands upright along its
        // right edge, 4660 to 5000 by 0 to 4000. Each wire marked to
        // continue its rail starts half its width within the rail's end,
        // as wide as the rail is across, 340 nm: X1's from its left end,
        // its metal from -4660 out to the cell's left edge, 0 to 340 up;
        // X2's from its top, 4660 to 5000 across, from 3660 up to the
        // cell's top edge. So each rail and its wire are one rectangle out
        // to the edge, which no shape of the rows passes.
        let mut m = bare(&["vss", "a"]);
        with_cells(&mut m);
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r1", "cells.X1.vss", NativeArea::OFF),
            boundary("w", "m1", Side::LEFT),
            pin("r2", "cells.X2.vss", NativeArea::OFF),
            boundary("top", "m1", Side::TOP),
        ]);
        g.segments.extend([
            segment("c1", "m1", "r1", "w", LEFT, 0, true),
            segment("c2", "m1", "r2", "top", UP, 0, true),
        ]);
        let d = drawn(&m);
        let (x0, y0, x1, y1) = box_of(&d, "c1", "m1");
        assert_eq!((x1, y0, y1), (-4660, 0, 340));
        assert!(x0 <= -5000, "{x0}");
        let (x0, y0, x1, y1) = box_of(&d, "c2", "m1");
        assert_eq!((x0, x1, y0), (4660, 5000, 3660));
        assert!(y1 >= 4000, "{y1}");
    }

    /// `bare`'s request of vss and a, vss a port, with the row of cells,
    /// X1's vss rail pin as r1, and as r3 too where the export names it,
    /// continued left by c1 to the cell's left edge where `continued`, and
    /// exporting `first` with `parts` as one pin of vss.
    fn rail_export(continued: bool, first: &str, parts: &[&str]) -> lowering::Request {
        use circuit_rust_proto::ledare::{Port, port};
        let mut m = bare(&["vss", "a"]);
        with_cells(&mut m);
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        module.ports.push(Port {
            name: "vss".into(),
            direction: buffa::EnumValue::from(port::Direction::INOUT),
            ..Default::default()
        });
        let g = graph(&mut m);
        g.nodes.push(pin("r1", "cells.X1.vss", NativeArea::OFF));
        if first == "r3" || parts.contains(&"r3") {
            g.nodes.push(pin("r3", "cells.X1.vss", NativeArea::OFF));
        }
        if continued {
            g.nodes.push(boundary("w", "m1", Side::LEFT));
            g.segments
                .push(segment("c1", "m1", "r1", "w", LEFT, 0, true));
        }
        g.exports.push(request_testing::graph::Export {
            net: "vss".into(),
            segment: first.into(),
            parts: parts.iter().map(|p| p.to_string()).collect(),
            ..Default::default()
        });
        m
    }

    #[test]
    fn a_cells_rail_pin_and_its_continuation_are_one_pin_whichever_is_named_first() {
        // X1's vss rail pin, -5000 to -1000 by 0 to 340, and c1, which
        // continues it from its left end to the cell's left edge: one pin,
        // their union, from the edge to the rail's right end, 0 to 340,
        // whether the export names c1 and the rail's pin among its parts or
        // the pin and c1, and with r3, a second pin of the rail that no
        // segment meets, among the parts or first, which needs no wire of
        // its own as a pin that an export names first doesn't.
        let mut found = Vec::new();
        for (segment, parts) in [
            ("c1", vec!["r1"]),
            ("r1", vec!["c1"]),
            ("c1", vec!["r1", "r3"]),
            ("r3", vec!["c1", "r1"]),
        ] {
            let d = drawn(&rail_export(true, segment, &parts));
            let pins: Vec<(String, (i64, i64, i64, i64))> = d
                .pins
                .iter()
                .map(|p| {
                    let r = &p.shape.rect;
                    (p.net.clone(), (r.x0, r.y0, r.x1, r.y1))
                })
                .collect();
            let (_, (x0, y0, x1, y1)) = pins[0];
            assert_eq!(pins.len(), 1, "{segment} {parts:?}");
            assert_eq!((y0, x1, y1), (0, -1000, 340), "{segment} {parts:?}");
            assert!(x0 <= -5000, "{x0}");
            found.push(pins);
        }
        assert!(found.windows(2).all(|w| w[0] == w[1]), "{found:?}");
        // Two pins of the rail alone, neither met by a segment, in either
        // order: the rail's metal, which each of them is.
        for (segment, parts) in [("r1", ["r3"]), ("r3", ["r1"])] {
            let d = drawn(&rail_export(false, segment, &parts));
            let r = &d.pins[0].shape.rect;
            assert_eq!(d.pins.len(), 1);
            assert_eq!((r.x0, r.y0, r.x1, r.y1), (-5000, 0, -1000, 340));
        }
    }

    #[test]
    fn a_pin_first_exports_edge_is_held_by_the_decided_point_that_the_drawing_checks() {
        // r1 first and c1 among the parts, vss continued to the cell's left
        // edge, with its boundary node `w` bound at y = 170, the rail's middle
        // (0 to 340): the decide pass holds c1's boundary there, a row of its
        // model as of the draw pass's, and the drawing request draws its point,
        // checked against every row (`Constraints::check`), node by node. Bound
        // at y = 500, off the rail's line, the row conflicts with the rail's,
        // and nothing draws: the export's edge is held, not left to `finish`.
        use lowering::__buffa::oneof::bound_line::Source as BoundSource;
        use lowering::__buffa::oneof::line_term::Kind as TermKind;
        for (at, draws) in [(170, true), (500, false)] {
            let mut m = rail_export(true, "r1", &["c1"]);
            m.placed
                .get_or_insert_default()
                .bound_lines
                .push(lowering::BoundLine {
                    label: "vss_left".into(),
                    axis: buffa::EnumValue::from(lowering::LineAxis::Y),
                    at_nm: at,
                    source: Some(BoundSource::Single(Box::new(lowering::LineTerm {
                        kind: Some(TermKind::Node("w".into())),
                        ..Default::default()
                    }))),
                    ..Default::default()
                });
            match drawn_where_they_stand(m) {
                Ok(Lowered::Drawn(found)) => {
                    assert!(draws, "drawn at y = {at}");
                    let d = messages::drawn_message(&found);
                    assert_eq!(d.decided_points, d.points);
                    let w = d.points.iter().find(|p| p.name == "w").expect("w");
                    assert_eq!(w.y, 170);
                    let r = &d.pins[0].shape.rect;
                    assert_eq!((r.y0, r.y1), (0, 340));
                }
                other => assert!(!draws, "{other:?}"),
            }
        }
    }

    #[test]
    fn a_via_on_an_upright_rail_pin_stands_centred_across_it_in_x() {
        // X2's vss rail pin, turned a quarter, upright, 4660 to 5000 across
        // and 0 to 4000 up. A via L at a pin of it, its two via1 cuts one
        // above the other (stated), joined on m2 right to a pin t of vss,
        // 6000 to 6400 across and 3000 to 3400 up: the rail centres the
        // via across it, in x, at its middle, 4830, as it centres one in y
        // across a rail that lies across; along it, the via stands where
        // its wire to t runs, within t's window, not at the rail's middle,
        // 2000, where a via centred in y would stand and its wire couldn't
        // reach t. Its two cuts, 150 nm square on sky130A, stand on the
        // rail's middle line, one above the other, and its m1 pad within
        // the rail. Its m2 pad and its wire stand over X2 on m2.
        let mut m = bare(&["vss", "a"]);
        with_cells(&mut m);
        m.pins.push(request_pin(
            "t",
            shape("m2", "vss", rect(6000, 3000, 6400, 3400)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r", "cells.X2.vss", NativeArea::OFF),
            pin("t", "t", NativeArea::OFF),
            via("L", "m1", "m2", Some("r"), None),
        ]);
        g.segments
            .push(segment("s", "m2", "L", "t", RIGHT, 0, false));
        m.stated.push(Statement {
            kind: Some(statement::Kind::TwoCuts(Box::new(TwoCuts {
                at: vec!["L".into()],
                along: two_cuts::Axis::Y.into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let d = drawn(&m);
        let (x0, y0, x1, y1) = box_of(&d, "L", "m1");
        assert_eq!(x0 + x1, 2 * 4830, "{x0} {x1}");
        assert!(4660 <= x0 && x1 <= 5000, "{x0} {x1}");
        let middle = (y0 + y1) / 2;
        assert!((3000..=3400).contains(&middle), "{y0} {y1}");
        let cuts: Vec<(i64, i64, i64, i64)> = d
            .shapes
            .iter()
            .filter(|s| s.owner == "L" && s.shape.layer == "via1")
            .map(|s| {
                let r = &s.shape.rect;
                (r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        for &(cx0, cy0, cx1, cy1) in &cuts {
            assert_eq!((cx0, cx1, cy1 - cy0), (4755, 4905, 150), "{cuts:?}");
        }
        assert_ne!(cuts[0].1, cuts[1].1, "{cuts:?}");
    }
}

/// Two pins of different terminals that a bar of their net, drawn before
/// the routing, joins into one piece of merged metal, through the passes:
/// the separation proof takes what stands on each as one conductor
/// (decisions/routing.md, "The lowering fills the gap between two shapes of
/// one net that its proof takes as one conductor, ..."; `proofs::pin_pieces`).
mod one_piece {
    use super::withins::{bare, box_of, drawn};
    use super::*;
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::segment::Direction::{DOWN, LEFT};
    use request_testing::{pin, request_pin, shape};

    /// A request on sky130A of net n, with a row of cells, `cells`, of one
    /// cell, X1, whose two terminals l and r of n on m3, each 400 nm wide
    /// and 600 tall, stand diagonally apart, l at 0 to 400 across and 0 to
    /// 600 up, r at 500 to 900 and 700 to 1300, joined by `bar`, an m3 bar
    /// of n drawn before the routing, where given. A run from l up, `a`,
    /// turns at `ja` right to a pin t far right; one from r down, `b`, turns
    /// at `jb` left to a pin u far left: so the length of each run's second
    /// part takes its first part as near the other's side as its pin lets
    /// it, `a` against l's right edge and `b` against r's left edge, 100 nm
    /// apart across, where m3 asks 0.3 um, beside each other over the height
    /// that both pins and the bar span.
    fn two_terminals(bar: Option<(i64, i64, i64, i64)>) -> lowering::Request {
        let mut m = bare(&["n"]);
        let terminals = [
            ("cells.X1.l", rect(0, 0, 400, 600)),
            ("cells.X1.r", rect(500, 700, 900, 1300)),
        ];
        let mut rows = placed::Rows {
            rows: vec![placed::Row {
                name: "cells".into(),
                envelope: buffa::MessageField::some(rect(-1000, -1000, 2000, 2000)),
                contacts: terminals
                    .iter()
                    .map(|(name, at)| placed::Contact {
                        name: name.to_string(),
                        shape: buffa::MessageField::some(shape("m3", "n", at.clone())),
                        region: buffa::MessageField::some(at.clone()),
                        kind: placed::contact::Kind::TERMINAL.into(),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        for (name, at) in &terminals {
            rows.pins
                .push(request_pin(name, shape("m3", "n", at.clone())));
            rows.objects.push(placed::Object {
                name: format!("native.{name}"),
                rect: buffa::MessageField::some(at.clone()),
                row: "cells".into(),
                role: placed::object::Role::SUPPORT.into(),
                net: "n".into(),
                ..Default::default()
            });
            for anchor in [name.to_string(), format!("native.{name}")] {
                rows.anchors.push(placed::Anchor {
                    name: anchor,
                    row: "cells".into(),
                    ..Default::default()
                });
            }
        }
        if let Some((x0, y0, x1, y1)) = bar {
            let bar = shape("m3", "n", rect(x0, y0, x1, y1));
            rows.owners.push(placed::Owner {
                shape: 0,
                row: "cells".into(),
                ..Default::default()
            });
            rows.shapes.push(bar.clone());
            m.placed.get_or_insert_default().shapes.push(bar);
        }
        m.pins.extend(rows.pins.iter().cloned());
        withins::objects(&mut m).extend(rows.objects.iter().cloned());
        m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(rows);
        m.pins.push(request_pin(
            "t",
            shape("m3", "n", rect(4000, 2300, 4400, 2700)),
        ));
        m.pins.push(request_pin(
            "u",
            shape("m3", "n", rect(-3500, -1700, -3100, -1300)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("pl", "cells.X1.l", NativeArea::OFF),
            pin("pr", "cells.X1.r", NativeArea::OFF),
            pin("t", "t", NativeArea::OFF),
            pin("u", "u", NativeArea::OFF),
            junction("ja", "m3", false),
            junction("jb", "m3", false),
        ]);
        g.segments.extend([
            segment("a", "m3", "pl", "ja", UP, 300, false),
            segment("a2", "m3", "ja", "t", RIGHT, 300, false),
            segment("b", "m3", "pr", "jb", DOWN, 300, false),
            segment("b2", "m3", "jb", "u", LEFT, 300, false),
        ]);
        m
    }

    #[test]
    fn runs_on_two_terminals_that_a_bar_joins_stand_nearer_than_the_space() {
        // With the bar, 0 to 900 across and 550 to 750 up, overlapping both
        // terminals, l and r are one piece: `a` and `b` are one conductor,
        // so neither the completion nor the proof keeps them apart, and
        // they stand 100 nm apart across, `a` 100 to 400 and `b` 500 to 800.
        // Held to one terminal source, as before, the two pins would be of
        // two sources, and the completion would order `a` left of `b` at
        // m3's 0.3 um, standing `a` at 0 to 300 and `b` at 600 to 900.
        let across = |m: &lowering::Request| {
            let d = drawn(m);
            (box_of(&d, "a", "m3").2, box_of(&d, "b", "m3").0)
        };
        assert_eq!(across(&two_terminals(Some((0, 550, 900, 750)))), (400, 500));
        // Without the bar, l and r are two pieces, and so are `a` and `b`:
        // the completion orders `a` left of `b` at m3's space.
        assert_eq!(across(&two_terminals(None)), (300, 600));
    }
}

/// A parent's stated-width wire landing on a row of cells' non-rail terminal
/// pins (vertical column pins, `Kind::Terminal`): draws the full cut array
/// held within each wide pin, falls back cleanly to two cuts on narrow pins or
/// when `layers=` omits the pin's metal, keeps matched resistor terminals out
/// of arrays to preserve their `within` enclosure, and names the pin's size in
/// conflict diagnostics.
mod terminal_pin_arrays {
    use super::withins::{bare, drawn, first_of};
    use super::*;
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::segment::Direction::RIGHT;
    use request_testing::{pin, request_pin, shape, via};

    type PinSpec<'a> = (&'a str, &'a str, (i64, i64, i64, i64), bool);

    fn column_pins_request(
        pins: &[PinSpec<'_>],
        wire_layer: &str,
        width_nm: i64,
        width_layers: &[&str],
    ) -> lowering::Request {
        column_pins_request_with_nets(&["vref"], pins, wire_layer, width_nm, width_layers)
    }

    fn column_pins_request_with_nets(
        nets: &[&str],
        pins: &[PinSpec<'_>],
        wire_layer: &str,
        width_nm: i64,
        width_layers: &[&str],
    ) -> lowering::Request {
        let mut m = bare(nets);
        m.rules = buffa::MessageField::some(request_testing::descriptor("gf180mcuD"));
        let mut rows = placed::Rows {
            rows: vec![placed::Row {
                name: "cells".into(),
                envelope: buffa::MessageField::some(rect(-1000, -1000, 20000, 12000)),
                contacts: pins
                    .iter()
                    .map(|(name, layer, (x0, y0, x1, y1), matched)| placed::Contact {
                        name: (*name).to_string(),
                        shape: buffa::MessageField::some(shape(
                            layer,
                            "vref",
                            rect(*x0, *y0, *x1, *y1),
                        )),
                        region: buffa::MessageField::some(rect(*x0, *y0, *x1, *y1)),
                        kind: placed::contact::Kind::TERMINAL.into(),
                        matched: *matched,
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            }],
            ..Default::default()
        };
        for (name, layer, (x0, y0, x1, y1), _) in pins {
            let r = rect(*x0, *y0, *x1, *y1);
            let s = shape(layer, "vref", r.clone());
            rows.pins.push(request_pin(name, s.clone()));
            rows.objects.push(placed::Object {
                name: format!("native.{name}"),
                rect: buffa::MessageField::some(r),
                row: "cells".into(),
                role: placed::object::Role::SUPPORT.into(),
                net: "vref".into(),
                ..Default::default()
            });
            for anchor in [(*name).to_string(), format!("native.{name}")] {
                rows.anchors.push(placed::Anchor {
                    name: anchor,
                    row: "cells".into(),
                    ..Default::default()
                });
            }
            m.placed.get_or_insert_default().shapes.push(s);
        }
        m.pins.extend(rows.pins.iter().cloned());
        withins::objects(&mut m).extend(rows.objects.iter().cloned());
        m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(rows);

        let g = graph(&mut m);
        for (i, (name, layer, _, _)) in pins.iter().enumerate() {
            let p = format!("p{i}");
            let v = format!("v{i}");
            g.nodes.push(pin(&p, name, NativeArea::OFF));
            g.nodes.push(via(&v, layer, wire_layer, Some(&p), None));
        }
        for i in 0..pins.len().saturating_sub(1) {
            g.segments.push(segment(
                &format!("w{i}"),
                wire_layer,
                &format!("v{i}"),
                &format!("v{}", i + 1),
                RIGHT,
                0,
                false,
            ));
        }
        g.widths.push(request_testing::graph::Width {
            name: "supply".into(),
            nets: vec!["vref".into()],
            nm: width_nm,
            layers: width_layers.iter().map(|l| (*l).to_string()).collect(),
            ..Default::default()
        });
        m
    }

    #[test]
    fn wide_m3_column_pins_draw_4x4_via3_arrays_and_narrow_pin_falls_back_to_two_cuts() {
        // Two wide vertical m3 column pins (2.5 x 10 um and 4.0 x 10 um) plus
        // a narrow 0.28 x 5.0 um m3 pin on the same net under a 2.5 um m4 wire
        // with min_width(["vref"], 2500, layers = ["m3", "m4"]):
        // - each wide pin gets a 4x4 = 16 via3 array whose m3 pad stays within
        //   the pin;
        // - the narrow 0.28 um pin falls back cleanly to 2 via3 cuts;
        // - omitting m3 (layers = ["m4"]) keeps all three landings at 2 cuts.
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 2500, 10000), false),
            ("cells.X1.vref", "m3", (6000, 0, 10000, 10000), false),
            ("cells.X2.vref", "m3", (14000, 2000, 14280, 7000), false),
        ];
        let d = drawn(&column_pins_request(&pins, "m4", 2500, &["m3", "m4"]));
        let cuts_of = |owner: &str| {
            d.shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via3")
                .count()
        };
        assert_eq!(cuts_of("v0"), 16);
        assert_eq!(cuts_of("v1"), 16);
        assert_eq!(cuts_of("v2"), 2);
        // Every m3 pad stays strictly inside its cell pin rectangle.
        for (i, (_, _, (x0, y0, x1, y1), _)) in pins.iter().enumerate() {
            let owner = format!("v{i}");
            let pin_rect = geometry::Rect::new(*x0, *y0, *x1, *y1);
            let pads: Vec<_> = d
                .shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "m3")
                .collect();
            assert!(!pads.is_empty(), "{owner}");
            for pad in pads {
                let r = &pad.shape.rect;
                let pad_rect = geometry::Rect::new(r.x0, r.y0, r.x1, r.y1);
                assert!(
                    pin_rect.contains(&pad_rect),
                    "{owner}: {:?} not inside {:?}",
                    pad_rect,
                    pin_rect
                );
            }
        }
        // Omitting m3 in layers= keeps via3 at 2 cuts on every landing.
        let d_m4_only = drawn(&column_pins_request(&pins, "m4", 2500, &["m4"]));
        for owner in ["v0", "v1", "v2"] {
            let count = d_m4_only
                .shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via3")
                .count();
            assert_eq!(count, 2, "{owner}");
        }
    }

    #[test]
    fn matched_resistor_terminal_does_not_take_widths_array_and_keeps_matched_enclosure() {
        // Two matched m1 resistor heads (1.2 x 1.2 um) under a 1.2 um m2 wire
        // on gf180mcuD: matched terminals stay out of widths::arrays so their
        // via1 cuts keep the 120 nm matched enclosure inside each m1 head via
        // matched_vias's `within` / `within_two` window (2 cuts, not a 2x2
        // array that would lose m1's matched enclosure).
        let pins = [
            ("res.R0.a", "m1", (0, 0, 1200, 1200), true),
            ("res.R1.a", "m1", (4000, 0, 5200, 1200), true),
        ];
        let d = drawn(&column_pins_request(&pins, "m2", 1200, &["m2"]));
        for (i, (_, _, (x0, y0, x1, y1), _)) in pins.iter().enumerate() {
            let owner = format!("v{i}");
            let cuts: Vec<_> = d
                .shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via1")
                .collect();
            assert_eq!(cuts.len(), 2, "{owner}");
            let head = geometry::Rect::new(*x0, *y0, *x1, *y1);
            for cut in cuts {
                let r = &cut.shape.rect;
                let cut_rect = geometry::Rect::new(r.x0, r.y0, r.x1, r.y1);
                let enclosed = cut_rect.grown(120, 120).expect("120 nm enclosure");
                assert!(
                    head.contains(&enclosed),
                    "{owner}: cut {:?} lacks 120 nm matched m1 enclosure in {:?}",
                    cut_rect,
                    head
                );
            }
        }
    }

    #[test]
    fn conflict_on_pin_clamped_array_names_the_pins_dimensions() {
        // Two wide m3 column pins vertically disjoint (X0 at y=0..3000, X1 at
        // y=6000..9000) joined by a single horizontal 2.5 um m4 wire: infeasible
        // because X0's and X1's pin windows cannot share one y. The conflict
        // annotates the pin window with ", in a pin 2.5 by 3 um".
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 2500, 3000), false),
            ("cells.X1.vref", "m3", (6000, 6000, 8500, 9000), false),
        ];
        let m = column_pins_request(&pins, "m4", 2500, &["m3", "m4"]);
        let Err(Stopped::Failed(failure)) = first_of(&m) else {
            panic!("expected conflict");
        };
        let Failure::Constraint(failure) = failure.as_ref() else {
            panic!("expected constraint failure: {failure:?}");
        };
        let conflict = failure.conflict.as_ref().expect("a conflict");
        let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
        assert!(
            reasons.iter().any(|r| r.contains(", in a pin 2.5 by 3 um")),
            "expected pin size in conflict:\n{reasons:?}"
        );
    }

    #[test]
    fn adjacent_wide_column_pins_keep_array_space_between_arrays() {
        // Two 2.5 x 10 um m3 column pins separated by 280 nm (m3 min space on
        // gf180mcuD): wire length minimization pulls v0 right and v1 left inside
        // their pin windows. Without array_rule their rightmost/leftmost via3
        // cuts would stand 300 nm apart (< V3.2b's 360 nm array space). Because
        // widths::arrays builds both 4x4 arrays before the solve, array_rule
        // holds them at least 360 nm apart while both m3 pads stay inside their
        // pins.
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 2500, 10000), false),
            ("cells.X1.vref", "m3", (2780, 0, 5280, 10000), false),
        ];
        let d = drawn(&column_pins_request(&pins, "m4", 2500, &["m3", "m4"]));
        let max_x0 = d
            .shapes
            .iter()
            .filter(|s| s.owner == "v0" && s.shape.layer == "via3")
            .map(|s| s.shape.rect.x1)
            .max()
            .expect("v0 via3 cuts");
        let min_x1 = d
            .shapes
            .iter()
            .filter(|s| s.owner == "v1" && s.shape.layer == "via3")
            .map(|s| s.shape.rect.x0)
            .min()
            .expect("v1 via3 cuts");
        assert!(
            min_x1 - max_x0 >= 360,
            "expected >= 360 nm array_space between v0 ({max_x0}) and v1 ({min_x1}), got {}",
            min_x1 - max_x0
        );
    }

    #[test]
    fn narrow_sky130_m2_terminal_falls_back_cleanly_without_inset_error() {
        // On sky130A, via2 is 200 nm with m2 side=40 nm, end=85 nm (inset=85,
        // 2*inset=170).
        // - A 140 x 500 nm m2 pin (< 2*inset) must not fail pads_drawable_as
        //   with "leaves nothing"; it reaches the pin-window conflict cleanly.
        let mut narrow = column_pins_request(
            &[
                ("cells.X0.vref", "m2", (0, 0, 140, 500), false),
                ("cells.X1.vref", "m2", (2000, 0, 4000, 4000), false),
            ],
            "m3",
            1500,
            &["m2", "m3"],
        );
        narrow.rules = buffa::MessageField::some(request_testing::descriptor("sky130A"));
        let Err(Stopped::Failed(failure)) = first_of(&narrow) else {
            panic!("expected conflict");
        };
        let Failure::Constraint(failure) = failure.as_ref() else {
            panic!("expected constraint failure, not inset refusal: {failure:?}");
        };
        let conflict = failure.conflict.as_ref().expect("a conflict");
        let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
        assert!(
            reasons
                .iter()
                .any(|r| r.contains("native m2 pin window") && r.contains("wider than the window")),
            "expected pin window conflict:\n{reasons:?}"
        );

        // - A 280 x 800 nm m2 pin (holds a 2-cut via2 along y, 280 x 770, but
        //   280 - 2*85 = 110 < 200 so fits_two is false) falls back cleanly to
        //   2 cuts while the neighboring 2 x 4 um pin gets its full via2 array.
        let mut mixed = column_pins_request(
            &[
                ("cells.X0.vref", "m2", (0, 0, 280, 800), false),
                ("cells.X1.vref", "m2", (2000, 0, 4000, 4000), false),
            ],
            "m3",
            1500,
            &["m2", "m3"],
        );
        mixed.rules = buffa::MessageField::some(request_testing::descriptor("sky130A"));
        let d = drawn(&mixed);
        let cuts_of = |owner: &str| {
            d.shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via2")
                .count()
        };
        assert_eq!(cuts_of("v0"), 2);
        assert!(cuts_of("v1") >= 9, "got {}", cuts_of("v1"));
    }

    #[test]
    fn mixed_3x4_and_1x4_terminal_pin_arrays_keep_past_reach_without_fault() {
        // Two 10 um-tall m3 column pins on gf180mcuD of widths 1420 and 380 nm,
        // separated by 280 nm under a 2000 nm m4 wire, draw 3x4 (12 cuts) and
        // 1x4 (4 cuts) via3 arrays. Both must enter array_rule block discovery
        // so the solver pushes them apart to >= 405 nm (reach + grid) instead
        // of triggering the post-solve cluster fault.
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 1420, 10000), false),
            ("cells.X1.vref", "m3", (1700, 0, 2080, 10000), false),
        ];
        let d = drawn(&column_pins_request(&pins, "m4", 2000, &["m3", "m4"]));
        let cuts = |owner: &str| {
            d.shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via3")
                .collect::<Vec<_>>()
        };
        let v0 = cuts("v0");
        let v1 = cuts("v1");
        assert_eq!(v0.len(), 12, "expected 3x4 via3 array on 1420 nm pin");
        assert_eq!(v1.len(), 4, "expected 1x4 via3 array on 380 nm pin");
        let max_x0 = v0.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_x1 = v1.iter().map(|s| s.shape.rect.x0).min().unwrap();
        assert!(
            min_x1 - max_x0 >= 405,
            "expected >= 405 nm past-reach separation between 3x4 ({max_x0}) and 1x4 ({min_x1}), \
             got {}",
            min_x1 - max_x0
        );
    }

    #[test]
    fn mixed_3x4_1x3_and_single_cut_terminal_pins_discover_16_cut_cluster_without_fault() {
        // Three gf180mcuD m3 terminal pins connected consecutively by 2000 nm
        // m4 segments: 3x4 (12 cuts) + 1x3 (3 cuts) + 1x1 (1 cut) = 16 cuts.
        // Component near-completion discovery must hold both adjacent pairs
        // past reach (>= 405 nm) before the solve instead of drawing 16 cuts
        // under reach and tripping the post-solve cluster FAULT.
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 1420, 10000), false),
            ("cells.X1.vref", "m3", (1700, 4290, 2080, 5710), false),
            ("cells.X2.vref", "m3", (2360, 4810, 2740, 5190), false),
        ];
        let d = drawn(&column_pins_request(&pins, "m4", 2000, &["m3", "m4"]));
        let cuts = |owner: &str| {
            d.shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via3")
                .collect::<Vec<_>>()
        };
        let (v0, v1, v2) = (cuts("v0"), cuts("v1"), cuts("v2"));
        assert_eq!(v0.len(), 12, "expected 3x4 via3 array");
        assert_eq!(v1.len(), 3, "expected 1x3 via3 array");
        assert_eq!(v2.len(), 1, "expected 1x1 single cut");
        let max_x0 = v0.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_x1 = v1.iter().map(|s| s.shape.rect.x0).min().unwrap();
        let max_x1 = v1.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_x2 = v2.iter().map(|s| s.shape.rect.x0).min().unwrap();
        assert!(
            min_x1 - max_x0 >= 405 && min_x2 - max_x1 >= 405,
            "expected >= 405 nm gaps, got {} and {}",
            min_x1 - max_x0,
            min_x2 - max_x1
        );
    }

    #[test]
    fn mixed_3x4_single_cut_and_1x3_bridge_keeps_past_reach_without_fault() {
        // Reordered pins producing `3x4 + 1x1 + 1x3` = 16 cuts: the 1x1 via
        // bridges two separate multi-cut components (12 and 3 cuts) that
        // neither alone reach the 16-cut threshold. Bridge discovery must hold
        // both adjacent pairs past reach (>= 405 nm) without a post-solve FAULT.
        let pins = [
            ("cells.X0.vref", "m3", (0, 0, 1420, 10000), false),
            ("cells.X1.vref", "m3", (1700, 4810, 2080, 5190), false),
            ("cells.X2.vref", "m3", (2360, 4290, 2740, 5710), false),
        ];
        let d = drawn(&column_pins_request(&pins, "m4", 2000, &["m3", "m4"]));
        let cuts = |owner: &str| {
            d.shapes
                .iter()
                .filter(|s| s.owner == owner && s.shape.layer == "via3")
                .collect::<Vec<_>>()
        };
        let (v0, v1, v2) = (cuts("v0"), cuts("v1"), cuts("v2"));
        assert_eq!(v0.len(), 12, "expected 3x4 via3 array");
        assert_eq!(v1.len(), 1, "expected 1x1 bridge cut");
        assert_eq!(v2.len(), 3, "expected 1x3 via3 array");
        let max_x0 = v0.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_x1 = v1.iter().map(|s| s.shape.rect.x0).min().unwrap();
        let max_x1 = v1.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_x2 = v2.iter().map(|s| s.shape.rect.x0).min().unwrap();
        let max_y1 = v1.iter().map(|s| s.shape.rect.y1).max().unwrap();
        let min_y1 = v1.iter().map(|s| s.shape.rect.y0).min().unwrap();
        let max_y0 = v0.iter().map(|s| s.shape.rect.y1).max().unwrap();
        let min_y0 = v0.iter().map(|s| s.shape.rect.y0).min().unwrap();
        let max_y2 = v2.iter().map(|s| s.shape.rect.y1).max().unwrap();
        let min_y2 = v2.iter().map(|s| s.shape.rect.y0).min().unwrap();
        let sep01 = (min_x1 - max_x0).max(min_y1 - max_y0).max(min_y0 - max_y1);
        let sep12 = (min_x2 - max_x1).max(min_y2 - max_y1).max(min_y1 - max_y2);
        assert!(
            sep01 >= 405 && sep12 >= 405,
            "expected >= 405 nm separation across bridge, got {sep01} and {sep12}"
        );
    }

    #[test]
    fn non_square_3x5_terminal_pin_array_keeps_past_reach_from_single_cut_via() {
        // A 1420 x 10000 nm m3 pin under a 2600 nm m4 wire draws a 3x5 (15-cut)
        // via3 array. A nearby single-cut via3 on an unsized signal net can
        // complete a 16-cut cluster meeting array_extent_nm on both axes, so
        // Rule 1 (`is_array`) must hold them >= 405 nm apart without faulting.
        let mut m = column_pins_request_with_nets(
            &["vref", "sig"],
            &[
                ("cells.X0.vref", "m3", (0, 0, 1420, 10000), false),
                ("cells.X1.vref", "m3", (6000, 0, 7420, 10000), false),
            ],
            "m4",
            2600,
            &["m3", "m4"],
        );
        // Add an unsized signal net `sig` with a 380 x 10000 nm m3 pin 280 nm
        // to the right of X0 (`1700..2080`), kept single-cut.
        let sig_rect = rect(1700, 0, 2080, 10000);
        let sig_shape = shape("m3", "sig", sig_rect.clone());
        let sig_pin = request_pin("cells.S0.sig", sig_shape.clone());
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .as_option_mut()
            .expect("native rows");
        rows.rows[0].contacts.push(placed::Contact {
            name: "cells.S0.sig".into(),
            shape: buffa::MessageField::some(sig_shape.clone()),
            region: buffa::MessageField::some(sig_rect.clone()),
            kind: placed::contact::Kind::TERMINAL.into(),
            matched: false,
            ..Default::default()
        });
        rows.pins.push(sig_pin.clone());
        rows.objects.push(placed::Object {
            name: "native.cells.S0.sig".into(),
            rect: buffa::MessageField::some(sig_rect),
            row: "cells".into(),
            role: placed::object::Role::SUPPORT.into(),
            net: "sig".into(),
            ..Default::default()
        });
        for anchor in [
            "cells.S0.sig".to_string(),
            "native.cells.S0.sig".to_string(),
        ] {
            rows.anchors.push(placed::Anchor {
                name: anchor,
                row: "cells".into(),
                ..Default::default()
            });
        }
        m.placed.get_or_insert_default().shapes.push(sig_shape);
        m.pins.push(sig_pin);
        withins::objects(&mut m).push(placed::Object {
            name: "native.cells.S0.sig".into(),
            rect: buffa::MessageField::some(rect(1700, 0, 2080, 10000)),
            row: "cells".into(),
            role: placed::object::Role::SUPPORT.into(),
            net: "sig".into(),
            ..Default::default()
        });
        let g = graph(&mut m);
        g.nodes.push(pin("ps", "cells.S0.sig", NativeArea::OFF));
        g.nodes.push(via("vs", "m3", "m4", Some("ps"), None));
        let mut single = statements_rust_proto::ledare::Statement {
            kind: Some(
                statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(
                    Box::default(),
                ),
            ),
            ..Default::default()
        };
        if let Some(statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(s)) =
            &mut single.kind
        {
            s.nets.push("sig".into());
            s.why = Some("test".into());
        }
        m.stated.push(single);

        let d = drawn(&m);
        let v0: Vec<_> = d
            .shapes
            .iter()
            .filter(|s| s.owner == "v0" && s.shape.layer == "via3")
            .collect();
        let vs: Vec<_> = d
            .shapes
            .iter()
            .filter(|s| s.owner == "vs" && s.shape.layer == "via3")
            .collect();
        assert_eq!(v0.len(), 15, "expected 3x5 via3 array");
        assert_eq!(vs.len(), 1, "expected single-cut via3");
        let max_x0 = v0.iter().map(|s| s.shape.rect.x1).max().unwrap();
        let min_xs = vs.iter().map(|s| s.shape.rect.x0).min().unwrap();
        let max_y0 = v0.iter().map(|s| s.shape.rect.y1).max().unwrap();
        let min_y0 = v0.iter().map(|s| s.shape.rect.y0).min().unwrap();
        let min_ys = vs.iter().map(|s| s.shape.rect.y0).min().unwrap();
        let max_ys = vs.iter().map(|s| s.shape.rect.y1).max().unwrap();
        let gap_x = min_xs - max_x0;
        let gap_y = (min_ys - max_y0).max(min_y0 - max_ys);
        assert!(
            gap_x.max(gap_y) >= 405,
            "expected >= 405 nm separation between 3x5 and 1-cut via, got dx={gap_x}, dy={gap_y}"
        );
    }
}

/// What a drawing reports of its objective's levels and of its passes'
/// CP-SAT work, on small requests whose rows don't move, each level
/// derived from the geometry or from the definition that it reports
/// (decisions/routing.md, "The lowering's objective is
/// lexicographic: ..."), and the work held to the native calls that the
/// trace writes.
mod reports {
    use super::*;
    use request_testing::graph;
    use request_testing::{boundary, descriptor, shape};
    use results::{
        Candidates, FrameGapTaken, Gap, GapTaken, Objective, OrderTaken, PassWork, RoomMode,
        RoomTaken, RoomVia, Way,
    };
    use shapes::Edge;
    use statements::{Ordered, Relation};
    use statements_rust_proto::ledare::{Statement, statement};
    use trace_rust_proto::ledare::routing::__buffa::oneof::event::Kind as EventKind;
    use work::{Call as NativeCall, Spent};

    /// What the first request `m` drew, and its events.
    fn drawn_with(m: &lowering::Request) -> (Drawn, Vec<trace::Event>) {
        let mut events = Vec::new();
        let found = first(&request(m), Limits::DEFAULT, &mut events);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}");
        };
        (*d, events)
    }

    fn x_of(d: &Drawn, node: &str) -> i64 {
        d.points
            .iter()
            .find(|(n, _, _)| n == node)
            .map(|(_, x, _)| *x)
            .expect("the node's point")
    }

    fn way_of(d: &Drawn, via: &str) -> Way {
        *d.choices.ways().get(via).expect("the via's way")
    }

    /// program_wiring's wire, each pin's window 320 nm square: room for
    /// one cut's m1 pad, 260 by 320 nm on sky130A, and for neither room of
    /// two (580 nm wide along x, 640 tall along y), which the windows rule
    /// out before the solve.
    fn narrow() -> lowering::Request {
        let mut m = program_wiring::wire();
        for (pin, x) in m.pins.iter_mut().zip([-1000, 1000]) {
            pin.shape =
                buffa::MessageField::some(shape("m1", "x", rect(x - 160, -160, x + 160, 160)));
        }
        m
    }

    /// program_wiring's wire with two more wires on m2, from vq to the
    /// cell's right edge and from its left edge to vp.
    fn edges() -> lowering::Request {
        let mut m = program_wiring::wire();
        let g = graph(&mut m);
        g.nodes.extend([
            boundary("east", "m2", graph::boundary::Side::RIGHT),
            boundary("west", "m2", graph::boundary::Side::LEFT),
        ]);
        g.segments.extend([
            segment("out", "m2", "vq", "east", RIGHT, 0, false),
            segment("in", "m2", "west", "vp", RIGHT, 0, false),
        ]);
        m
    }

    /// The withins' frames, their gap pinned where they stand, 900 nm from
    /// the left frame's envelope, 0 to 100, to the right's, 1000 to 2000:
    /// the decide pass leaves them there, so the first request draws.
    fn pinned_frames() -> lowering::Request {
        let mut m = withins::frames();
        native(&mut m).frame_gaps = vec![gap(900, false)];
        m
    }

    /// `m` with `vias` keeping one cut, which the block accepts.
    fn single_cuts(mut m: lowering::Request, vias: &[&str]) -> lowering::Request {
        let mut single = Statement {
            kind: Some(statement::Kind::SingleCuts(Box::default())),
            ..Default::default()
        };
        if let Some(statement::Kind::SingleCuts(s)) = &mut single.kind {
            s.nets = vec!["x".into()];
            s.at = vias.iter().map(|v| v.to_string()).collect();
            s.why = Some("the block keeps one cut there".into());
        }
        m.stated.push(single);
        m
    }

    #[test]
    fn a_drawings_wire_length_is_its_wires_length_where_it_drew_them() {
        // The wire on sky130A: each via's room two cuts along y, its m1 pad
        // 150 + 2 * 55 = 260 nm wide, where two along x make it 580, so
        // the decide pass's wire length, 1460 nm at its optimum, each via
        // at its window's inner edge, takes y for both; the choices other
        // than their preferred, two along x, the wire's axis, come after
        // it.
        let (d, _) = drawn_with(&program_wiring::wire());
        assert_eq!((way_of(&d, "vp"), way_of(&d, "vq")), (Way::Y, Way::Y));
        // The draw pass's problem holds differences alone, no sum and no
        // boundary's extent, which its solve takes at the wire length's
        // least exactly (`Constraints::solve`): vp with its m1 pad's right
        // edge at its window's, -600 - 130 = -730, and vq with its left at
        // 600, 600 + 130 = 730, each nearest the other, where the
        // differences' least point stands vp at -1400 + 130 = -1270. The
        // report is of what it drew: the one wire's length along x, 1460
        // nm, its two ends' distance, the decide pass's optimum, and not in
        // the grid's units (292), nor the 2000 nm of the least point.
        assert_eq!((x_of(&d, "vp"), x_of(&d, "vq")), (-730, 730));
        assert_eq!(
            d.objective,
            Objective {
                // Two cuts at each via.
                connections_by_one_cut: 0,
                // sky130A asks for no end pads at its vias' cuts, so no
                // line: no room counts.
                line_ends: 0,
                // The box: the two vias' pads, around them at -730 and
                // 730, two cuts along y each.
                box_height: Some(640),
                box_width: Some(1780),
                wire_length: 1460,
                // No boundary.
                bounded_edges: 0,
                // Each via its own choice, no correspondence pairing them,
                // each's wire along x, each at two cuts along y.
                choices_not_preferred: 2,
                rows_between: Vec::new(),
            }
        );
    }

    #[test]
    fn the_connections_by_one_cut_leave_out_the_vias_that_a_statement_names() {
        // The narrow windows hold one cut's pad alone: each via keeps one
        // cut, a connection by one cut each, 2; and neither is two cuts
        // along x, the axis of its wire, 2 not preferred.
        let (d, _) = drawn_with(&narrow());
        assert_eq!((way_of(&d, "vp"), way_of(&d, "vq")), (Way::One, Way::One));
        assert_eq!(
            (
                d.objective.connections_by_one_cut,
                d.objective.choices_not_preferred
            ),
            (2, 2)
        );
        // vp's one cut stated: its connection is the block's, which the
        // definition doesn't count, 1, vq's, where a report of every one
        // cut would give 2 and one of none 0. Its room is still the IR's
        // choice, of the group that vp forms without the statement, whose
        // wire runs along x, which its one cut isn't: 2 not preferred, as
        // unstated (`via_choices::free_axis`), where a report of the
        // unstated choices alone would give 1.
        let (d, _) = drawn_with(&single_cuts(narrow(), &["vp"]));
        assert_eq!((way_of(&d, "vp"), way_of(&d, "vq")), (Way::One, Way::One));
        assert_eq!(
            (
                d.objective.connections_by_one_cut,
                d.objective.choices_not_preferred
            ),
            (1, 2)
        );
    }

    #[test]
    fn the_bounded_edges_reach_is_each_edge_signed_outward() {
        // The wire with wires on to the cell's right and left edges, whose
        // extent makes the solve the metric's, so the wire between the vias
        // is as short as their windows let it: each via at its window's
        // inner edge, vp at -730 and vq at 730, at two cuts along y. The
        // right edge stands at vq's m2 pad's, 150 + 2 * 85 = 320 nm wide,
        // 730 + 160 = 890, the end of the wire to it, and the left at -890.
        let (d, _) = drawn_with(&edges());
        assert_eq!((x_of(&d, "vp"), x_of(&d, "vq")), (-730, 730));
        let edge = |segment: &str| {
            d.to_edges
                .iter()
                .find(|(s, _, _)| s == segment)
                .map(|(_, side, s)| (*side, s.rect))
                .expect("a wire to the edge")
        };
        let (right, east) = edge("out");
        let (left, west) = edge("in");
        assert_eq!(
            (right, east.x1, left, west.x0),
            (Edge::Right, 890, Edge::Left, -890)
        );
        // The bounded edges: the right's coordinate as it is, the left's
        // negated, 890 + 890 = 1780 (one sign wrong gives 0). The wire
        // length: the wire between the vias, 1460, and each edge so
        // signed, as the wires to them are as long as the edges make them,
        // 1460 + 1780 = 3240.
        assert_eq!(
            (d.objective.bounded_edges, d.objective.wire_length),
            (1780, 3240)
        );
        // The right edge alone, the pins' windows 3000 nm further left, p's
        // from -4400 to -3600 and q's from -2400 to -1600: vp at its
        // window's inner edge, -3600 - 130 = -3730, vq at -2400 + 130 =
        // -2270, and the right edge at vq's pad's, -2270 + 160 = -2110, its
        // coordinate as it is: a reach below 0, which no sum of magnitudes
        // gives, and a wire length of 1460 - 2110 = -650.
        let mut m = program_wiring::wire();
        for pin in &mut m.pins {
            let window = pin
                .shape
                .get_or_insert_default()
                .rect
                .get_or_insert_default();
            window.x0 -= 3000;
            window.x1 -= 3000;
        }
        let g = graph(&mut m);
        g.nodes
            .push(boundary("east", "m2", graph::boundary::Side::RIGHT));
        g.segments
            .push(segment("out", "m2", "vq", "east", RIGHT, 0, false));
        let (d, _) = drawn_with(&m);
        assert_eq!((x_of(&d, "vp"), x_of(&d, "vq")), (-3730, -2270));
        assert_eq!(
            (d.objective.bounded_edges, d.objective.wire_length),
            (-2110, -650)
        );
    }

    #[test]
    fn the_box_is_the_decide_passs_where_it_draws() {
        // The frames pinned where they stand, which the first request
        // draws: the cell's box from the column's bottom at p, -1000, to
        // its top at q, 1240, and from the left frame's left edge, 0, to
        // the right frame's right edge, 2000, the column between them.
        let (d, _) = drawn_with(&pinned_frames());
        assert_eq!(
            (d.objective.box_height, d.objective.box_width),
            (Some(2240), Some(2000))
        );
        // A drawing request draws the decided point's box, checked against
        // the box's rows on the rows as placed again, as every coordinate
        // is: a wire up from its pin to the cell's top edge, beside an upper
        // row that the caller placed again 500 nm higher, as its decision
        // says. The box that it reports is the decided one, which holds
        // what it drew; a box coordinate that one of its rows breaks, and a
        // decided box that what is drawn before the routing, placed again,
        // reaches past, are each the lowering's fault, which names the
        // box's row, where a drawing that took the box from its decision
        // unchecked would report a box that holds nothing.
        let mut m = program_wiring::wire();
        m.pins.truncate(1);
        m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
        let g = graph(&mut m);
        g.nodes.truncate(1);
        g.nodes
            .push(boundary("edge", "m1", graph::boundary::Side::TOP));
        g.segments = vec![segment("wire", "m1", "p", "edge", UP, 0, false)];
        let rows = native(&mut m);
        rows.rows.push(placed::Row {
            name: "upper".into(),
            envelope: buffa::MessageField::some(rect(2000, 2000, 3000, 2100)),
            ..Default::default()
        });
        // The gap to the base row that `replay` places below it, free.
        rows.least.push(0);
        rows.stated.push(gap(0, true));
        let mut given = program_wiring::replay(&m);
        let again = given.native_rows.get_or_insert_default();
        again.rows[0].offset = 500;
        again.rows[0].envelope = buffa::MessageField::some(rect(2000, 2500, 3000, 2600));
        given
            .decision
            .get_or_insert_default()
            .row_offsets
            .push(lowering::RowOffset {
                row: "upper".into(),
                offset: 500,
                ..Default::default()
            });
        let given = pointed(given);
        let drawn_of = |given: &lowering::Drawing| {
            let request = messages::drawing_of_message(given).expect("a drawing request");
            drawing(&request, Limits::DEFAULT, &mut Vec::new())
        };
        let at = |given: &lowering::Drawing, variable: &str| {
            given
                .decision
                .as_option()
                .expect("a decision")
                .point
                .iter()
                .find(|c| c.variable == variable)
                .unwrap_or_else(|| panic!("the decided point's {variable}"))
                .value
        };
        let [left, bottom, right, top] =
            ["$box.left", "$box.bottom", "$box.right", "$box.top"].map(|v| at(&given, v));
        let Ok(Lowered::Drawn(d)) = drawn_of(&given) else {
            panic!("a drawing");
        };
        assert_eq!(
            (d.objective.box_height, d.objective.box_width),
            (Some(top - bottom), Some(right - left))
        );
        // The box reaches the upper row as placed again, 2600 nm high.
        assert!(top >= 2600, "{top}");
        // Its right edge a grid step in: the row of the shapes drawn
        // before, which the upper row's right edge, 3000, reaches, breaks.
        let mut nearer = given.clone();
        for c in &mut nearer.decision.get_or_insert_default().point {
            if c.variable == "$box.right" {
                c.value -= 5;
            }
        }
        let (said, _) = outcome(drawn_of(&nearer));
        assert!(said.starts_with("refused FAULT: "), "{said}");
        assert!(
            said.contains("within the cell's box's right edge"),
            "{said}"
        );
        assert!(said.contains("the decision's point breaks it"), "{said}");
        // What is drawn before the routing, placed again, reaching 1 um
        // past the decided box's right edge, where nothing was drawn, and
        // no higher than the cell's top edge stands, 500 nm, which the
        // wire's boundary holds: the box's row of the shapes drawn before
        // breaks.
        let mut wider = given.clone();
        wider.extent = buffa::MessageField::some(rect(left, bottom, right + 1000, 500));
        let (said, _) = outcome(drawn_of(&wider));
        assert!(said.starts_with("refused FAULT: "), "{said}");
        assert!(
            said.contains("shapes drawn before within the cell's box's right edge"),
            "{said}"
        );
    }

    /// `m` with `vias`' rooms stated two cuts along `along`.
    fn two_cuts(
        mut m: lowering::Request,
        vias: &[&str],
        along: statements_rust_proto::ledare::two_cuts::Axis,
    ) -> lowering::Request {
        m.stated.push(Statement {
            kind: Some(statement::Kind::TwoCuts(Box::new(
                statements_rust_proto::ledare::TwoCuts {
                    at: vias.iter().map(|v| v.to_string()).collect(),
                    along: along.into(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        m
    }

    /// `m` with each room that `d`, its drawing, took stated as it took it:
    /// two cuts along x or y, or one cut (`single_cuts`), each via its own
    /// group, as no correspondence pairs these requests' vias.
    fn pinned(m: &lowering::Request, d: &Drawn) -> lowering::Request {
        use statements_rust_proto::ledare::two_cuts::Axis;
        let ways = d.choices.ways();
        let at = |way: Way| -> Vec<&str> {
            ways.iter()
                .filter(|(_, w)| **w == way)
                .map(|(v, _)| *v)
                .collect()
        };
        let mut m = m.clone();
        for (way, along) in [(Way::X, Axis::X), (Way::Y, Axis::Y)] {
            if !at(way).is_empty() {
                m = two_cuts(m, &at(way), along);
            }
        }
        if !at(Way::One).is_empty() {
            m = single_cuts(m, &at(Way::One));
        }
        m
    }

    #[test]
    fn a_drawing_pinned_at_its_rooms_reports_the_same_levels() {
        // Each room stated as the solve took it draws the same cell, and
        // reports the same levels: a room that a statement gives is still
        // the IR's choice, its wires' axis and its line the same, which the
        // definition counts its room against; but the connections by one
        // cut at the vias that a statement of single cuts names, which the
        // block then accepts, by definition.
        let wire_on = |pdk: &str| {
            let mut m = program_wiring::wire();
            m.rules = buffa::MessageField::some(descriptor(pdk));
            m
        };
        for (name, m) in [
            // Two cuts along y at both vias, 2 not preferred.
            ("the wire, sky130A", wire_on("sky130A")),
            // Two along x, the line's and the wires', 0 of each.
            ("the wire, gf180mcuD", wire_on("gf180mcuD")),
            ("the wire to both edges", edges()),
            // One cut at each, 2 single and 2 not preferred.
            ("the narrow windows", narrow()),
        ] {
            let (derived, _) = drawn_with(&m);
            let (stated, _) = drawn_with(&pinned(&m, &derived));
            assert_eq!(stated.points, derived.points, "{name}");
            assert_eq!(stated.shapes, derived.shapes, "{name}");
            let ones = derived
                .choices
                .ways()
                .values()
                .filter(|w| **w == Way::One)
                .count();
            assert_eq!(
                stated.objective,
                Objective {
                    // Each via at one cut has one cut layer, via1, the
                    // connection between the pin's m1 and the wire's m2.
                    connections_by_one_cut: derived.objective.connections_by_one_cut
                        - i64::try_from(ones).expect("a count"),
                    ..derived.objective
                },
                "{name}"
            );
        }
        // The narrow windows' derived levels, so that the pinned ones are
        // seen to keep a count that a statement could have dropped: 2 not
        // preferred, a via at one cut each, both stated.
        let (d, _) = drawn_with(&single_cuts(narrow(), &["vp", "vq"]));
        assert_eq!(
            (
                d.objective.connections_by_one_cut,
                d.objective.choices_not_preferred
            ),
            (0, 2)
        );
        // Rooms stated otherwise than the solve would take them count as
        // they are drawn. On gf180mcuD, each window 1600 nm square, at -2000
        // and 2000: each via's line along x, its square window's, and its
        // wire along x; stated two cuts along y, each via's one cut layer,
        // via1, stands across its line, 2 line ends, and neither room is two
        // along x, 2 not preferred, where the solve, unstated, takes x, 0
        // and 0.
        let mut m = wire_on("gf180mcuD");
        for (pin, x) in m.pins.iter_mut().zip([-2000, 2000]) {
            pin.shape =
                buffa::MessageField::some(shape("m1", "x", rect(x - 800, -800, x + 800, 800)));
        }
        let (free, _) = drawn_with(&m);
        assert_eq!((way_of(&free, "vp"), way_of(&free, "vq")), (Way::X, Way::X));
        assert_eq!(
            (
                free.objective.line_ends,
                free.objective.choices_not_preferred
            ),
            (0, 0)
        );
        let (across, _) = drawn_with(&two_cuts(
            m,
            &["vp", "vq"],
            statements_rust_proto::ledare::two_cuts::Axis::Y,
        ));
        assert_eq!(
            (way_of(&across, "vp"), way_of(&across, "vq")),
            (Way::Y, Way::Y)
        );
        assert_eq!(
            (
                across.objective.line_ends,
                across.objective.choices_not_preferred
            ),
            (2, 2)
        );
    }

    /// The decide pass's optima, by their levels' names, in the grid's
    /// units: of its solve under the levels (`Constraints::decide`), the
    /// last solve that the trace holds with a preference, as a draw pass's
    /// solve (`Constraints::solve`) holds none, each lead that it solved in
    /// turn as `metric::solve_of` takes them, its levels that have terms,
    /// the wire length, the extent and the preference where they have
    /// terms, each the optimum that its native call, the event before it,
    /// gives.
    fn decided_optima(events: &[trace::Event]) -> Vec<(String, i64)> {
        let at = events
            .iter()
            .rposition(|e| {
                matches!(&e.kind, Some(EventKind::Solve(s)) if s.preference.as_option().is_some())
            })
            .expect("the decide pass's solve");
        let Some(EventKind::Solve(solve)) = &events[at].kind else {
            unreachable!("a solve");
        };
        let native = events[..at]
            .iter()
            .rev()
            .find_map(|e| match &e.kind {
                Some(EventKind::Native(n)) => Some(n),
                _ => None,
            })
            .expect("its native call");
        let has_terms = |t: Option<&trace::Terms>| t.is_some_and(|t| !t.terms.is_empty());
        let mut leads: Vec<String> = solve
            .levels
            .iter()
            .filter(|l| !l.terms.is_empty())
            .map(|l| l.name.clone())
            .collect();
        // The lengths' level, a decide pass's objective, which holds the
        // cell's box's terms.
        assert!(
            solve
                .objective
                .iter()
                .any(|t| t.variable.starts_with("$box.")),
            "the lengths' level"
        );
        leads.push("the lengths".into());
        if has_terms(solve.extent.as_option()) {
            leads.push("the cell's extent".into());
        }
        if has_terms(solve.preference.as_option()) {
            leads.push("the preference".into());
        }
        assert_eq!(leads.len(), native.optima.len(), "an optimum of each lead");
        leads
            .into_iter()
            .zip(native.optima.iter().copied())
            .collect()
    }

    #[test]
    fn the_levels_are_the_decide_passs_optima_where_the_rows_dont_move() {
        // Of each request, whose rows the decide pass leaves where they
        // stand, so that the draw pass draws on them its decided point:
        // whether or not its model needs the metric, as a sum or a
        // boundary's extent makes it, its draw pass solves nothing, which
        // its work says. None holds a choice to one option, by a statement
        // or by its windows, which the solve's terms leave out as a
        // constant and the report counts.
        let wire_on = |pdk: &str| {
            let mut m = program_wiring::wire();
            m.rules = buffa::MessageField::some(descriptor(pdk));
            m
        };
        let cases = [
            ("the wire, sky130A", wire_on("sky130A")),
            ("the wire, gf180mcuD", wire_on("gf180mcuD")),
            ("the wire to both edges", edges()),
            ("the frames pinned", pinned_frames()),
        ];
        for (name, m) in cases {
            let (d, events) = drawn_with(&m);
            let optima = decided_optima(&events);
            let level = |lead: &str| {
                optima
                    .iter()
                    .find(|(n, _)| n == lead)
                    .map(|(_, v)| *v)
                    .unwrap_or(0)
            };
            let grid = m.rules.grid_nm;
            let o = d.objective;
            // The levels of the rooms, by one definition (`option_levels`).
            assert_eq!(
                (
                    o.connections_by_one_cut,
                    o.line_ends,
                    o.choices_not_preferred
                ),
                (
                    level("the fewest single cuts"),
                    level("the pads' line ends"),
                    level("the preference")
                ),
                "{name}"
            );
            // No level of the rows' span, which a decide pass reads as the
            // cell's box in its lengths.
            assert!(
                !optima
                    .iter()
                    .any(|(n, _)| n.contains("span") || n.contains("frames'")),
                "{name}"
            );
            // The extent, a boundary's, makes the solve the metric's.
            assert_eq!(o.bounded_edges, level("the cell's extent") * grid, "{name}");
            // The wire length: the decide pass's optimum, whose point the
            // draw pass draws, calling no solver, whether its model would
            // need the metric or, of differences alone, none.
            let draw = d.work.passes.last().expect("the draw pass");
            assert_eq!(draw.pass, Pass::Draw, "{name}");
            assert!(
                !draw.spent.iter().any(|s| s.call == NativeCall::Solve),
                "{name}"
            );
            // The lengths: K times the box's height and width, and the
            // wire length, the decide pass's optimum.
            let (height, width) = (o.box_height.expect("a box"), o.box_width.expect("a box"));
            assert_eq!(
                LENGTHS_K * (height + width) + o.wire_length,
                level("the lengths") * grid,
                "{name}"
            );
        }
        // The wire on sky130A: drawn 1460 nm long, its optimum, each via
        // at its window's inner edge, where the differences' least point
        // gives 2000
        // (`a_drawings_wire_length_is_its_wires_length_where_it_drew_them`).
        let (d, events) = drawn_with(&wire_on("sky130A"));
        let optimum = decided_optima(&events)
            .into_iter()
            .find(|(n, _)| n == "the lengths")
            .map(|(_, v)| v * 5);
        let (height, width) = (
            d.objective.box_height.expect("a box"),
            d.objective.box_width.expect("a box"),
        );
        assert_eq!(
            (d.objective.wire_length, optimum),
            (1460, Some(LENGTHS_K * (height + width) + 1460))
        );
    }

    /// The work that `events` show of the passes `of`, each pass the
    /// native calls after its `assembled` event, as each pass begins with
    /// one lowering (`assembly::lower`), which writes it before it solves:
    /// of each kind of call, in `Call`'s order, how many and
    /// their work, added in their order, a least of terms told from a point
    /// by the metric's event after it (`minimum` or `anchored`); and each
    /// pass's work, added in the order of its calls.
    fn traced_work(events: &[trace::Event], of: &[Pass]) -> Vec<PassWork> {
        let mut passes: Vec<Vec<(NativeCall, f64)>> = Vec::new();
        for (i, e) in events.iter().enumerate() {
            match &e.kind {
                Some(EventKind::Assembled(_)) => passes.push(Vec::new()),
                Some(EventKind::Native(n)) => {
                    let call = match n.entry.as_str() {
                        "solve" => NativeCall::Solve,
                        "narrow" => NativeCall::Narrow,
                        _ => match events[i + 1..].iter().find_map(|e| match &e.kind {
                            Some(EventKind::Minimum(_)) => Some(NativeCall::Minimum),
                            Some(EventKind::Anchored(_)) => Some(NativeCall::Anchored),
                            _ => None,
                        }) {
                            Some(call) => call,
                            None => panic!("a metric's call after its native one"),
                        },
                    };
                    passes
                        .last_mut()
                        .expect("a native call within a pass")
                        .push((call, f64::from_bits(n.work)));
                }
                _ => {}
            }
        }
        assert_eq!(passes.len(), of.len(), "a lowering for each pass");
        of.iter()
            .zip(passes)
            .map(|(&pass, calls)| PassWork {
                pass,
                spent: [
                    NativeCall::Solve,
                    NativeCall::Minimum,
                    NativeCall::Anchored,
                    NativeCall::Narrow,
                ]
                .iter()
                .filter_map(|&kind| {
                    let (calls, units) = calls
                        .iter()
                        .filter(|(call, _)| *call == kind)
                        .fold((0, 0.0), |(n, all), (_, work)| (n + 1, all + work));
                    (calls > 0).then_some(Spent {
                        call: kind,
                        calls,
                        units,
                    })
                })
                .collect(),
                units: calls.iter().fold(0.0, |all, (_, work)| all + work),
            })
            .collect()
    }

    #[test]
    fn each_passs_work_is_its_native_calls_by_kind_in_their_order() {
        // A first request that draws: its single-cut pass, its decide pass
        // and its draw pass, each one lowering, the decide pass's at least
        // its solve under the objective, a pass that calls nothing listed
        // too (the frames' draw pass, of differences alone); its work in
        // all the passes' added in their order (`Work::of`).
        for m in [program_wiring::wire(), edges(), pinned_frames()] {
            let (d, events) = drawn_with(&m);
            let passes = traced_work(&events, &[Pass::SingleCut, Pass::Decide, Pass::Draw]);
            assert!(passes[1].spent.iter().any(|s| s.call == NativeCall::Solve));
            assert_eq!(d.work, Work::of(passes));
            // What each found names the pass that found it, by which the
            // work lists it: the single-cut pass's candidates and the
            // decide pass's selection and candidates, each completing the
            // orders.
            let by: Vec<Pass> = d.discovery.passes.iter().map(|f| f.pass).collect();
            assert_eq!(by, [Pass::SingleCut, Pass::Decide]);
        }
        // A first request that decides: the frames free, which the decide
        // pass stands 140 nm apart, the boxes' space: its decision's work,
        // its single-cut pass and its decide pass.
        let mut events = Vec::new();
        let found = first(&request(&withins::frames()), Limits::DEFAULT, &mut events);
        let Ok(Lowered::Decision(decision)) = found else {
            panic!("a decision: {found:?}");
        };
        let passes = traced_work(&events, &[Pass::SingleCut, Pass::Decide]);
        assert_eq!(decision.work, Work::of(passes));
        let by: Vec<Pass> = decision.discovery.passes.iter().map(|f| f.pass).collect();
        assert_eq!(by, [Pass::SingleCut, Pass::Decide]);
    }

    #[test]
    fn a_drawing_request_reports_its_decisions_passes_before_its_own() {
        // A wire from a pin to the cell's top edge, whose extent makes its
        // draw pass solve by the metric; its decision's work given, 0.5
        // units of two solves in the single-cut pass and 0.25 of a least
        // in the decide pass, in all a wrong 7: the drawing reports those
        // passes as given, then its own, and in all, the three passes'
        // added in their order, (0.5 + 0.25) + its own, never the
        // decision's 7 with its own.
        let mut m = program_wiring::wire();
        m.pins.truncate(1);
        m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
        let g = graph(&mut m);
        g.nodes.truncate(1);
        g.nodes
            .push(boundary("edge", "m1", graph::boundary::Side::TOP));
        g.segments = vec![segment("wire", "m1", "p", "edge", UP, 0, false)];
        let mut given = program_wiring::replay(&m);
        let work = &mut given.decision.get_or_insert_default().work;
        *work = buffa::MessageField::some(lowering::Work {
            passes: vec![
                lowering::PassWork {
                    r#pass: lowering::Pass::SINGLE_CUT.into(),
                    spent: vec![lowering::Spent {
                        call: lowering::spent::Call::SOLVE.into(),
                        calls: 2,
                        units: 0.5,
                        ..Default::default()
                    }],
                    units: 0.5,
                    ..Default::default()
                },
                lowering::PassWork {
                    r#pass: lowering::Pass::DECIDE.into(),
                    spent: vec![lowering::Spent {
                        call: lowering::spent::Call::MINIMUM.into(),
                        calls: 1,
                        units: 0.25,
                        ..Default::default()
                    }],
                    units: 0.25,
                    ..Default::default()
                },
            ],
            units: 7.0,
            ..Default::default()
        });
        let request = messages::drawing_of_message(&pointed(given)).expect("a drawing request");
        let mut events = Vec::new();
        let Ok(Lowered::Drawn(d)) = drawing(&request, Limits::DEFAULT, &mut events) else {
            panic!("a drawing");
        };
        let [own] = traced_work(&events, &[Pass::Draw])
            .try_into()
            .expect("the draw pass");
        // It draws its decision's point, calling no solver.
        assert!(!own.spent.iter().any(|s| s.call == NativeCall::Solve));
        let mut passes = request.decision.work.passes.clone();
        passes.push(own.clone());
        assert_eq!(d.work.passes, passes);
        assert_eq!(d.work.units, (0.5 + 0.25) + own.units);
    }

    /// A room as a drawing reports it: its choice, its vias, each with its
    /// net and its cuts, its way, its mode, its group without statements
    /// and whether a statement gives it.
    fn room(
        choice: &str,
        vias: &[(&str, &str, &[&str])],
        way: Way,
        mode: RoomMode,
        (free, stated): (&str, bool),
    ) -> RoomTaken {
        RoomTaken {
            choice: choice.into(),
            vias: vias
                .iter()
                .map(|(via, net, cuts)| RoomVia {
                    via: (*via).into(),
                    net: (*net).into(),
                    cuts: cuts.iter().map(|c| (*c).into()).collect(),
                })
                .collect(),
            way,
            mode,
            free: free.into(),
            stated,
        }
    }

    #[test]
    fn a_rooms_report_is_its_vias_its_way_and_what_narrowed_its_ways() {
        use statements_rust_proto::ledare::two_cuts::Axis;
        let one = |via: &str, way: Way, mode: RoomMode, stated: bool| {
            room(via, &[(via, "x", &["via1"])], way, mode, (via, stated))
        };
        // The wire on sky130A, each via a choice of its own, of net x, its
        // one cut layer via1 the connection's alone: two cuts along y at
        // both (`a_drawings_wire_length_is_...`), every way open, the
        // default mode, though the draw pass holds each choice at its one
        // option, which a mode read of the draw pass's options would give
        // as stated.
        let (d, _) = drawn_with(&program_wiring::wire());
        assert_eq!(
            d.choices.rooms,
            [
                one("vp", Way::Y, RoomMode::Auto, false),
                one("vq", Way::Y, RoomMode::Auto, false)
            ]
        );
        // vp's room stated two cuts along x, which its 800 nm window holds,
        // 580 nm wide: stated at x, its statement giving it, vq's still the
        // solve's at y, where a mode of the request as a whole would give
        // both alike.
        let (d, _) = drawn_with(&two_cuts(program_wiring::wire(), &["vp"], Axis::X));
        assert_eq!(
            d.choices.rooms,
            [
                one("vp", Way::X, RoomMode::Stated, true),
                one("vq", Way::Y, RoomMode::Auto, false)
            ]
        );
        // The narrow windows, room for one cut alone, vp's one cut stated:
        // both at one cut, vp's stated, vq's the solve's; vp's after vq's,
        // as the choices' order puts each via whose one cut a statement
        // gives after the groups (`choices_of`).
        let (d, _) = drawn_with(&single_cuts(narrow(), &["vp"]));
        assert_eq!(
            d.choices.rooms,
            [
                one("vq", Way::One, RoomMode::Auto, false),
                one("vp", Way::One, RoomMode::Stated, true)
            ]
        );
    }

    /// program_wiring's wire with a second wire of net y 3000 nm above it,
    /// from r's window to s's, each 800 nm square, through m2 by vr and vs.
    fn two_wires() -> lowering::Request {
        use circuit_rust_proto::ledare::{Port, module, port};
        use request_testing::graph::pin::NativeArea;
        use request_testing::{pin, request_pin, via};
        let mut m = program_wiring::wire();
        let module = m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default();
        module.ports.push(Port {
            name: "y".into(),
            direction: port::Direction::INOUT.into(),
            ..Default::default()
        });
        if let Some(module::Body::Netlist(netlist)) = &mut module.body {
            netlist.nets.push("y".into());
        }
        for (name, x) in [("r", -1000), ("s", 1000)] {
            m.pins.push(request_pin(
                name,
                shape("m1", "y", rect(x - 400, 2600, x + 400, 3400)),
            ));
        }
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r", "r", NativeArea::OFF),
            pin("s", "s", NativeArea::OFF),
            via("vr", "m1", "m2", Some("r"), None),
            via("vs", "m1", "m2", Some("s"), None),
        ]);
        g.segments
            .push(segment("other", "m2", "vr", "vs", RIGHT, 0, false));
        m
    }

    /// A decision's choice of `members`' cuts, via1 each, of `ways`, of
    /// the group `free`.
    fn decided(
        name: &str,
        members: &[&str],
        ways: &[lowering::cut_choice::Way],
        free: &str,
    ) -> lowering::CutChoice {
        lowering::CutChoice {
            name: name.into(),
            members: members
                .iter()
                .map(|via| lowering::Member {
                    via: (*via).into(),
                    cuts: vec!["via1".into()],
                    ..Default::default()
                })
                .collect(),
            options: ways
                .iter()
                .map(|way| lowering::CutOption {
                    ways: vec![lowering::CutWay {
                        cut: "via1".into(),
                        way: (*way).into(),
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .collect(),
            free: free.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_rooms_report_holds_its_vias_in_its_order_each_its_own_net() {
        use lowering::cut_choice::Way as W;
        // A drawing request of the two wires, whose decision groups vr, of
        // net y, before vp, of net x, at two cuts along x alone, of a group
        // h without statements; vq's every way, y taken; and vs's two cuts
        // along x or one cut, one taken. Each choice is its own room, in
        // the decision's order, its vias in its own order with each one's
        // net: sorted by name, vp would come first, and of the choice's
        // first via, both of y. Its mode is whether its options take every
        // way, narrowed, every way and narrowed, whatever the draw pass holds
        // of them; and none is stated, as no statement of the first request's names their
        // vias, g's one option among them, which a report that took a room
        // of one way for stated would leave to no statement.
        let mut given = program_wiring::replay(&two_wires());
        let decision = given.decision.get_or_insert_default();
        decision.targets = ["vp", "vq", "vr", "vs"]
            .into_iter()
            .map(|via| lowering::Target {
                via: via.into(),
                cuts: vec!["via1".into()],
                ..Default::default()
            })
            .collect();
        decision.choices = vec![
            decided("g", &["vr", "vp"], &[W::X], "h"),
            decided("vq", &["vq"], &[W::X, W::Y, W::ONE_CUT], "vq"),
            decided("vs", &["vs"], &[W::X, W::ONE_CUT], "vs"),
        ];
        // Each by its place among its every way: x, y and one cut.
        decision.chosen = [("g", 0), ("vq", 1), ("vs", 2)]
            .into_iter()
            .map(|(choice, option)| lowering::Chosen {
                choice: choice.into(),
                option,
                ..Default::default()
            })
            .collect();
        let request = messages::drawing_of_message(&pointed(given)).expect("a drawing request");
        let found = drawing(&request, Limits::DEFAULT, &mut Vec::new());
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}");
        };
        let via1: &[&str] = &["via1"];
        assert_eq!(
            d.choices.rooms,
            [
                room(
                    "g",
                    &[("vr", "y", via1), ("vp", "x", via1)],
                    Way::X,
                    RoomMode::Stated,
                    ("h", false)
                ),
                room(
                    "vq",
                    &[("vq", "x", via1)],
                    Way::Y,
                    RoomMode::Auto,
                    ("vq", false)
                ),
                room(
                    "vs",
                    &[("vs", "y", via1)],
                    Way::One,
                    RoomMode::Stated,
                    ("vs", false)
                ),
            ]
        );
    }

    #[test]
    fn a_via_that_two_choices_name_is_reported_in_the_room_that_drew_it() {
        use lowering::cut_choice::Way as W;
        // A drawing request of the wire whose decision names vp in two
        // choices: its own, every way, x taken, and vq's after it, every
        // way, y taken, which names vq twice. The footprints read a via of
        // two choices by the later, so both vias draw y, each via's way
        // its room's; and the report gives the one room that drew them,
        // vq's, its vias each once, in its order, where the choices' own
        // memberships would report vp's room at x too, which no via drew,
        // and vq twice.
        let mut given = program_wiring::replay(&program_wiring::wire());
        let decision = given.decision.get_or_insert_default();
        let every = [W::X, W::Y, W::ONE_CUT];
        decision.choices = vec![
            decided("vp", &["vp"], &every, "vp"),
            decided("vq", &["vq", "vp", "vq"], &every, "vq"),
        ];
        decision.chosen = [("vp", 0), ("vq", 1)]
            .into_iter()
            .map(|(choice, option)| lowering::Chosen {
                choice: choice.into(),
                option,
                ..Default::default()
            })
            .collect();
        let request = messages::drawing_of_message(&pointed(given)).expect("a drawing request");
        let found = drawing(&request, Limits::DEFAULT, &mut Vec::new());
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}");
        };
        assert_eq!(
            d.choices.ways(),
            std::collections::BTreeMap::from([("vp", Way::Y), ("vq", Way::Y)])
        );
        let via1: &[&str] = &["via1"];
        assert_eq!(
            d.choices.rooms,
            [room(
                "vq",
                &[("vq", "x", via1), ("vp", "x", via1)],
                Way::Y,
                RoomMode::Auto,
                ("vq", false)
            )]
        );
    }

    /// An order between two objects, as `order` states it, on `layers`.
    fn ordered(first: &str, second: &str, relation: Relation, layers: &[&str]) -> Ordered {
        Ordered {
            first: first.into(),
            second: second.into(),
            relation,
            layers: layers.iter().map(|l| (*l).into()).collect(),
        }
    }

    /// `m` with `order` stated.
    fn order_stated(mut m: lowering::Request, order: &Ordered) -> lowering::Request {
        use statements_rust_proto::ledare::ordered::Relation as R;
        m.stated.push(Statement {
            kind: Some(statement::Kind::Ordered(Box::new(
                statements_rust_proto::ledare::Ordered {
                    first: order.first.clone(),
                    second: order.second.clone(),
                    relation: match order.relation {
                        Relation::LeftOf => R::LEFT_OF,
                        Relation::RightOf => R::RIGHT_OF,
                        Relation::Below => R::BELOW,
                        Relation::Above => R::ABOVE,
                    }
                    .into(),
                    layers: order.layers.clone(),
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
        m
    }

    #[test]
    fn an_orders_report_is_open_where_the_completion_offered_relations_and_stated_by_its_side() {
        // The frames pinned where they stand, a column on m1 from p below
        // them to q above them, past each frame's m1 metal: the proof lacks
        // the column apart from each, and the completion offers each pair
        // its four relations, open. The solve takes the column between
        // them, right of metal.left and left of metal.right, within the
        // frames' width, where left of both it would widen the cell's box,
        // which the drawing holds: the column's left edge right of
        // metal.left's right, at 100, by m1's space, 140, and its right
        // edge left of metal.right's left, at 1000, by as much, where a
        // relation reported the other way round wouldn't be what it drew.
        let (d, _) = drawn_with(&pinned_frames());
        let left_of = |metal: &str| ordered("col", metal, Relation::LeftOf, &["m1"]);
        let taken = |metal: &str, stated: bool| OrderTaken {
            order: left_of(metal),
            open: true,
            stated,
        };
        assert_eq!(
            d.choices.orders,
            [
                OrderTaken {
                    order: ordered("metal.left", "col", Relation::LeftOf, &["m1"]),
                    open: true,
                    stated: false,
                },
                taken("metal.right", false)
            ]
        );
        let column = d
            .shapes
            .iter()
            .find(|(owner, s)| owner == "col" && s.layer == "m1")
            .map(|(_, s)| s.rect)
            .expect("the column");
        assert!(column.x0 >= 240 && column.x1 <= 860, "{column:?}");
        // metal.left stated right of the column on m1: the same side of
        // the same pair on the same layer, spelt the other way round, so
        // the order taken is the statement's, where a statement compared
        // as written would leave it unstated; the other order still open.
        let stated = ordered("metal.left", "col", Relation::RightOf, &["m1"]);
        let (d, _) = drawn_with(&order_stated(pinned_frames(), &stated));
        assert_eq!(d.orders_found, [stated]);
        assert_eq!(
            d.choices.orders,
            [taken("metal.left", true), taken("metal.right", false)]
        );
        // On every layer, the statement keeps the pair apart on other
        // layers than the completion's relations, m1's: it stands on its
        // own, first, as `order` states its side, stated, its pair the
        // candidates' and so open; and the relation that the solve took
        // on m1 isn't it, unstated, where a side compared without its
        // layers would call it stated.
        let everywhere = ordered("metal.left", "col", Relation::RightOf, &[]);
        let (d, _) = drawn_with(&order_stated(pinned_frames(), &everywhere));
        assert_eq!(
            d.choices.orders,
            [
                OrderTaken {
                    order: ordered("col", "metal.left", Relation::LeftOf, &[]),
                    open: true,
                    stated: true,
                },
                taken("metal.left", false),
                taken("metal.right", false),
            ]
        );
    }

    #[test]
    fn an_order_is_open_by_the_last_pass_that_completed_the_orders() {
        // The orders of the pinned frames' drawing, its discovery edited:
        // the single-cut pass offering col and metal.left four relations,
        // the decide pass, the last, one, forced, and col and metal.right
        // four. Open by the last pass alone: the first order forced, the
        // second open, where the first pass read would give both open, and
        // its forced read as open the first.
        let (mut d, _) = drawn_with(&pinned_frames());
        let decide = d.discovery.passes.last().expect("the decide pass").clone();
        let pairs = decide
            .candidates
            .as_ref()
            .expect("candidates")
            .pairs
            .clone();
        let of = |metal: &str| -> Vec<graph::SpatialOrder> {
            pairs
                .iter()
                .find(|p| p[0].items.contains(&metal.to_string()))
                .expect("the pair")
                .clone()
        };
        let forced = of("metal.left")
            .into_iter()
            .find(|o| {
                o.direction.as_known() == Some(graph::spatial_order::Direction::LEFT_TO_RIGHT)
                    && o.items[0] == "col"
            })
            .expect("col left of metal.left");
        let mut last = decide.clone();
        last.candidates = Some(Candidates {
            forced: vec![forced],
            pairs: vec![of("metal.right")],
            ruled_out: Vec::new(),
        });
        d.discovery.passes = vec![decide, last];
        let open: Vec<bool> = orders_taken(&d).iter().map(|o| o.open).collect();
        assert_eq!(open, [false, true]);
    }

    /// `m`, a first request that drew `d`, with what `d` reports of its
    /// open choices stated back, by the statements that lowering.md gives
    /// for each kind: each room that no statement gave, two cuts along its
    /// way, or one cut, on its vias' nets; each open order that no
    /// statement gave; and each gap pinned at its nm, where the rows stand,
    /// as the first request drew.
    fn stated_back(m: &lowering::Request, d: &Drawn) -> lowering::Request {
        use statements_rust_proto::ledare::two_cuts::Axis;
        let mut m = m.clone();
        let rooms: Vec<&RoomTaken> = d.choices.rooms.iter().filter(|r| !r.stated).collect();
        let at = |way: Way| -> Vec<&str> {
            rooms
                .iter()
                .filter(|r| r.way == way)
                .flat_map(|r| r.vias.iter().map(|v| v.via.as_str()))
                .collect()
        };
        for (way, along) in [(Way::X, Axis::X), (Way::Y, Axis::Y)] {
            if !at(way).is_empty() {
                m = two_cuts(m, &at(way), along);
            }
        }
        if !at(Way::One).is_empty() {
            m = single_cuts(m, &at(Way::One));
        }
        for o in d.choices.orders.iter().filter(|o| o.open && !o.stated) {
            m = order_stated(m, &o.order);
        }
        if let Some(rows) = m.placed.get_or_insert_default().native_rows.as_option_mut() {
            rows.stated = d.choices.gaps.iter().map(|g| gap(g.nm, false)).collect();
            rows.frame_gaps = d
                .choices
                .frame_gaps
                .iter()
                .map(|g| gap(g.nm, false))
                .collect();
        }
        m
    }

    #[test]
    fn a_first_requests_choices_stated_back_draw_the_same_and_are_reported_stated() {
        // The reviewed requests of the objective's levels, each room
        // of the solve's; and the frames, their gap pinned and at least
        // where they stand, with the column's two open orders. Stated back,
        // each draws the same points and shapes, every room stated at its
        // way, every order stated, every gap pinned at its nm. A report of
        // a room's other way, an order's other relation or another gap
        // would pin another drawing, or none.
        let wire_on = |pdk: &str| {
            let mut m = program_wiring::wire();
            m.rules = buffa::MessageField::some(descriptor(pdk));
            m
        };
        let mut least = pinned_frames();
        native(&mut least).frame_gaps = vec![gap(900, true)];
        for (name, m) in [
            ("the wire, sky130A", wire_on("sky130A")),
            ("the wire, gf180mcuD", wire_on("gf180mcuD")),
            ("the wire to both edges", edges()),
            ("the narrow windows", narrow()),
            ("the frames pinned", pinned_frames()),
            ("the frames at least where they stand", least),
        ] {
            let (derived, _) = drawn_with(&m);
            let (stated, _) = drawn_with(&stated_back(&m, &derived));
            assert_eq!(stated.points, derived.points, "{name}");
            assert_eq!(stated.shapes, derived.shapes, "{name}");
            let ways = |d: &Drawn| -> Vec<(String, Way)> {
                d.choices
                    .rooms
                    .iter()
                    .map(|r| (r.choice.clone(), r.way))
                    .collect()
            };
            assert_eq!(ways(&stated), ways(&derived), "{name}");
            assert!(
                stated
                    .choices
                    .rooms
                    .iter()
                    .all(|r| r.mode == RoomMode::Stated && r.stated),
                "{name}"
            );
            let orders = |d: &Drawn| -> Vec<Ordered> {
                d.choices.orders.iter().map(|o| o.order.clone()).collect()
            };
            assert_eq!(orders(&stated), orders(&derived), "{name}");
            assert!(stated.choices.orders.iter().all(|o| o.stated), "{name}");
            let pinned: Vec<(i64, Gap)> = derived
                .choices
                .frame_gaps
                .iter()
                .map(|g| (g.nm, Gap::Pinned(g.nm)))
                .collect();
            let held: Vec<(i64, Gap)> = stated
                .choices
                .frame_gaps
                .iter()
                .map(|g| (g.nm, g.stated))
                .collect();
            assert_eq!(held, pinned, "{name}");
        }
        // The frames at least where they stand: open where the first
        // request drew, the decide pass keeping them 900 nm apart, the
        // least that the statement lets them.
        let mut least = pinned_frames();
        native(&mut least).frame_gaps = vec![gap(900, true)];
        let (d, _) = drawn_with(&least);
        assert_eq!(
            d.choices.frame_gaps,
            [FrameGapTaken {
                left: "left".into(),
                right: "right".into(),
                nm: 900,
                stated: Gap::AtLeast(900),
            }]
        );
    }

    #[test]
    fn a_drawing_requests_gaps_stand_where_it_drew_with_its_first_requests_statements() {
        // A drawing request whose upper row its caller placed 500 nm
        // higher, as its decision says, over replay's base row, -2000 to
        // -1000 nm: the gap from the base row's top to the upper's bottom
        // where the drawing stood them, 2500 + 1000 = 3500, where the first
        // request's rows would give 3000; and the first request's
        // statement, at least 0, though the rows placed again state it
        // pinned at 3500, as a caller's placing again might.
        let mut m = program_wiring::wire();
        m.pins.truncate(1);
        m.pins[0].shape = buffa::MessageField::some(shape("m1", "x", rect(-70, -70, 70, 70)));
        let g = graph(&mut m);
        g.nodes.truncate(1);
        g.nodes
            .push(boundary("edge", "m1", graph::boundary::Side::TOP));
        g.segments = vec![segment("wire", "m1", "p", "edge", UP, 0, false)];
        let rows = native(&mut m);
        rows.rows.push(placed::Row {
            name: "upper".into(),
            envelope: buffa::MessageField::some(rect(2000, 2000, 3000, 2100)),
            ..Default::default()
        });
        rows.least.push(0);
        rows.stated.push(gap(0, true));
        let mut given = program_wiring::replay(&m);
        let again = given.native_rows.get_or_insert_default();
        again.rows[0].offset = 500;
        again.rows[0].envelope = buffa::MessageField::some(rect(2000, 2500, 3000, 2600));
        again.stated = vec![gap(3500, false)];
        given
            .decision
            .get_or_insert_default()
            .row_offsets
            .push(lowering::RowOffset {
                row: "upper".into(),
                offset: 500,
                ..Default::default()
            });
        let request = messages::drawing_of_message(&pointed(given)).expect("a drawing request");
        let Ok(Lowered::Drawn(d)) = drawing(&request, Limits::DEFAULT, &mut Vec::new()) else {
            panic!("a drawing");
        };
        assert_eq!(
            d.choices.gaps,
            [GapTaken {
                upper: "upper".into(),
                lower: "base".into(),
                frame: String::new(),
                nm: 3500,
                stated: Gap::AtLeast(0),
            }]
        );
        assert!(d.choices.frame_gaps.is_empty());
    }
}

/// Pairs whose every relation the differences rule out before the solve
/// (open_orders.rs's `open_orders`), reported rather than dropped: in the
/// discovery of every pass that completes, and in the Unproven of a pass
/// whose proof then lacks the pair, each relation with the rows that rule
/// it out (decisions/routing.md, "Every layout completes its
/// orders in the lowering's solve, ..."). On sky130A: a 5 nm
/// grid, m1 and m2 140 nm wide at least and 140 nm apart; a wire ends half
/// its width past its point, and a pin's window holds the wire's end
/// within it, so that a window as wide as the wire fixes its point.
mod ruled_out {
    use super::withins::{bare, first_of, objects};
    use super::*;
    use circuit_rust_proto::ledare::module;
    use metric::Row;
    use num_bigint::BigInt;
    use request_testing::graph::spatial_order::Direction::{BOTTOM_TO_TOP, LEFT_TO_RIGHT};
    use request_testing::graph::{self, pin::NativeArea};
    use request_testing::{junction, pin, request_pin, shape, via};
    use results::{RuledOut, RuledOutPair};

    fn add_pin(m: &mut lowering::Request, name: &str, layer: &str, net: &str, at: [i64; 4]) {
        let [x0, y0, x1, y1] = at;
        m.pins
            .push(request_pin(name, shape(layer, net, rect(x0, y0, x1, y1))));
        graph(m).nodes.push(pin(name, name, NativeArea::OFF));
    }

    /// Two wires of m1 that cross: `bar`, of net y, right from pin a,
    /// whose window fixes its point at (-1500, 0), to pin b, at x 1500 and
    /// y from -430 to 430; then a column of net x up from pin p, at y -930
    /// and x from -930 to 930, through a junction j to pin q, at y 1070 and
    /// x from -1430 to 1430, a straight run of two segments, col1 and col2,
    /// named by col1. The bar comes first in the graph's order. b's and q's
    /// windows are wider than a's and p's, so that each path of the
    /// differences below is the one longest from its start to its end: a
    /// path through b or q is the longer window's, or adds a run's least
    /// length, under m1's 0.083 um² over 140 nm, 593 nm, to a window's
    /// bound 2000 nm from the other's.
    fn crossing() -> lowering::Request {
        crossing_within(1000)
    }

    /// The crossing, with p's window reaching x `right` and q's 500 nm
    /// further.
    fn crossing_within(right: i64) -> lowering::Request {
        let mut m = bare(&["x", "y"]);
        add_pin(&mut m, "a", "m1", "y", [-1570, -70, -1430, 70]);
        add_pin(&mut m, "b", "m1", "y", [1430, -500, 1570, 500]);
        add_pin(&mut m, "p", "m1", "x", [-1000, -1000, right, -860]);
        add_pin(&mut m, "q", "m1", "x", [-1500, 1000, right + 500, 1140]);
        let g = graph(&mut m);
        g.nodes.push(junction("j", "m1", false));
        g.segments
            .push(segment("bar", "m1", "a", "b", RIGHT, 0, false));
        g.segments
            .push(segment("col1", "m1", "p", "j", UP, 0, false));
        g.segments
            .push(segment("col2", "m1", "j", "q", UP, 0, false));
        m
    }

    /// A row of a conflict, `terms` at least `lower` grid steps.
    fn row(terms: &[(&str, i64)], lower: i64, reason: &str, names: &[&str]) -> Row {
        Row {
            terms: terms.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
            lower,
            upper: None,
            reason: reason.into(),
            names: names.iter().map(|n| n.to_string()).collect(),
            unit: String::new(),
            source: String::new(),
            enforcement: None,
        }
    }

    /// A completed order of `items` towards `direction` on `layer`, as
    /// the completion names it, which `word` says.
    fn completed(
        direction: graph::spatial_order::Direction,
        items: [&str; 2],
        word: &str,
        layer: &str,
    ) -> graph::SpatialOrder {
        graph::SpatialOrder {
            direction: direction.into(),
            items: items.iter().map(|i| i.to_string()).collect(),
            name: format!("completed: {} {word} {}", items[0], items[1]),
            layers: vec![layer.into()],
            own: true,
            ..Default::default()
        }
    }

    /// The bound of `pin`'s point that its window on `layer` gives on
    /// `axis`, its `bound`, "lower" or "upper".
    fn window(
        pin: &str,
        layer: &str,
        bound: &str,
        axis: &str,
        terms: &[(&str, i64)],
        lower: i64,
    ) -> Row {
        row(
            terms,
            lower,
            &format!("{pin}: native {layer} pin window {bound} {axis}"),
            &[pin],
        )
    }

    /// Of each relation that `ruled` reports, its order and its rows, and
    /// that they add up, each taken once, to 0 >= its excess in grid
    /// steps; and the pair's two objects, `items`.
    fn assert_ruled(
        ruled: &RuledOut,
        items: &[&str],
        expected: &[(graph::SpatialOrder, Vec<Row>, i64)],
    ) {
        assert_eq!(ruled.items, items);
        assert_eq!(ruled.relations.len(), expected.len());
        for (r, (order, rows, excess)) in ruled.relations.iter().zip(expected) {
            assert_eq!(&r.order, order);
            assert_eq!(&r.conflict.rows, rows, "{}", order.name);
            assert_eq!(r.conflict.factors, Some(vec![BigInt::from(1); rows.len()]));
            assert_eq!(r.conflict.excess(), BigInt::from(*excess), "{}", order.name);
        }
    }

    /// The pair `pair` as a pass's candidates report it: its two objects,
    /// `items`, and the orders of `expected`, without their rows, which
    /// the proof finds of a pair that it lacks (`assert_ruled`).
    fn assert_pair(
        pair: &RuledOutPair,
        items: &[&str],
        expected: &[(graph::SpatialOrder, Vec<Row>, i64)],
    ) {
        assert_eq!(pair.items, items);
        let orders: Vec<&graph::SpatialOrder> = expected.iter().map(|(o, _, _)| o).collect();
        assert_eq!(pair.relations.iter().collect::<Vec<_>>(), orders);
    }

    /// The crossing's four relations, in the IR's rule's order, the bar
    /// first in the graph's order: by line the column below it and then
    /// above, across the bar left of it and then right; each with the rows
    /// that rule it out, its own and the path of differences back. Its own
    /// keeps the two wires' own shapes 140 nm apart: with each wire's half
    /// width, 70 + 140 + 70 = 280 nm, 56 steps, between the bar's y, a's,
    /// and the column's ends' y (p's at its bottom, q's at its top), and
    /// between the column's x, p's, and the bar's ends' x (a's at its left,
    /// b's at its right). The column below the bar is named by its last
    /// segment, col2, which faces the bar, the run's top q's. Each path is
    /// the windows that fix the points:
    ///
    /// - col2 below the bar: q.y <= a.y - 280, but q.y >= 1070 (214) and
    ///   a.y <= 0: 0 >= 56 + 0 + 214 = 270 steps, 1350 nm;
    /// - the bar below col1: p.y >= a.y + 280, but p.y <= -930 (186) and
    ///   a.y >= 0: 0 >= 56 + 186 + 0 = 242 steps;
    /// - the bar left of col1: p.x >= b.x + 280, but p.x <= 930 (-186)
    ///   and b.x >= 1500 (300): 0 >= 56 - 186 + 300 = 170 steps;
    /// - col1 left of the bar: a.x >= p.x + 280, but a.x <= -1500 (300)
    ///   and p.x >= -930 (-186): 0 >= 56 + 300 - 186 = 170 steps.
    fn crossing_relations() -> Vec<(graph::SpatialOrder, Vec<Row>, i64)> {
        let window = |pin, bound, axis, terms: &[(&str, i64)], lower| {
            window(pin, "m1", bound, axis, terms, lower)
        };
        vec![
            (
                completed(BOTTOM_TO_TOP, ["col2", "bar"], "below", "m1"),
                vec![
                    row(
                        &[("a.y", 1), ("q.y", -1)],
                        56,
                        "order completed: col2 below bar: col2 below bar on m1",
                        &["col2", "bar"],
                    ),
                    window("a", "upper", "y", &[("a.y", -1)], 0),
                    window("q", "lower", "y", &[("q.y", 1)], 214),
                ],
                270,
            ),
            (
                completed(BOTTOM_TO_TOP, ["bar", "col1"], "below", "m1"),
                vec![
                    row(
                        &[("p.y", 1), ("a.y", -1)],
                        56,
                        "order completed: bar below col1: bar below col1 on m1",
                        &["bar", "col1"],
                    ),
                    window("p", "upper", "y", &[("p.y", -1)], 186),
                    window("a", "lower", "y", &[("a.y", 1)], 0),
                ],
                242,
            ),
            (
                completed(LEFT_TO_RIGHT, ["bar", "col1"], "left of", "m1"),
                vec![
                    row(
                        &[("p.x", 1), ("b.x", -1)],
                        56,
                        "order completed: bar left of col1: bar left of col1 on m1",
                        &["bar", "col1"],
                    ),
                    window("p", "upper", "x", &[("p.x", -1)], -186),
                    window("b", "lower", "x", &[("b.x", 1)], 300),
                ],
                170,
            ),
            (
                completed(LEFT_TO_RIGHT, ["col1", "bar"], "left of", "m1"),
                vec![
                    row(
                        &[("a.x", 1), ("p.x", -1)],
                        56,
                        "order completed: col1 left of bar: col1 left of bar on m1",
                        &["col1", "bar"],
                    ),
                    window("a", "upper", "x", &[("a.x", -1)], 300),
                    window("p", "lower", "x", &[("p.x", 1)], -186),
                ],
                170,
            ),
        ]
    }

    /// The Unproven that `found` fails with.
    fn unproven(found: Result<Lowered, Stopped>) -> failures::Unproven {
        let Err(Stopped::Failed(f)) = found else {
            panic!("unproven: {found:?}")
        };
        let Failure::Unproven(u) = *f else {
            panic!("unproven: {f:?}")
        };
        u
    }

    /// The crossing's one lack, the bar and the column's run by its first
    /// segment, on m1, marked as `ruled_out` says.
    fn crossing_lack(ruled_out: bool) -> failures::Lack {
        failures::Lack {
            first: "bar".into(),
            first_layer: "m1".into(),
            second: "col1".into(),
            second_layer: "m1".into(),
            first_fill: String::new(),
            second_fill: String::new(),
            ruled_out,
            unseparated: true,
        }
    }

    #[test]
    fn a_crossing_that_no_order_can_keep_apart_is_unproven_with_each_relations_path() {
        // Nothing open, the decide pass draws, its proof lacking the bar
        // and the column, which its own completion ruled out: the Unproven
        // says so of its first lack, with each relation's rows, its
        // relation along the run named by the run's last segment and the
        // pair by the run's first, as the proof names the run.
        let u = unproven(first_of(&crossing()));
        assert_eq!(u.lacks, [crossing_lack(true)]);
        assert_eq!(u.others, 0);
        let ruled = u.ruled_out.expect("the pair ruled out");
        assert_ruled(&ruled, &["bar", "col1"], &crossing_relations());
    }

    #[test]
    fn the_draw_pass_reads_the_pairs_that_the_decide_pass_ruled_out() {
        // A box of net z, 100 nm square at (0, 350), held by an object of
        // its m1: the column passes it on either side (p.x <= -260 or >=
        // 260, within p's window), never above or below it, which it
        // crosses, so the pair is a choice, which the decide pass decides,
        // and its draw pass draws, which completes nothing: its proof's
        // lack is the pair that the decide pass ruled out, which it reads
        // from the decide pass (the bar is 230 nm below the box, proven
        // apart, no candidate).
        let mut m = crossing();
        let mut blob = object("blob", rect(-50, 300, 50, 400));
        blob.layers = vec!["m1".into()];
        blob.role = placed::object::Role::METAL.into();
        blob.net = "z".into();
        objects(&mut m).push(blob);
        m.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m1", "z", rect(-50, 300, 50, 400)));
        let Some(module::Body::Netlist(n)) = &mut m
            .circuit
            .get_or_insert_default()
            .module
            .get_or_insert_default()
            .body
        else {
            panic!("a netlist");
        };
        n.nets.push("z".into());
        let u = unproven(first_of(&m));
        assert_eq!(u.lacks, [crossing_lack(true)]);
        let ruled = u.ruled_out.expect("the pair ruled out");
        let relations: Vec<&graph::SpatialOrder> =
            ruled.relations.iter().map(|r| &r.order).collect();
        let expected = crossing_relations();
        assert_eq!(ruled.items, ["bar", "col1"]);
        assert_eq!(
            relations,
            expected.iter().map(|(o, _, _)| o).collect::<Vec<_>>()
        );
    }

    /// The crossing's drawing request, of a decision whose discovery's
    /// passes are `passes`: its first request with a row of no shape below
    /// everything, as a drawing request's carries native rows.
    fn crossing_drawing(passes: Vec<lowering::Found>) -> Result<Lowered, Stopped> {
        drawing_of(crossing(), passes)
    }

    /// The drawing request of the first request `m`, of a decision whose
    /// discovery's passes are `passes`, as `crossing_drawing`.
    fn drawing_of(
        mut m: lowering::Request,
        passes: Vec<lowering::Found>,
    ) -> Result<Lowered, Stopped> {
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        rows.rows.push(placed::Row {
            name: "base".into(),
            envelope: buffa::MessageField::some(rect(-2000, -3000, 2000, -2000)),
            ..Default::default()
        });
        let request = lowering::Drawing {
            native_rows: m.placed.native_rows.clone(),
            shapes: m.placed.shapes.clone(),
            decision: buffa::MessageField::some(lowering::Decision {
                clusters: buffa::MessageField::some(lowering::Clusters::default()),
                discovery: buffa::MessageField::some(lowering::Discovery {
                    passes,
                    ..Default::default()
                }),
                work: buffa::MessageField::some(lowering::Work::default()),
                levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
                bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
                ..Default::default()
            }),
            first: buffa::MessageField::some(m),
            ..Default::default()
        };
        super::drawing(
            &messages::drawing_of_message(&pointed(request)).expect("a drawing request"),
            Limits::DEFAULT,
            &mut Vec::new(),
        )
    }

    /// A pass that found `ruled_out` among its candidates, each pair of
    /// `items` ruled out by the crossing's relations, as a decision's
    /// discovery reports them, without their rows.
    fn found_ruled(ruled_out: &[[&str; 2]]) -> lowering::Found {
        let ruled = |items: &[&str; 2]| lowering::RuledOutPair {
            items: items.iter().map(|i| i.to_string()).collect(),
            relations: crossing_relations()
                .into_iter()
                .map(|(o, _, _)| o)
                .collect(),
            ..Default::default()
        };
        lowering::Found {
            candidates: buffa::MessageField::some(lowering::Candidates {
                ruled_out: ruled_out.iter().map(ruled).collect(),
                ..Default::default()
            }),
            r#pass: lowering::Pass::DECIDE.into(),
            ..Default::default()
        }
    }

    #[test]
    fn a_drawing_request_reads_the_pairs_ruled_out_of_its_decisions_last_pass() {
        // The draw pass alone, which completes nothing: its proof lacks the
        // bar and the column, which the decision's last pass, its decide
        // pass, reports ruled out without the rows, so its Unproven carries
        // that pair with the rows that its own differences rule each
        // relation out by, as the first request's does, whatever the
        // single-cut pass before reported; and a decision whose last pass
        // reports another pair, or none, carries none, its lack not
        // marked, so that it says to add an order.
        let u = unproven(crossing_drawing(vec![
            found_ruled(&[]),
            found_ruled(&[["bar", "col1"]]),
        ]));
        assert_eq!(u.lacks, [crossing_lack(true)]);
        let ruled = u.ruled_out.expect("the pair ruled out");
        assert_ruled(&ruled, &["bar", "col1"], &crossing_relations());
        for passes in [
            vec![found_ruled(&[["bar", "other"]])],
            vec![found_ruled(&[["bar", "col1"]]), found_ruled(&[])],
        ] {
            let u = unproven(crossing_drawing(passes));
            assert_eq!(u.lacks, [crossing_lack(false)]);
            assert_eq!(u.ruled_out, None);
        }
    }

    #[test]
    fn a_drawing_request_whose_decision_rules_out_a_pair_that_its_first_request_doesnt_is_refused()
    {
        // The column's pins wide enough that it can stand right of the
        // bar, which the first request's decide pass leaves open: a
        // decision that reports the pair ruled out is another request's,
        // the request's failure, not the lowering's.
        let found = crossing_drawing_within(3000);
        let Err(Stopped::Failed(failure)) = found else {
            panic!("refused: {found:?}");
        };
        let Failure::Refused { kind, text } = *failure else {
            panic!("refused: {failure:?}");
        };
        assert_eq!(kind, RefusedKind::Request);
        assert!(
            text.contains(
                "the decision's discovery reports 'bar' and 'col1' ruled out, which the first \
                 request's decide pass doesn't rule out"
            ),
            "{text}"
        );
    }

    /// The drawing of `crossing_within(right)`, of a decision whose decide
    /// pass reports the bar and the column ruled out.
    fn crossing_drawing_within(right: i64) -> Result<Lowered, Stopped> {
        drawing_of(
            crossing_within(right),
            vec![found_ruled(&[["bar", "col1"]])],
        )
    }

    /// A column of net x up m1 from pin p, at y -930 and x from -430 to
    /// 430, to pin q, at y 1070 and x from -930 to 930, across an object
    /// O of net y, 1000 nm wide and 200 tall about the origin, whose m1 is
    /// two boxes 200 nm wide at its two ends; held, where `centred`, on the
    /// centre between p's and q's windows', x = 0, as its own image under a
    /// mirror about x of each of its points, a row of the solve that is no
    /// difference (`Constraints::reflected`).
    fn between(centred: bool) -> lowering::Request {
        let mut m = bare(&["x", "y"]);
        add_pin(&mut m, "p", "m1", "x", [-500, -1000, 500, -860]);
        add_pin(&mut m, "q", "m1", "x", [-1000, 1000, 1000, 1140]);
        let mut o = object("O", rect(-500, -100, 500, 100));
        o.layers = vec!["m1".into()];
        o.role = placed::object::Role::METAL.into();
        o.net = "y".into();
        objects(&mut m).push(o);
        for x in [-500, 300] {
            m.placed.get_or_insert_default().shapes.push(shape(
                "m1",
                "y",
                rect(x, -100, x + 200, 100),
            ));
        }
        let g = graph(&mut m);
        g.segments
            .push(segment("col", "m1", "p", "q", UP, 0, false));
        if centred {
            let pair = |a: &str, b: &str| graph::Pair {
                first: a.into(),
                second: b.into(),
                ..Default::default()
            };
            g.correspondences.push(graph::Correspondence {
                name: "axis".into(),
                pairs: vec![pair("p", "p"), pair("q", "q")],
                about: buffa::MessageField::some(pair("p", "q")),
                transform: graph::correspondence::Transform::MIRROR_X.into(),
                ..Default::default()
            });
        }
        m
    }

    #[test]
    fn a_pair_that_no_order_keeps_apart_may_still_be_proven_apart() {
        // An order keeps the column from O's whole box, which the column
        // crosses whatever its x within p's window: each relation is ruled
        // out, by the windows as in the crossing, its own row 140 nm of
        // m1's space and 70 of its half width from O's edges, with O's 100
        // nm half height or 500 nm half width:
        //
        // - O below col: p.y >= 100 + 140 + 70 = 310 (62), but p.y <= -930
        //   (186): 0 >= 248 steps;
        // - col below O: q.y <= -310 (62), but q.y >= 1070 (214): 276;
        // - col left of O: p.x <= -500 - 210 = -710 (142), but p.x >= -430
        //   (-86): 56;
        // - O left of col: p.x >= 710 (142), but p.x <= 430 (-86): 56.
        //
        // The proof reads each box on its own, and every row of the solve:
        // held at x = 0, the column stands 300 - 70 = 230 nm from each box,
        // apart by more than m1's 140 nm space, which the differences
        // alone, which let p.x be anywhere from -430 to 430, don't prove.
        // So it draws, both passes' discovery reporting the pair. Without
        // the centre, nothing but p's window holds the column's x, from
        // -430 to 430, which comes within m1's space of either box: the
        // proof proves neither apart, its two lacks, one of each box, both
        // of the pair, which the Unproven reports as the discovery did.
        let window = |pin, bound, axis, terms: &[(&str, i64)], lower| {
            window(pin, "m1", bound, axis, terms, lower)
        };
        let expected = vec![
            (
                completed(BOTTOM_TO_TOP, ["O", "col"], "below", "m1"),
                vec![
                    row(
                        &[("p.y", 1)],
                        62,
                        "order completed: O below col: O below col on m1",
                        &["O", "col"],
                    ),
                    window("p", "upper", "y", &[("p.y", -1)], 186),
                ],
                248,
            ),
            (
                completed(BOTTOM_TO_TOP, ["col", "O"], "below", "m1"),
                vec![
                    row(
                        &[("q.y", -1)],
                        62,
                        "order completed: col below O: col below O on m1",
                        &["col", "O"],
                    ),
                    window("q", "lower", "y", &[("q.y", 1)], 214),
                ],
                276,
            ),
            (
                completed(LEFT_TO_RIGHT, ["col", "O"], "left of", "m1"),
                vec![
                    row(
                        &[("p.x", -1)],
                        142,
                        "order completed: col left of O: col left of O on m1",
                        &["col", "O"],
                    ),
                    window("p", "lower", "x", &[("p.x", 1)], -86),
                ],
                56,
            ),
            (
                completed(LEFT_TO_RIGHT, ["O", "col"], "left of", "m1"),
                vec![
                    row(
                        &[("p.x", 1)],
                        142,
                        "order completed: O left of col: O left of col on m1",
                        &["O", "col"],
                    ),
                    window("p", "upper", "x", &[("p.x", -1)], -86),
                ],
                56,
            ),
        ];
        let found = first_of(&between(true));
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}");
        };
        let col = d
            .shapes
            .iter()
            .find(|(owner, s)| owner == "col" && s.layer == "m1")
            .expect("the column");
        assert_eq!((col.1.rect.x0, col.1.rect.x1), (-70, 70));
        assert_eq!(d.discovery.passes.len(), 2);
        for f in &d.discovery.passes {
            let c = f.candidates.as_ref().expect("candidates");
            let [ruled] = &c.ruled_out[..] else {
                panic!("one pair ruled out: {c:?}");
            };
            assert_pair(ruled, &["col", "O"], &expected);
        }
        let u = unproven(first_of(&between(false)));
        let lack = failures::Lack {
            first: "col".into(),
            first_layer: "m1".into(),
            second: "O".into(),
            second_layer: "m1".into(),
            first_fill: String::new(),
            second_fill: String::new(),
            ruled_out: true,
            unseparated: true,
        };
        assert_eq!(u.lacks, [lack.clone(), lack]);
        assert_ruled(
            &u.ruled_out.expect("the pair ruled out"),
            &["col", "O"],
            &expected,
        );
    }

    #[test]
    fn a_strap_across_its_own_nets_via_stack_is_reported_with_what_holds_them_there() {
        // The Miller OTA's case, small: a strap of net g along m2 from pin
        // L at (-1000, 0) to pin R at (1000, 0), and a via stack v of the
        // same net from m1 to m3, which nothing joins to the strap: up m1
        // to it from pin B at (0, -1000), on along m3 from it to pin T at
        // (0, 1050), and right along m1 to it from pin S at (-2000, 0). So
        // v stands at (0, 0), on the strap's line within its ends, and its
        // m2 pad, which the strap's m2 meets, of the same net, unjoined,
        // lacks a separation that no order can give. Each relation's path
        // names what holds v there, which is the cause: by line, the
        // m1 wire from S, its y S's, which S's window fixes at the strap's,
        // L's; across, the m1 wire from B, its x B's, which B's window fixes
        // within the strap's ends, L's or R's. v's m2 pad, as its rooms
        // bound it before the solve, is at least that of one via2 cut,
        // 200 nm, which m2, horizontal on sky130A (the second metal), encloses
        // by 40 nm above and below and 85 nm at its ends left and right:
        // 140 nm from v's point by line (28 steps) and 185 nm across (37);
        // via1's pad, 150 nm enclosed by 55 and 85, is smaller both ways.
        // Each relation's own row keeps the pad 140 nm of m2's space and 70
        // of the strap's half width from the strap's line or ends:
        //
        // - the strap below v: pad bottom >= L.y + 210 (42), pad bottom <=
        //   v.y - 140 (28), v.y = S.y <= 0, L.y >= 0: 0 >= 70 steps;
        // - v below the strap: alike, 70;
        // - v left of the strap: pad right <= L.x - 210 (42), L.x <= -1000
        //   (200), B.x >= 0, v.x = B.x, pad right >= v.x + 185 (37): 279;
        // - the strap left of v: alike from R, 279.
        let mut m = bare(&["g"]);
        add_pin(&mut m, "L", "m2", "g", [-1070, -70, -930, 70]);
        add_pin(&mut m, "R", "m2", "g", [930, -70, 1070, 70]);
        add_pin(&mut m, "B", "m1", "g", [-70, -1070, 70, -930]);
        add_pin(&mut m, "T", "m3", "g", [-150, 900, 150, 1200]);
        add_pin(&mut m, "S", "m1", "g", [-2070, -70, -1930, 70]);
        let g = graph(&mut m);
        g.nodes.push(via("v", "m1", "m3", None, None));
        g.segments
            .push(segment("strap", "m2", "L", "R", RIGHT, 0, false));
        g.segments
            .push(segment("rise", "m1", "B", "v", UP, 0, false));
        g.segments.push(segment("up", "m3", "v", "T", UP, 0, false));
        g.segments
            .push(segment("side", "m1", "S", "v", RIGHT, 0, false));
        let u = unproven(first_of(&m));
        let failures::Lacking::Unseparated(lacking) = &u.lacking else {
            panic!("unseparated: {:?}", u.lacking);
        };
        assert_eq!(
            (lacking.first.as_str(), lacking.second.as_str()),
            ("strap", "v")
        );
        assert!(lacking.one_net && lacking.first_layer == "m2" && lacking.second_layer == "m2");
        assert!(u.lacks.iter().all(|k| k.ruled_out), "{:?}", u.lacks);
        let window = |pin, layer, bound, axis, terms: &[(&str, i64)], lower| {
            window(pin, layer, bound, axis, terms, lower)
        };
        let pad = |terms: &[(&str, i64)], lower| row(terms, lower, "v: its m2 by its cuts", &["v"]);
        let side = |terms: &[(&str, i64)]| row(terms, 0, "side: right alignment", &["side"]);
        let rise = |terms: &[(&str, i64)]| row(terms, 0, "rise: up alignment", &["rise"]);
        let own = |order: &graph::SpatialOrder, terms: &[(&str, i64)]| {
            let relation = &order.name["completed: ".len()..];
            row(
                terms,
                42,
                &format!("order completed: {relation}: {relation} on m2"),
                &order.items.iter().map(String::as_str).collect::<Vec<_>>(),
            )
        };
        let strap_below = completed(BOTTOM_TO_TOP, ["strap", "v"], "below", "m2");
        let v_below = completed(BOTTOM_TO_TOP, ["v", "strap"], "below", "m2");
        let v_left = completed(LEFT_TO_RIGHT, ["v", "strap"], "left of", "m2");
        let strap_left = completed(LEFT_TO_RIGHT, ["strap", "v"], "left of", "m2");
        let expected = vec![
            (
                strap_below.clone(),
                vec![
                    own(&strap_below, &[("$pad.v.m2.y0", 1), ("L.y", -1)]),
                    pad(&[("v.y", 1), ("$pad.v.m2.y0", -1)], 28),
                    side(&[("S.y", 1), ("v.y", -1)]),
                    window("S", "m1", "upper", "y", &[("S.y", -1)], 0),
                    window("L", "m2", "lower", "y", &[("L.y", 1)], 0),
                ],
                70,
            ),
            (
                v_below.clone(),
                vec![
                    own(&v_below, &[("L.y", 1), ("$pad.v.m2.y1", -1)]),
                    window("L", "m2", "upper", "y", &[("L.y", -1)], 0),
                    window("S", "m1", "lower", "y", &[("S.y", 1)], 0),
                    side(&[("v.y", 1), ("S.y", -1)]),
                    pad(&[("$pad.v.m2.y1", 1), ("v.y", -1)], 28),
                ],
                70,
            ),
            (
                v_left.clone(),
                vec![
                    own(&v_left, &[("L.x", 1), ("$pad.v.m2.x1", -1)]),
                    window("L", "m2", "upper", "x", &[("L.x", -1)], 200),
                    window("B", "m1", "lower", "x", &[("B.x", 1)], 0),
                    rise(&[("v.x", 1), ("B.x", -1)]),
                    pad(&[("$pad.v.m2.x1", 1), ("v.x", -1)], 37),
                ],
                279,
            ),
            (
                strap_left.clone(),
                vec![
                    own(&strap_left, &[("$pad.v.m2.x0", 1), ("R.x", -1)]),
                    pad(&[("v.x", 1), ("$pad.v.m2.x0", -1)], 37),
                    rise(&[("B.x", 1), ("v.x", -1)]),
                    window("B", "m1", "upper", "x", &[("B.x", -1)], 0),
                    window("R", "m2", "lower", "x", &[("R.x", 1)], 200),
                ],
                279,
            ),
        ];
        // v, a node, before the strap, a segment, in the graph's order.
        assert_ruled(
            &u.ruled_out.expect("the pair ruled out"),
            &["v", "strap"],
            &expected,
        );
    }
}

/// A row of cells' spaces held through the passes against a parent's vias
/// (decisions/routing.md, "An order keeps a shape's wide-metal space from
/// what it faces on its layer, ..."): a bound's space of its own on a cut,
/// which a cell's shape on another layer asks of it, and the arrays' rule
/// against a cell's cuts drawn before the routing.
mod cell_spaces {
    use super::withins::{bare, drawn, objects};
    use super::*;
    use request_testing::graph;
    use request_testing::graph::pin::NativeArea;
    use request_testing::graph::spatial_order::Direction as Towards;
    use request_testing::{descriptor, object, pin, request_pin, shape, via};
    use statements_rust_proto::ledare::{Statement, statement};

    /// The right edge of `owner`'s rightmost shape on `layer` that `d`
    /// draws, as of a via's cuts, which stand side by side.
    fn right_of(d: &lowering::Drawn, owner: &str, layer: &str) -> i64 {
        d.shapes
            .iter()
            .filter(|s| s.owner == owner && s.shape.layer == layer)
            .map(|s| s.shape.rect.as_option().expect("a rectangle").x1)
            .max()
            .unwrap_or_else(|| panic!("{owner}'s {layer}"))
    }

    /// A request on `pdk` of a wire on `top` from a via `vp` at a pin p on
    /// `bottom`, -1500 to 800 across, right to a via `vq` at a pin q there,
    /// 3500 to 4300, over a row of cells' bound, `row.cells`, from 200 to
    /// 3000 across, ordered right of `vp`; the bound standing for `layers`,
    /// with `spaces` of its own.
    fn beside_bound(
        pdk: &str,
        bottom: &str,
        top: &str,
        layers: &[&str],
        spaces: &[(&str, i64)],
    ) -> lowering::Request {
        let mut m = bare(&["x"]);
        m.rules = buffa::MessageField::some(descriptor(pdk));
        for (name, x0, x1) in [("p", -1500, 800), ("q", 3500, 4300)] {
            m.pins.push(request_pin(
                name,
                shape(bottom, "x", rect(x0, -400, x1, 400)),
            ));
        }
        let mut bound = object("row.cells", rect(200, -2000, 3000, 2000));
        bound.layers = layers.iter().map(|l| l.to_string()).collect();
        for (layer, nm) in spaces {
            bound.spaces.push(placed::Space {
                layer: layer.to_string(),
                nm: *nm,
                ..Default::default()
            });
        }
        objects(&mut m).push(bound);
        let g = graph(&mut m);
        g.nodes.extend([
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", bottom, top, Some("p"), None),
            via("vq", bottom, top, Some("q"), None),
        ]);
        g.segments
            .push(segment("w", top, "vp", "vq", RIGHT, 0, false));
        g.orders.push(request_testing::graph::SpatialOrder {
            direction: Towards::LEFT_TO_RIGHT.into(),
            items: vec!["vp".into(), "row.cells".into()],
            ..Default::default()
        });
        m
    }

    #[test]
    fn a_via_keeps_its_cut_a_bounds_space_of_its_own_there() {
        // A row of cells whose cell draws a MIM top plate and its cuts, as
        // rows/instances.rs's
        // `the_bound_stands_for_a_layer_that_the_decks_cant_tell_from_what_its_cells_draw`
        // places it: its bound stands for the top plate, its cuts and the
        // cut on their GDS layer, which the decks can't tell from them, and
        // keeps that cut the space that the top plate, flush with the
        // bound's edge, asks of it, 0.4 um on both PDKs (sky130A's via3, the
        // capacitor's space from its top plate to its plate's cuts;
        // gf180mcuD's via4, as the seam's table holds MIMTM.5). The wire
        // pulls vp right, against the
        // order: its cuts, side by side, stand 0.4 um left of the bound's
        // edge, at 200, where the cut's own space alone would let them
        // stand 0.2 um (sky130A's via3.2) or 0.26 (gf180mcuD's V4.2a) from
        // it.
        for (pdk, bottom, top, cut) in [
            ("sky130A", "m3", "m4", "via3"),
            ("gf180mcuD", "m4", "m5", "via4"),
        ] {
            let layers = ["capm", "capm_via", cut];
            let held = beside_bound(pdk, bottom, top, &layers, &[(cut, 400)]);
            assert_eq!(right_of(&drawn(&held), "vp", cut), 200 - 400, "{pdk}");
            let own = request_testing::descriptor(pdk)
                .layout
                .cuts
                .iter()
                .find(|c| c.name == cut)
                .expect("the cut")
                .space_nm;
            let plain = beside_bound(pdk, bottom, top, &layers, &[]);
            assert_eq!(right_of(&drawn(&plain), "vp", cut), 200 - own, "{pdk}");
        }
    }

    #[test]
    fn the_completion_orders_a_via_against_a_bound_that_keeps_a_space_on_its_cut() {
        // As `a_via_keeps_its_cut_a_bounds_space_of_its_own_there`, with no
        // order of the graph's: no rule between the via's layers and the
        // bound's own asks anything of the two, but the bound's space of its
        // own on the via's cut makes the pair a candidate of the completion
        // (`order_candidates`), whose only relation that the differences
        // leave, the via left of the bound, as its pin's window ends inside
        // it, keeps its cuts 0.4 um left of the bound's edge too, where
        // without it the via would stand over the bound, right up to its
        // pin's window's edge.
        for (pdk, bottom, top, cut) in [
            ("sky130A", "m3", "m4", "via3"),
            ("gf180mcuD", "m4", "m5", "via4"),
        ] {
            let layers = ["capm", "capm_via", cut];
            let mut alone = beside_bound(pdk, bottom, top, &layers, &[(cut, 400)]);
            graph(&mut alone).orders.clear();
            assert_eq!(right_of(&drawn(&alone), "vp", cut), 200 - 400, "{pdk}");
            // An object of the route's own net, as a cell's open top plate
            // of it away from the via's pin, which the route doesn't join,
            // keeps its space as one of another net does: only what the
            // proof takes as one conductor with the route is left alone.
            let objects = withins::objects(&mut alone);
            let bound = objects
                .iter_mut()
                .find(|o| o.name == "row.cells")
                .expect("the bound");
            bound.net = "x".into();
            assert_eq!(right_of(&drawn(&alone), "vp", cut), 200 - 400, "{pdk} x");
        }
    }

    #[test]
    fn the_completion_keeps_a_via_from_a_cut_on_its_gds_layer_where_its_object_stands_for_it() {
        // sky130A: an object of a cell's open top plate's cut, `capm_via`,
        // which stands for via3 too, on its GDS layer, with no space of its
        // own, the cut itself 200 to 400 across among the shapes drawn
        // before: no rule between via3 and capm_via by name asks anything,
        // but the completion pairs the route's via3 with the cut as two cuts
        // of one layer, at via3's space, 0.2 um, and the via's cuts stand
        // that far left of the object's edge, at 200, where without it they
        // stand over the object.
        let mut m = beside_bound("sky130A", "m3", "m4", &["capm_via", "via3"], &[]);
        graph(&mut m).orders.clear();
        m.placed.get_or_insert_default().shapes.push(shape(
            "capm_via",
            "X1/t",
            rect(200, -100, 400, 100),
        ));
        assert_eq!(right_of(&drawn(&m), "vp", "via3"), 200 - 200);
    }

    #[test]
    fn a_via_is_refused_on_metal_that_the_drawing_joins_to_a_pin_that_refuses_its_cut() {
        // The row of MIM cells (testdata/mim_cells.txtpb): X1's pin b on its
        // bottom plate's m4, at the cell's right edge, 3000 to 3400 across,
        // refuses via3 (MIMTM.10). A pin q of b's net on m4 that touches it,
        // 3400 to 5800, with a via from m3 at it, whose wire of m3 runs down
        // to a pin r under q's far end, 5400 to 5800, and a via up to m5 at
        // b, which b allows: the graph
        // joins nothing of q's to b, but the drawing's m4,
        // the via's pad on q's metal, which touches b's, is the plate's as
        // the decks merge it, so the drawing refuses the via's cut
        // (`proofs::no_cuts_drawn`).
        use request_testing::graph::segment::Direction::DOWN;
        let mut m = bare(&["b"]);
        request_testing::with_mim_cells(&mut m);
        m.pins.push(request_pin(
            "q",
            shape("m4", "b", rect(3400, 300, 5800, 700)),
        ));
        m.pins.push(request_pin(
            "r",
            shape("m3", "b", rect(5400, -2700, 5800, -2300)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("pb", "caps.X1.b", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            pin("r", "r", NativeArea::OFF),
            via("up", "m4", "m5", Some("pb"), None),
            via("v", "m3", "m4", Some("q"), None),
            via("w", "m3", "m4", Some("r"), None),
        ]);
        g.segments
            .push(segment("down", "m3", "v", "w", DOWN, 0, false));
        let found = withins::first_of(&m);
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains(
                "v: draws via3 on m4 joined as drawn to the metal of caps.X1.b, on which no via \
                 draws via3: its metal is of X1's MIM capacitor's bottom plate"
            ),
            "{text}"
        );
    }

    #[test]
    fn a_via_is_refused_on_metal_joined_to_a_refusing_pin_through_metal_drawn_before() {
        // As above, q 0.4 um right of b, 3800 to 6200, and between them m4
        // of b's net drawn before the routing, 3400 to 3800, which the graph
        // knows nothing of, beside the cell's own m4 under b: the drawing's m4 and b's merge through it, so the
        // via3 at q is refused all the same; and with no pin of b in the
        // graph, as of a contact that the routing leaves out, too.
        use request_testing::graph::segment::Direction::DOWN;
        for with_b in [true, false] {
            let mut m = bare(&["b"]);
            request_testing::with_mim_cells(&mut m);
            m.pins.push(request_pin(
                "q",
                shape("m4", "b", rect(3800, 300, 6200, 700)),
            ));
            m.pins.push(request_pin(
                "r",
                shape("m3", "b", rect(5800, -2700, 6200, -2300)),
            ));
            // The cell's m4 under b, as the drawing step gives a placed
            // cell's shapes among those drawn before, and the bar.
            let before = &mut m.placed.get_or_insert_default().shapes;
            before.push(shape("m4", "b", rect(3000, 300, 3400, 700)));
            before.push(shape("m4", "b", rect(3400, 300, 3800, 700)));
            let g = graph(&mut m);
            g.nodes.extend([
                pin("q", "q", NativeArea::OFF),
                pin("r", "r", NativeArea::OFF),
                via("v", "m3", "m4", Some("q"), None),
                via("w", "m3", "m4", Some("r"), None),
            ]);
            if with_b {
                g.nodes.extend([
                    pin("pb", "caps.X1.b", NativeArea::OFF),
                    via("up", "m4", "m5", Some("pb"), None),
                ]);
            }
            g.segments
                .push(segment("down", "m3", "v", "w", DOWN, 0, false));
            let found = withins::first_of(&m);
            let Err(Stopped::Failed(failure)) = &found else {
                panic!("a refusal ({with_b}): {found:?}");
            };
            let text = format!("{failure:?}");
            assert!(
                text.contains(
                    "v: draws via3 on m4 joined as drawn to the metal of caps.X1.b, on which no \
                     via draws via3"
                ),
                "{with_b}: {text}"
            );
        }
    }

    /// A request on sky130A of a via `vp` from m3 to m4 at a pin p on m3,
    /// `window` across and -400 to 400 up, joined on m4 right to a via at a
    /// pin q, 3500 to 4300, and `objects`, with `before` drawn before the
    /// routing; no order of the graph's.
    fn pinned(
        window: (i64, i64),
        objects_given: Vec<placed::Object>,
        before: Vec<cell_rust_proto::ledare::Shape>,
    ) -> lowering::Request {
        let mut m = bare(&["x"]);
        m.pins.push(request_pin(
            "p",
            shape("m3", "x", rect(window.0, -400, window.1, 400)),
        ));
        m.pins.push(request_pin(
            "q",
            shape("m3", "x", rect(3500, -400, 4300, 400)),
        ));
        objects(&mut m).extend(objects_given);
        m.placed.get_or_insert_default().shapes.extend(before);
        let g = graph(&mut m);
        g.nodes.extend([
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            via("vp", "m3", "m4", Some("p"), None),
            via("vq", "m3", "m4", Some("q"), None),
        ]);
        g.segments
            .push(segment("w", "m4", "vp", "vq", RIGHT, 0, false));
        m
    }

    /// An object of a cell's shape on a routing metal, of `net`,
    /// standing for `layers` at `at`, with `spaces` of its own.
    fn open_object(
        name: &str,
        net: &str,
        at: (i64, i64, i64, i64),
        layers: &[&str],
        spaces: &[(&str, i64)],
    ) -> placed::Object {
        let mut o = object(name, rect(at.0, at.1, at.2, at.3));
        o.net = net.into();
        o.layers = layers.iter().map(|l| l.to_string()).collect();
        for (layer, nm) in spaces {
            o.spaces.push(placed::Space {
                layer: layer.to_string(),
                nm: *nm,
                ..Default::default()
            });
        }
        o
    }

    #[test]
    fn a_via_pinned_nearer_a_cells_cut_than_its_gds_layer_asks_is_refused() {
        // sky130A: p's window exactly as wide as vp's m3 pad, 0 to 320, so
        // that its cuts stand 60 to 260 across, 0.1 um from a cell's open top
        // plate's cut, `capm_via`, 360 to 560, whose object stands for via3
        // too, on its GDS layer, at the cut's space, 0.2 um: every order of
        // the two is ruled out, so the completion leaves them unordered, and
        // the separation proof, which measures the space that the object
        // declares and the cut on via3's GDS layer, refuses the drawing,
        // naming the via and the object, rather than draw it.
        let cut = open_object(
            "metal.cells.X1.0",
            "X1/t",
            (360, -100, 560, 100),
            &["capm_via", "via3"],
            &[("via3", 200)],
        );
        let before = vec![shape("capm_via", "X1/t", rect(360, -100, 560, 100))];
        let m = pinned((0, 320), vec![cut], before);
        let found = withins::first_of(&m);
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first: \"vp\", first_layer: \"via3\"")
                && text.contains("second: \"metal.cells.X1.0\""),
            "{text}"
        );
    }

    #[test]
    fn a_route_joined_to_an_open_shape_through_metal_drawn_before_keeps_nothing_from_it() {
        // sky130A: a cell's open m3 shape of the route's net, 0.1 um right
        // of p's window, 420 to 820, with a space of its own of 0.3 um, joined
        // to p's metal by an m3 bar of the net drawn before the routing, 200
        // to 420, under p's window's right part, as a pin's metal is, and
        // touching the shape: the route lands on metal that the
        // proof takes as one with the shape, through the bar, so neither the
        // completion nor the proof keeps vp from it, and the lowering draws;
        // without the bar the shape's 0.3 um can't be kept, every order being
        // ruled out, and the proof refuses.
        let shape_at = (420, -400, 820, 400);
        let open = || open_object("metal.cells.X1.0", "x", shape_at, &["m3"], &[("m3", 300)]);
        let own = shape(
            "m3",
            "x",
            rect(shape_at.0, shape_at.1, shape_at.2, shape_at.3),
        );
        let bar = shape("m3", "x", rect(200, -400, 420, 400));
        let joined = pinned((0, 320), vec![open()], vec![own.clone(), bar]);
        drawn(&joined);
        let apart = pinned((0, 320), vec![open()], vec![own]);
        let found = withins::first_of(&apart);
        assert!(
            matches!(&found, Err(Stopped::Failed(_))),
            "a refusal without the bar: {found:?}"
        );
    }

    #[test]
    fn a_via_pinned_near_a_cut_that_only_its_gds_layer_spaces_is_refused() {
        // As `a_via_pinned_nearer_a_cells_cut_than_its_gds_layer_asks_is_refused`,
        // the object declaring no space of its own: only the pairing of the
        // via's cut with the cell's `capm_via` as two cuts of one GDS layer
        // holds them apart, and the proof refuses the drawing by it.
        let cut = open_object(
            "metal.cells.X1.0",
            "X1/t",
            (360, -100, 560, 100),
            &["capm_via", "via3"],
            &[],
        );
        let before = vec![shape("capm_via", "X1/t", rect(360, -100, 560, 100))];
        let found = withins::first_of(&pinned((0, 320), vec![cut], before));
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first: \"vp\", first_layer: \"via3\"")
                && text.contains("second: \"metal.cells.X1.0\", second_layer: \"capm_via\""),
            "{text}"
        );
    }

    /// `m` with native rows of one row of cells, `cells` (the row of
    /// testdata/cells.txtpb, of no contacts), whose objects are `objects`,
    /// among the request's, and which owns `owned`, drawn before the
    /// routing, as the lowering's rows own a placed cell's shapes.
    fn in_cells(
        m: &mut lowering::Request,
        objects_given: Vec<placed::Object>,
        owned: Vec<cell_rust_proto::ledare::Shape>,
    ) {
        let mut rows = request_testing::cells();
        rows.rows[0].contacts.clear();
        rows.pins.clear();
        rows.anchors = objects_given
            .iter()
            .map(|o| placed::Anchor {
                name: o.name.clone(),
                row: "cells".into(),
                ..Default::default()
            })
            .collect();
        rows.objects = objects_given.clone();
        rows.owners = (0..owned.len())
            .map(|k| placed::Owner {
                shape: i32::try_from(k).expect("an index"),
                row: "cells".into(),
                ..Default::default()
            })
            .collect();
        rows.shapes = owned.clone();
        objects(m).extend(objects_given);
        m.placed.get_or_insert_default().shapes.extend(owned);
        m.placed.get_or_insert_default().native_rows = buffa::MessageField::some(rows);
    }

    /// A row of cells' bound, `row.cells`, from `x0` to 4000 across and -2000
    /// to 2000 up, standing for `layers`, keeping `spaces`, and giving
    /// `crosses` between a cell's layer and the routing's.
    fn cells_bound(
        x0: i64,
        layers: &[&str],
        spaces: &[(&str, i64)],
        crosses: &[(&str, &str, i64)],
    ) -> placed::Object {
        let mut o = open_object("row.cells", "", (x0, -2000, 4000, 2000), layers, spaces);
        o.row = "cells".into();
        o.role = placed::object::Role::BOUND.into();
        for (layer, other, nm) in crosses {
            o.crosses.push(placed::Cross {
                layer: layer.to_string(),
                other: other.to_string(),
                nm: *nm,
                ..Default::default()
            });
        }
        o
    }

    #[test]
    fn a_via_inside_a_bound_keeps_what_the_cells_shapes_ask_and_a_landing_draws() {
        // sky130A: a row of cells' bound that stands for a top plate, its
        // cuts and via3, keeping 0.4 um of via3 from its edge, and giving the
        // seam's 0.4 um between a cell's top plate and via3
        // (`Object.crosses`), the cell's top plate a shape that the row
        // owns. A via3 pinned with its cuts 60 to 260 across straddles the
        // bound's edge, at 160, 0.1 um from the plate, 360 to 760: no order
        // keeps it out, and the proof, which measures the routing's shapes
        // against the shapes of the bound's row's cells, refuses it, naming
        // the via and the plate's holder. The same via inside the bound, as a
        // landing on a pin of the row's, 1.24 um from the plate, keeps what
        // the plate asks and draws, though inside the bound.
        let layers = ["capm", "capm_via", "via3"];
        let bound = |x0: i64| cells_bound(x0, &layers, &[("via3", 400)], &[("capm", "via3", 400)]);
        let plate = |x0: i64| vec![shape("capm", "X1/t", rect(x0, -100, x0 + 400, 100))];
        let mut near = pinned((0, 320), vec![], vec![]);
        in_cells(&mut near, vec![bound(160)], plate(360));
        let found = withins::first_of(&near);
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first: \"vp\", first_layer: \"via3\"")
                && text.contains("second: \"row.cells\", second_layer: \"capm\""),
            "{text}"
        );
        let mut far = pinned((0, 320), vec![], vec![]);
        in_cells(&mut far, vec![bound(-1000)], plate(1500));
        drawn(&far);
    }

    #[test]
    fn a_landing_on_a_bottom_plates_metal_keeps_nothing_from_its_top_plate() {
        // sky130A: a cell's MIM top plate, 600 to 1600 across, under its
        // bottom plate's m3, 460 to 1740, of net b, both its row's; the row's
        // bound gives the seam's 0.5 um between the top plate and m3
        // (capm.11, unrelated m3 near the plate) and 0.14 between it and via2
        // (capm.8). A via2 landing from m2 on a pin of b over the bottom
        // plate's metal, its cut 0.2 um left of the top plate: its m3 pad
        // merges, as drawn, with the bottom plate's metal, which encloses the
        // top plate, so it keeps nothing of capm.11's 0.5 um, and its cut
        // keeps capm.8's 0.14; it draws. The same pad on an island of m3 of
        // b of its own, 0.2 um from the plate, merges with no metal that
        // encloses it, keeps capm.11's 0.5 um from it, and is refused.
        use request_testing::graph::segment::Direction::LEFT;
        let crosses = [("capm", "m3", 500), ("capm", "via2", 140)];
        let request = |metal: (i64, i64)| {
            let mut m = bare(&["b"]);
            m.pins
                .push(request_pin("p", shape("m3", "b", rect(0, -400, 400, 400))));
            m.pins.push(request_pin(
                "q",
                shape("m2", "b", rect(-4300, -400, -3500, 400)),
            ));
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
                via("vp", "m2", "m3", Some("p"), None),
                via("vq", "m1", "m2", Some("q"), None),
            ]);
            g.segments
                .push(segment("w", "m2", "vp", "vq", LEFT, 0, false));
            let bound = cells_bound(-1000, &["capm", "m3", "via2"], &[], &crosses);
            let owned = vec![
                shape("capm", "X1/t", rect(600, -400, 1600, 400)),
                shape("m3", "b", rect(metal.0, -540, metal.1, 540)),
            ];
            in_cells(&mut m, vec![bound], owned);
            m
        };
        // The bottom plate's metal, around the top plate by capm.3's 0.14 um
        // and on under p; and an island of b's m3 under p alone.
        drawn(&request((-100, 1740)));
        let found = withins::first_of(&request((-100, 420)));
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first_layer: \"m3\"") && text.contains("second_layer: \"capm\""),
            "{text}"
        );
    }

    #[test]
    fn a_cut_that_the_drawing_fills_too_near_a_cells_cut_is_refused() {
        // gf180mcuD: a via4 at a pin p on m4, its wires on m4 and m5 right to
        // pins r and q, along which the drawing fills its first cut's row, six
        // cuts at 0.52 um, after the solve and its proof
        // (`cuts::contact_cuts`). A cell's open top plate's cut, `capm_via`,
        // on via4's GDS layer, its object keeping 0.5 um of via4 (MIMTM.9),
        // 0.1 um above the third cut, 1385 to 1645, and 0.78 um from the one
        // cut that the solve placed: the drawing's check of what objects
        // declare, on the final cuts, refuses it, naming the via and the
        // object; with the cut further up, 0.5 um above the third, it draws.
        let request = |y0: i64| {
            let mut m = bare(&["x"]);
            m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
            m.pins
                .push(request_pin("p", shape("m4", "x", rect(0, -300, 600, 300))));
            m.pins.push(request_pin(
                "r",
                shape("m4", "x", rect(3000, -200, 3400, 200)),
            ));
            m.pins.push(request_pin(
                "q",
                shape("m5", "x", rect(3000, -400, 3600, 400)),
            ));
            let at = (1385, y0, 1645, y0 + 260);
            objects(&mut m).push(open_object(
                "metal.cells.X1.0",
                "X1/t",
                at,
                &["capm_via", "via4"],
                &[("via4", 500)],
            ));
            m.placed.get_or_insert_default().shapes.push(shape(
                "capm_via",
                "X1/t",
                rect(at.0, at.1, at.2, at.3),
            ));
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("r", "r", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
                via("vp", "m4", "m5", Some("p"), None),
            ]);
            g.segments
                .push(segment("lo", "m4", "vp", "r", RIGHT, 0, false));
            g.segments
                .push(segment("hi", "m5", "vp", "q", RIGHT, 0, false));
            m
        };
        let found = withins::first_of(&request(170));
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let Failure::Unproven(u) = &**failure else {
            panic!("unproven: {failure:?}");
        };
        // The first pair: the via's cut against the cell's object.
        let failures::Lacking::Unseparated(first) = &u.lacking else {
            panic!("a separation: {:?}", u.lacking);
        };
        assert_eq!(
            (
                first.first.as_str(),
                first.first_layer.as_str(),
                first.second.as_str()
            ),
            ("vp", "via4", "metal.cells.X1.0"),
            "{first:?}"
        );
        // The drawing's check marks the pair that it lists a separation,
        // as the solve's proof does (`Lack.unseparated`).
        let marked: Vec<(&str, &str, bool)> = u
            .lacks
            .iter()
            .map(|lack| (lack.first.as_str(), lack.second.as_str(), lack.unseparated))
            .collect();
        assert!(
            !marked.is_empty()
                && marked
                    .iter()
                    .all(|pair| *pair == ("vp", "metal.cells.X1.0", true)),
            "{marked:?}"
        );
        drawn(&request(570));
    }

    #[test]
    fn a_stub_of_a_wide_routed_plate_keeps_the_wide_space_from_a_cells_metal() {
        // gf180mcuD: a parent's m5 plate, a segment 12 um wide from p to q,
        // 12.5 um long as drawn, and a stub of it, 1 um wide from q right to
        // r, which runs on 3 um past the plate; a cell's narrow m5, of
        // another net, 0.6 um square, above the stub where it runs past the
        // plate, 1 um right of it, held by its row's bound as the rows give
        // it, at m5's drawn space from narrow metal, 0.51 um. The decks hold
        // the merged plate wide, its stub too (MT.2b, gf180mcuD's own deck):
        // 0.6 um from other metal. The pair proof takes the stub by its own
        // width, narrow, 0.46 um, so it would draw the cell's metal 0.52 um
        // above the stub; the lowering, reading the stub at its piece's
        // width where the decks read pieces (`placing::PieceWidths`,
        // `proofs::declared`), refuses it, naming the stub and the cell's
        // metal, and draws it at 0.62 um.
        let request = |gap: i64| {
            let mut m = bare(&["x"]);
            m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
            // Each pin's window as large as the ends that land on it, so
            // that the drawing is fixed: the plate's 12 um square at p and
            // q, the stub's 1 um at r.
            for (name, x, half) in [("p", 0, 6000), ("q", 500, 6000), ("r", 9000, 500)] {
                m.pins.push(request_pin(
                    name,
                    shape("m5", "x", rect(x - half, -half, x + half, half)),
                ));
            }
            let (y0, y1) = (500 + gap, 1100 + gap);
            let mut bound = open_object(
                "row.cells",
                "",
                (7500, y0, 8100, y1),
                &["m5"],
                &[("m5", 510)],
            );
            bound.row = "cells".into();
            bound.role = placed::object::Role::BOUND.into();
            let owned = vec![shape("m5", "X1/n", rect(7500, y0, 8100, y1))];
            in_cells(&mut m, vec![bound], owned);
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
                pin("r", "r", NativeArea::OFF),
            ]);
            g.segments
                .push(segment("plate", "m5", "p", "q", RIGHT, 12000, false));
            g.segments
                .push(segment("stub", "m5", "q", "r", RIGHT, 1000, false));
            m
        };
        let found = withins::first_of(&request(520));
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first: \"stub\", first_layer: \"m5\"")
                && text.contains("second_layer: \"m5\""),
            "{text}"
        );
        drawn(&request(620));
        // A drawing request's draw pass, whose model is its first request's
        // (`Constraints::check`), holds the same: it draws the stub at 0.62
        // um and refuses it at 0.52.
        assert!(matches!(
            drawn_where_they_stand(request(620)),
            Ok(Lowered::Drawn(_))
        ));
        assert!(drawn_where_they_stand(request(520)).is_err());
    }

    #[test]
    fn a_stub_of_routed_huge_metal_keeps_the_wide_space_within_its_halo() {
        // sky130A: a parent's m3 plate, a segment 4 um wide from p to q, 4.5
        // um long as drawn, its right edge at 0, and a stub of it, 1 um wide
        // from q right to r, which ends 0.4 um past the plate; a cell's
        // narrow m3, of another net, 1 um long, beyond the stub's end, held
        // by its row's bound at m3's drawn space from narrow metal, 0.3 um,
        // as third_party/drc/sky130A/fixtures.py's `huge` draws the case. m3.3c holds a
        // stub's metal within 0.4 um of HugeM to 0.4 um from other metal
        // (`Layer.wide_stubs: HALO`), which no order keeps, as the stub's
        // footprint is one rectangle that the halo cuts: the proof measures
        // the stub's metal within the halo as drawn (`proofs::declared`,
        // `spacing::wide_stubs`), refuses the cell's metal 0.395 um from it,
        // naming the stub, and draws it 0.4 um away.
        let request = |gap: i64| {
            let mut m = bare(&["x"]);
            m.rules = buffa::MessageField::some(descriptor("sky130A"));
            for (name, x, half) in [("p", -2500, 2000), ("q", -2000, 2000), ("r", -100, 500)] {
                m.pins.push(request_pin(
                    name,
                    shape("m3", "x", rect(x - half, -half, x + half, half)),
                ));
            }
            let (x0, x1) = (400 + gap, 1400 + gap);
            let mut bound = open_object(
                "row.cells",
                "",
                (x0, -500, x1, 500),
                &["m3"],
                &[("m3", 300)],
            );
            bound.row = "cells".into();
            bound.role = placed::object::Role::BOUND.into();
            let owned = vec![shape("m3", "X1/n", rect(x0, -500, x1, 500))];
            in_cells(&mut m, vec![bound], owned);
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
                pin("r", "r", NativeArea::OFF),
            ]);
            g.segments
                .push(segment("plate", "m3", "p", "q", RIGHT, 4000, false));
            g.segments
                .push(segment("stub", "m3", "q", "r", RIGHT, 1000, false));
            m
        };
        let found = withins::first_of(&request(395));
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        let text = format!("{failure:?}");
        assert!(
            text.contains("first: \"stub\", first_layer: \"m3\"")
                && text.contains("second_layer: \"m3\""),
            "{text}"
        );
        drawn(&request(400));
        assert!(matches!(
            drawn_where_they_stand(request(400)),
            Ok(Lowered::Drawn(_))
        ));
        assert!(drawn_where_they_stand(request(395)).is_err());
    }

    #[test]
    fn a_routed_plate_that_makes_a_stub_drawn_before_wide_keeps_its_space() {
        // A narrow stub of x and an island of y, drawn before the routing,
        // the island near the stub but at the layer's own space from it,
        // which DRC passes as they stand; and a routed plate of x that joins
        // the stub, so that the stub is of a wide piece: gf180mcuD's m5, a 12
        // um plate, MT.2b holding the stub whole at 0.6 um from the island
        // above it; sky130A's m3, a 4 um plate, m3.3c holding the stub's tip
        // within its 0.4 um halo at 0.4 um from the island past it. Neither
        // pair is the routing's own, but the routing makes it a stub and
        // other metal, so the proof keeps it, as `finish` would find it: it
        // refuses the island 0.52 um, and 0.395 um, from the stub, and draws
        // it at 0.6 um, and 0.4 um.
        let gf180 = |gap: i64| {
            let mut m = bare(&["x", "y"]);
            m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
            for (name, x) in [("p", 0), ("q", 500)] {
                m.pins.push(request_pin(
                    name,
                    shape("m5", "x", rect(x - 6000, -6000, x + 6000, 6000)),
                ));
            }
            let placed = m.placed.get_or_insert_default();
            // Under q's window's right part, as a pin's metal is, and on.
            placed
                .shapes
                .push(shape("m5", "x", rect(6000, -500, 9500, 500)));
            placed
                .shapes
                .push(shape("m5", "y", rect(8000, 500 + gap, 8600, 1100 + gap)));
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
            ]);
            g.segments
                .push(segment("plate", "m5", "p", "q", RIGHT, 12000, false));
            m
        };
        let sky130 = |gap: i64| {
            let mut m = bare(&["x", "y"]);
            m.rules = buffa::MessageField::some(descriptor("sky130A"));
            for (name, x) in [("p", -2500), ("q", -2000)] {
                m.pins.push(request_pin(
                    name,
                    shape("m3", "x", rect(x - 2000, -2000, x + 2000, 2000)),
                ));
            }
            let placed = m.placed.get_or_insert_default();
            // Under q's window's right part, as a pin's metal is, and on.
            placed
                .shapes
                .push(shape("m3", "x", rect(-500, -500, 400, 500)));
            placed
                .shapes
                .push(shape("m3", "y", rect(400 + gap, -500, 1400 + gap, 500)));
            let g = graph(&mut m);
            g.nodes.extend([
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
            ]);
            g.segments
                .push(segment("plate", "m3", "p", "q", RIGHT, 4000, false));
            m
        };
        for (pdk, request, refused, kept) in [
            (
                "gf180mcuD",
                &gf180 as &dyn Fn(i64) -> lowering::Request,
                520,
                600,
            ),
            ("sky130A", &sky130, 395, 400),
        ] {
            let found = withins::first_of(&request(refused));
            let Err(Stopped::Failed(failure)) = &found else {
                panic!("{pdk}: a refusal: {found:?}");
            };
            let text = format!("{failure:?}");
            assert!(text.contains("Unseparated"), "{pdk}: {text}");
            drawn(&request(kept));
        }
    }

    #[test]
    fn a_via_at_a_stubs_junction_keeps_the_plates_space() {
        // gf180mcuD: a 12 um m5 plate between vias vp and vq at pins p and q,
        // and a stub of it, 0.46 um wide, from vq right to a junction r,
        // where a via v from m4 to m5 stands (`Via.at`), which two wires on
        // m4 pull right, its point held within a band to x 15.6 um; and y's
        // island on m5 from x 16.58 um, a cell's metal at m5's drawn space
        // of its own, 0.51 um. MT.2b holds v's m5 pad, of the plate's piece,
        // 0.6 um from the island: the orders read v at the plate's width, as
        // the stub that ends at its point (`placing::PieceWidths`), and draw
        // its pad 0.6 um away, where they had read v alone, narrow, which
        // the band then left 0.58 um away and the proof refused.
        use cell_rust_proto::ledare::RelaxationStatement;
        let mut m = bare(&["x", "y"]);
        m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
        let points = |name: &str, item: &str, object: &str| graph::Within {
            name: name.into(),
            item: item.into(),
            object: object.into(),
            end: graph::within::End::NEITHER.into(),
            points: true,
            ..Default::default()
        };
        let mut nodes = Vec::new();
        let mut withins = Vec::new();
        for (name, x) in [("p", 0), ("q", 2000)] {
            let at = shape("m4", "x", rect(x - 500, -500, x + 500, 500));
            m.pins.push(request_pin(name, at.clone()));
            m.placed.get_or_insert_default().shapes.push(at);
            nodes.push(pin(name, name, NativeArea::OFF));
            let via_name = format!("v{name}");
            nodes.push(via(&via_name, "m4", "m5", Some(name), None));
            let mut fixed = object(&format!("fixed_{name}"), rect(x, -500, x + 1, 500));
            fixed.no_layers = true;
            objects(&mut m).push(fixed);
            withins.push(points(
                &format!("fix_{name}"),
                &via_name,
                &format!("fixed_{name}"),
            ));
        }
        nodes.push(request_testing::junction("r", "m5", false));
        let mut band = object("band", rect(14000, -500, 15600, 500));
        band.no_layers = true;
        objects(&mut m).push(band);
        withins.push(points("band_at", "v", "band"));
        nodes.push(via("v", "m4", "m5", Some("r"), None));
        let mut segments = vec![
            segment("plate", "m5", "vp", "vq", RIGHT, 12000, false),
            segment("stub", "m5", "vq", "r", RIGHT, 460, false),
        ];
        for (name, x) in [("b", 20000), ("c", 21000)] {
            let at = shape("m4", "x", rect(x - 500, -500, x + 500, 500));
            m.pins.push(request_pin(name, at.clone()));
            m.placed.get_or_insert_default().shapes.push(at);
            nodes.push(pin(name, name, NativeArea::OFF));
            segments.push(segment(
                &format!("pull_{name}"),
                "m4",
                "v",
                name,
                RIGHT,
                500,
                false,
            ));
        }
        let island = rect(16580, -500, 17180, 500);
        m.placed
            .get_or_insert_default()
            .shapes
            .push(shape("m5", "y", island));
        m.placed.get_or_insert_default().extent =
            buffa::MessageField::some(rect(-500, -500, 21500, 500));
        objects(&mut m).push(open_object(
            "island",
            "y",
            (16580, -500, 17180, 500),
            &["m5"],
            &[("m5", 510)],
        ));
        // The end pads' room released, so that only the pad's space is at
        // issue.
        m.stated.push(Statement {
            kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
                nets: vec!["x".into()],
                layers: vec!["m5".into()],
                at: vec!["v".into()],
                why: "the pad's space alone".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        let g = graph(&mut m);
        g.nodes.extend(nodes);
        g.withins.extend(withins);
        g.segments.extend(segments);
        let d = drawn(&m);
        assert_eq!(16580 - right_of(&d, "v", "m5"), 600);
    }

    #[test]
    fn a_via_keeps_the_arrays_space_from_a_cells_cuts_drawn_before() {
        // On gf180mcuD, a row of cells' bound that stands for m1 and via1,
        // its cell's m2 objects of their own, and the cell's 4 x 4 array of via1 at
        // the arrays' space, 0.36 um (V1.2b), flush with the bound's left
        // edge, among the shapes drawn before the routing, as the drawing
        // step gives a placed cell's shapes (`Snapshot.shapes`). A via1 of
        // the parent's beside the bound keeps the cut's space, 0.26 um, from
        // it by the order; within the decks' reach of the array, 0.4 um, its
        // two cuts, at the cut's space, would join it, an array whose cuts
        // stand under its space, so the arrays' rule, which reads the cell's
        // cuts among those drawn before, holds them past the reach, by a
        // grid step: they stand 0.405 um left of the array. The bound needs
        // no space of its own on via1 for it (rows/instances.rs's
        // `bound_spaces`).
        let mut m = beside_bound("gf180mcuD", "m1", "m2", &["m1", "via1"], &[]);
        let via1 = request_testing::descriptor("gf180mcuD")
            .layout
            .cuts
            .iter()
            .find(|c| c.name == "via1")
            .expect("via1")
            .clone();
        let (size, space) = (via1.size_nm, via1.array_space_nm);
        assert_eq!((size, space, via1.space_nm), (260, 360, 260));
        let placed = m.placed.get_or_insert_default();
        for i in 0..4 {
            for j in 0..4 {
                let (x, y) = (200 + i * (size + space), -1000 + j * (size + space));
                placed
                    .shapes
                    .push(shape("via1", "X1/n", rect(x, y, x + size, y + size)));
            }
        }
        let reach = via1.array_reach_nm;
        assert_eq!(reach, 400);
        assert_eq!(right_of(&drawn(&m), "vp", "via1"), 200 - reach - 5);
    }
}

/// The routing over a row of cells (decisions/routing.md, "A row of cells
/// places the schematic's instances ..."): on testdata/cells.txtpb's row on
/// sky130A, its cells' boxes X1's, -5000 to -1000 across, and X2's, 1000 to
/// 5000, both 0 to 4000 up. The lowering holds no metal of the routing's off
/// a cell's box: a parent routes over a block on `m1` to `m5`, where its
/// fill gives way, and its own shapes there are objects of their own
/// (proposals/done/fill_under_parents.md, step 2).
mod over_cells {
    use super::withins::{bare, box_of, drawn, first_of};
    use super::*;
    use request_testing::graph::boundary::Side;
    use request_testing::graph::pin::NativeArea;
    use request_testing::{boundary, pin, request_pin, shape, via, with_cells};

    /// `bare`'s request of n, vss and a, with the row of cells and a column
    /// `c` of n on `layer`, from a pin `q` below the row up to a pin `p`
    /// above it, each 600 nm tall and from `x0` to `x1` across, which hold
    /// the column's ends within them.
    fn column(layer: &str, x0: i64, x1: i64) -> lowering::Request {
        let mut m = bare(&["n", "vss", "a"]);
        with_cells(&mut m);
        m.pins.push(request_pin(
            "p",
            shape(layer, "n", rect(x0, 5000, x1, 5600)),
        ));
        m.pins.push(request_pin(
            "q",
            shape(layer, "n", rect(x0, -1600, x1, -1000)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
        ]);
        g.segments.push(segment("c", layer, "q", "p", UP, 0, false));
        m
    }

    /// The refusal that `found` is, as its text in full.
    fn refusal(found: Result<Lowered, Stopped>) -> String {
        let Err(Stopped::Failed(failure)) = &found else {
            panic!("a refusal: {found:?}");
        };
        format!("{failure:?}")
    }

    /// `m` with a placed block's matched group in X1, X1/M1+M2, which asks
    /// for no unrelated conductors: M1's gate under X1's pin a; M2's
    /// elsewhere in X1; their nets in the layout's names, of which a is
    /// none.
    fn with_x1_group(m: &mut lowering::Request) {
        let member = |name: &str, at: cell_rust_proto::ledare::Rect| placed::MatchedMember {
            member: name.into(),
            nets: vec!["X1/d".into(), "X1/g".into(), "vss".into()],
            instance: "X1".into(),
            row: "cells".into(),
            channels: vec![at],
            ..Default::default()
        };
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        rows.matched_groups.push(placed::MatchedGroup {
            group: "X1/M1+M2".into(),
            members: vec!["X1/M1".into(), "X1/M2".into()],
            no_unrelated_conductors: true,
            equal_metal_coverage: false,
            held: vec![
                member("X1/M1", rect(-3100, 2100, -2900, 2300)),
                member("X1/M2", rect(-4500, 1000, -4300, 1200)),
            ],
            ..Default::default()
        });
    }

    #[test]
    fn a_path_same_metal_none_over_the_childs_own_metal_is_a_conflict_that_names_its_places() {
        // X1's own m1 over X1/M1's gate, which moves with it in the row of
        // cells, and the layout's statement of the same metal over X1's
        // group by its members' paths, at "none": no routing can keep that
        // metal off, so the lowering's solve can't hold, its conflict's row
        // naming the row of cells' bound and the statement, which the
        // diagram places, as a refusal can't be.
        let mut m = column("m2", -900, 900);
        with_x1_group(&mut m);
        let over = shape("m1", "X1/d", rect(-3050, 2150, -2950, 2250));
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        rows.matched_groups[0].equal_metal_coverage = true;
        let index = i32::try_from(rows.shapes.len()).expect("an index");
        rows.shapes.push(over.clone());
        rows.owners.push(placed::Owner {
            shape: index,
            row: "cells".into(),
            ..Default::default()
        });
        m.placed.get_or_insert_default().shapes.push(over);
        graph(&mut m)
            .same_metals
            .push(request_testing::graph::SameMetal {
                name: "same_metal(X1/M1, X1/M2)".into(),
                members: vec!["X1/M1".into(), "X1/M2".into()],
                coverage: request_testing::graph::same_metal::Coverage::NONE.into(),
                ..Default::default()
            });
        let text = refusal(first_of(&m));
        assert!(
            text.contains("Constraint")
                && text.contains("a shape (m1, X1/d) at")
                && text.contains("X1/M1's gate at x = -3.1 to -2.9 um, in X1 of row.cells")
                && text.contains("names: [\"row.cells\", \"same_metal(X1/M1, X1/M2)\"]"),
            "{text}"
        );
    }

    #[test]
    fn a_column_that_its_pins_hold_across_a_cell_lowers_over_it() {
        // The column of n on m2, its pins' windows from -4200 to -3800,
        // within X1's box, crosses X1 from below the row to above it, where
        // no shape of the cell's contests it: the lowering draws it there,
        // as a parent's metal over a block, whose fill gives way to it.
        let (x0, _, x1, _) = box_of(&drawn(&column("m2", -4200, -3800)), "c", "m2");
        assert!(-4200 <= x0 && x1 <= -3800, "{x0} {x1}");
    }

    #[test]
    fn a_column_that_could_stand_beside_the_cells_stands_where_the_tie_break_puts_it() {
        // The column of n on m2, its pins' windows from -4200 to 6000: its
        // place across is the tie-break's, the least that its windows let
        // it stand at, over X1, as no order keeps it off the row of cells.
        let (x0, _, _, _) = box_of(&drawn(&column("m2", -4200, 6000)), "c", "m2");
        assert_eq!(x0, -4200);
    }

    #[test]
    fn a_via_up_from_a_cells_pin_lowers_with_its_pads_over_the_cell() {
        // X1's pin a on m2, -3200 to -2800 by 2000 to 2400: a via at it up
        // to m3, its m2 pad within the pin, and a column on m3 from it up
        // to the cell's top edge, over X1. And from X1's vss rail on m1 up
        // to m3, its m2 pad over X1, beside no pin of its on m2.
        for (from, bottom) in [("cells.X1.a", "m2"), ("cells.X1.vss", "m1")] {
            let mut m = bare(&["vss", "a"]);
            with_cells(&mut m);
            let g = graph(&mut m);
            g.nodes.extend([
                pin("pa", from, NativeArea::OFF),
                via("v", bottom, "m3", Some("pa"), None),
                boundary("top", "m3", Side::TOP),
            ]);
            g.segments
                .push(segment("up", "m3", "v", "top", UP, 0, false));
            let d = drawn(&m);
            let (x0, _, x1, _) = box_of(&d, "v", "m2");
            assert!(-5000 <= x0 && x1 <= -1000, "{from}: {x0} {x1}");
        }
    }

    /// `m`'s X2 drawn as X1 is, its vss rail pin along its bottom, 1000 to
    /// 5000 by 0 to 340, lying across.
    fn lying(m: &mut lowering::Request) {
        let at = rect(1000, 0, 5000, 340);
        let rows = m
            .placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default();
        for c in &mut rows.rows[0].contacts {
            if c.name == "cells.X2.vss" {
                c.shape.get_or_insert_default().rect = buffa::MessageField::some(at.clone());
                c.region = buffa::MessageField::some(at.clone());
                c.upright = false;
            }
        }
        for p in rows.pins.iter_mut().chain(m.pins.iter_mut()) {
            if p.name == "cells.X2.vss" {
                p.shape.get_or_insert_default().rect = buffa::MessageField::some(at.clone());
            }
        }
        let objects = rows
            .objects
            .iter_mut()
            .chain(m.objects.get_or_insert_default().objects.iter_mut());
        for o in objects {
            if o.name == "native.cells.X2.vss" {
                o.rect = buffa::MessageField::some(at.clone());
            }
        }
    }

    #[test]
    fn a_cells_rail_continued_to_the_next_cells_crosses_the_seam() {
        // X1's vss rail continued from its right end to a pin of X2's,
        // both along their cells' bottoms on m1, which the cells fill: the
        // wire stands on X1's rail over X1, on X2's over X2, and in the
        // seam between, on no cell.
        let mut m = bare(&["vss", "a"]);
        with_cells(&mut m);
        lying(&mut m);
        let g = graph(&mut m);
        g.nodes.extend([
            pin("r1", "cells.X1.vss", NativeArea::OFF),
            pin("r2", "cells.X2.vss", NativeArea::OFF),
        ]);
        g.segments
            .push(segment("s", "m1", "r1", "r2", RIGHT, 0, true));
        let (x0, y0, x1, y1) = box_of(&drawn(&m), "s", "m1");
        assert!(
            x0 < -1000 && 1000 < x1 && (y0, y1) == (0, 340),
            "{x0} {y0} {x1} {y1}"
        );
    }

    #[test]
    fn opposing_straps_on_a_default_height_rail_lower_while_same_side_stay_spaced() {
        // A 360 nm tap rail on gf180mcuD (m1 width 230 -> 240 nm, space
        // 230 nm): opposing vertical straps cannot separate in y inside the
        // rail (360 < 240 + 240 + 230), and at 0, 100, and 300 nm x offsets
        // they cannot separate in x either. All three lower cleanly through
        // the full pipeline (open_orders, solve, realization, proofs::lacks),
        // with no `$pad_join` fill between them because the rail covers their
        // region. Two same-side straps from above remain separated by m1
        // space: refused when pinned 70 nm apart, and spaced >= 230 nm apart
        // when their pins allow movement.
        use request_testing::graph::segment::Direction::{self, DOWN, LEFT};
        use request_testing::{descriptor, rail_rows, request_pin, shape};
        type ContactSpec<'a> = (&'a str, [i64; 4]);
        type StrapSpec<'a> = (&'a str, &'a str, &'a str, Direction);
        let build = |contacts: &[ContactSpec<'_>], straps: &[StrapSpec<'_>]| {
            let mut m = bare(&["vss"]);
            m.rules = buffa::MessageField::some(descriptor("gf180mcuD"));
            rail_rows(&mut m, -180, 180);
            let rail_shape = shape("m1", "vss", rect(-1000, -180, 1000, 180));
            m.placed.get_or_insert_default().shapes.push(rail_shape);
            for &(cname, [x0, y0, x1, y1]) in contacts {
                let s = shape("m1", "vss", rect(x0, y0, x1, y1));
                m.pins.push(request_pin(cname, s.clone()));
                m.placed.get_or_insert_default().shapes.push(s);
                graph(&mut m).nodes.push(pin(cname, cname, NativeArea::OFF));
            }
            for &(sname, from, rpin, dir) in straps {
                graph(&mut m)
                    .nodes
                    .push(pin(rpin, "tap.rail", NativeArea::OFF));
                graph(&mut m)
                    .segments
                    .push(segment(sname, "m1", from, rpin, dir, 0, false));
            }
            m
        };
        // Opposing straps: aligned (0 nm), overlapping (100 nm), and facing
        // across a 70 nm horizontal gap (300 nm) — all lower cleanly.
        for dx in [0, 100, 300] {
            let m = build(
                &[
                    ("c_top", [0, 800, 230, 1200]),
                    ("c_bot", [dx, -1200, dx + 230, -800]),
                ],
                &[
                    ("s_top", "c_top", "r_top", DOWN),
                    ("s_bot", "c_bot", "r_bot", UP),
                ],
            );
            let d = drawn(&m);
            let (tx0, ty0, tx1, _) = box_of(&d, "s_top", "m1");
            let (bx0, _, bx1, by1) = box_of(&d, "s_bot", "m1");
            assert_eq!((tx0, tx1), (0, 230), "dx={dx}");
            assert_eq!((bx0, bx1), (dx, dx + 230), "dx={dx}");
            assert!(ty0 >= -180 && by1 <= 180, "dx={dx}: ty0={ty0} by1={by1}");
            assert!(
                !d.shapes.iter().any(|s| s.owner.starts_with("$pad_join")),
                "dx={dx}: rail covers the junction so no fill is emitted"
            );
        }
        // Same-side straps pinned 70 nm apart in x (300 - 230 < 230 nm):
        // must fail with an unproven separation or constraint conflict
        // (not treated as one conductor, and not an unrelated refusal).
        let crowded = build(
            &[
                ("c_top1", [0, 800, 230, 1200]),
                ("c_top2", [300, 800, 530, 1200]),
            ],
            &[
                ("s_top1", "c_top1", "r_top1", DOWN),
                ("s_top2", "c_top2", "r_top2", DOWN),
            ],
        );
        match first_of(&crowded) {
            Err(Stopped::Failed(f))
                if matches!(f.as_ref(), Failure::Unproven(_) | Failure::Constraint(_)) => {}
            other => panic!("same-side straps 70 nm apart must fail separation: {other:?}"),
        }

        // Thin sky130A m1 cell rail (230 nm < 280 nm m1.3a wide_space):
        // opposing straps pinned 135 nm apart in x (220 to 355, overlapping
        // in y inside the rail) must NOT be exempted and must fail separation,
        // while a 280 nm rail (== wide_space) lowers cleanly.
        let thin_or_ok = |rail_top: i64| {
            let mut m = bare(&["vss"]);
            rail_rows(&mut m, 0, rail_top);
            let rail_shape = shape("m1", "vss", rect(0, 0, 1000, rail_top));
            m.placed.get_or_insert_default().shapes.push(rail_shape);
            for (cname, r) in [
                ("c_top", rect(0, 800, 220, 1200)),
                ("c_bot", rect(355, -1200, 495, -800)),
            ] {
                let s = shape("m1", "vss", r);
                m.pins.push(request_pin(cname, s.clone()));
                m.placed.get_or_insert_default().shapes.push(s);
                graph(&mut m).nodes.push(pin(cname, cname, NativeArea::OFF));
            }
            graph(&mut m).nodes.extend([
                pin("r_top", "tap.rail", NativeArea::OFF),
                pin("r_bot", "tap.rail", NativeArea::OFF),
            ]);
            graph(&mut m).segments.extend([
                segment("s_top", "m1", "c_top", "r_top", DOWN, 220, false),
                segment("s_bot", "m1", "c_bot", "r_bot", UP, 140, false),
            ]);
            m
        };
        match first_of(&thin_or_ok(230)) {
            Err(Stopped::Failed(f))
                if matches!(f.as_ref(), Failure::Unproven(_) | Failure::Constraint(_)) => {}
            other => panic!("230 nm thin sky130A rail must keep separation check: {other:?}"),
        }
        let d_ok = drawn(&thin_or_ok(280));
        assert_eq!(box_of(&d_ok, "s_top", "m1").0, 0);
        assert_eq!(box_of(&d_ok, "s_bot", "m1").0, 355);
        // Same-side straps with room to move in x: must be kept >= 230 nm apart.
        let movable = build(
            &[
                ("c_top1", [0, 800, 800, 1200]),
                ("c_top2", [0, 800, 800, 1200]),
            ],
            &[
                ("s_top1", "c_top1", "r_top1", DOWN),
                ("s_top2", "c_top2", "r_top2", DOWN),
            ],
        );
        let d = drawn(&movable);
        let (ax0, _, ax1, _) = box_of(&d, "s_top1", "m1");
        let (bx0, _, bx1, _) = box_of(&d, "s_top2", "m1");
        let x_gap = (bx0 - ax1).max(ax0 - bx1);
        assert!(
            x_gap >= 230,
            "same-side straps must stay spaced: gap={x_gap}"
        );

        // Upright rail pin (sky130A, 340 nm wide, m1 width 140 nm, space
        // 140 nm -> 140 + 140 + 140 = 420 > 340): opposing horizontal straps
        // lower cleanly both aligned (dy = 0) and offset (dy = 100).
        for dy in [0, 100] {
            let mut m = bare(&["vss"]);
            let rail_shape = shape("m1", "vss", rect(-170, -1000, 170, 1000));
            *m.placed
                .get_or_insert_default()
                .native_rows
                .get_or_insert_default() = placed::Rows {
                rows: vec![placed::Row {
                    name: "cells".into(),
                    envelope: buffa::MessageField::some(rect(-170, -1000, 170, 1000)),
                    contacts: vec![placed::Contact {
                        name: "cells.X.vss".into(),
                        shape: buffa::MessageField::some(rail_shape.clone()),
                        region: buffa::MessageField::some(rect(-170, -1000, 170, 1000)),
                        kind: buffa::EnumValue::from(placed::contact::Kind::RAIL),
                        upright: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            };
            m.pins.push(request_pin("cells.X.vss", rail_shape.clone()));
            m.placed.get_or_insert_default().shapes.push(rail_shape);
            for (cname, (x0, y0, x1, y1)) in [
                ("c_l", (-1000, 0, -600, 140)),
                ("c_r", (600, dy, 1000, dy + 140)),
            ] {
                let s = shape("m1", "vss", rect(x0, y0, x1, y1));
                m.pins.push(request_pin(cname, s.clone()));
                m.placed.get_or_insert_default().shapes.push(s);
                graph(&mut m).nodes.push(pin(cname, cname, NativeArea::OFF));
            }
            graph(&mut m).nodes.extend([
                pin("r_l", "cells.X.vss", NativeArea::OFF),
                pin("r_r", "cells.X.vss", NativeArea::OFF),
            ]);
            graph(&mut m).segments.extend([
                segment("s_l", "m1", "c_l", "r_l", RIGHT, 0, false),
                segment("s_r", "m1", "c_r", "r_r", LEFT, 0, false),
            ]);
            let d = drawn(&m);
            let (_, _, lx1, _) = box_of(&d, "s_l", "m1");
            let (rx0, _, _, _) = box_of(&d, "s_r", "m1");
            assert!(lx1 <= 170 && rx0 >= -170, "dy={dy}: lx1={lx1} rx0={rx0}");
        }
    }
}

/// The lowering's generalized primitives end to end
/// (proposals/done/lowering_construction_choices.md, step 1): a wire's far end
/// past a free end of its run, a landing on its via's top, and a copper
/// group, each drawn, its refusals in the request's words, and the graph
/// that states none of them drawn as before.
mod construction_primitives {
    use super::*;
    use geometry::{Rect as GeometryRect, union_area};
    use request_testing::graph::boundary::Side;
    use request_testing::graph::cover_edge::Side as Edge;
    use request_testing::graph::segment::Direction::DOWN;
    use request_testing::graph::{self, pin::NativeArea};
    use request_testing::{boundary, descriptor, pin, request_pin, shape, via};

    /// gf180mcuD's m2 area, the least that a piece of it holds.
    const M2_AREA: i128 = 144_400;

    /// A pin of the request's by its name and its rectangle's edges.
    type Placed<'a> = (&'a str, (i64, i64, i64, i64));

    /// A first request on gf180mcuD of a module of nets x and y, its port x,
    /// with m1 pins of x at `pins`, each its name and rectangle, and no rows.
    fn request_of(pins: &[Placed]) -> lowering::Request {
        use circuit_rust_proto::ledare::{Netlist, Port, module, port};
        let mut m = lowering::Request {
            rules: buffa::MessageField::some(descriptor("gf180mcuD")),
            completion: lowering::request::Completion::RULE.into(),
            ..Default::default()
        };
        let circuit = m.circuit.get_or_insert_default();
        circuit.name = "primitives".into();
        let module = circuit.module.get_or_insert_default();
        module.name = "primitives".into();
        module.kind = module::Kind::MANUFACTURABLE.into();
        module.ports.push(Port {
            name: "x".into(),
            direction: port::Direction::INOUT.into(),
            ..Default::default()
        });
        module.body = Some(module::Body::Netlist(Box::new(Netlist {
            nets: vec!["x".into(), "y".into()],
            ..Default::default()
        })));
        for &(name, (x0, y0, x1, y1)) in pins {
            m.pins
                .push(request_pin(name, shape("m1", "x", rect(x0, y0, x1, y1))));
        }
        m.placed.get_or_insert_default();
        m.objects.get_or_insert_default();
        m
    }

    fn first_of(m: &lowering::Request) -> Result<Lowered, Stopped> {
        first(&request(m), Limits::DEFAULT, &mut Vec::new())
    }

    fn drawn(m: &lowering::Request) -> lowering::Drawn {
        let found = first_of(m);
        let Ok(Lowered::Drawn(d)) = found else {
            panic!("a drawing: {found:?}");
        };
        messages::drawn_message(&d)
    }

    /// The request's refusal of `m`, in its words.
    fn refusal(m: &lowering::Request) -> String {
        outcome(first_of(m)).0
    }

    fn box_of(d: &lowering::Drawn, owner: &str, layer: &str) -> GeometryRect {
        let s = d
            .shapes
            .iter()
            .find(|s| s.owner == owner && s.shape.layer == layer)
            .unwrap_or_else(|| panic!("{owner}'s shape on {layer}"));
        let r = &s.shape.rect;
        GeometryRect::new(r.x0, r.y0, r.x1, r.y1)
    }

    fn point(d: &lowering::Drawn, name: &str) -> (i64, i64) {
        let p = d
            .points
            .iter()
            .find(|p| p.name == name)
            .unwrap_or_else(|| panic!("{name}'s point"));
        (p.x, p.y)
    }

    /// The area of the union of the drawing's shapes of `owners` on `layer`.
    fn area_of(d: &lowering::Drawn, owners: &[&str], layer: &str) -> i128 {
        let rects: Vec<GeometryRect> = owners.iter().map(|o| box_of(d, o, layer)).collect();
        union_area(&rects).expect("an area")
    }

    /// A pin p of x, an m1 rectangle as wide as via1's m1 pad, so that the
    /// via at it, vp, stands at x = 0; from vp, the m2 wire w right to the
    /// junction j, held at most `most` nm from vp across x; the wire allowed
    /// past j where `overhang`.
    fn short_wire(most: i64, overhang: bool) -> lowering::Request {
        let mut m = request_of(&[("p", (-130, -400, 130, 400))]);
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            via("vp", "m1", "m2", Some("p"), None),
            junction("j", "m2", false),
        ];
        let mut w = segment("w", "m2", "vp", "j", RIGHT, 0, false);
        w.end_overhang = overhang;
        g.segments.push(w);
        g.distances.push(graph::Distance {
            name: "d".into(),
            first: "vp".into(),
            second: "j".into(),
            most,
            ..Default::default()
        });
        m
    }

    #[test]
    fn a_short_wire_meets_its_area_past_its_free_end() {
        // Held within 100 nm of vp, j leaves w too short for m2's area with
        // vp's pad: no layout of the plain graph holds.
        assert_eq!(refusal(&short_wire(100, false)), "conflict");
        // Allowed past j, the wire stands past it, as far as the area asks
        // and no further, and j as far from vp as the distance lets it.
        let d = drawn(&short_wire(100, true));
        let (vp, j) = (point(&d, "vp"), point(&d, "j"));
        assert_eq!(j.0 - vp.0, 100);
        let wire = box_of(&d, "w", "m2");
        assert_eq!(
            (wire.x0, wire.y0, wire.y1),
            (vp.0 - 140, vp.1 - 140, vp.1 + 140)
        );
        assert!(wire.x1 > j.0 + 140, "past j: {wire:?}, j at {j:?}");
        assert!(area_of(&d, &["w", "vp"], "m2") >= M2_AREA);
        let shorter = GeometryRect::new(wire.x0, wire.y0, wire.x1 - 5, wire.y1);
        assert!(
            union_area(&[shorter, box_of(&d, "vp", "m2")]).expect("an area") < M2_AREA,
            "no further than the area asks: {wire:?}"
        );
        // Where the distance leaves room, the far end stays at j: the
        // drawing is the plain graph's, shape for shape.
        let plain = drawn(&short_wire(400, false));
        let free = drawn(&short_wire(400, true));
        assert_eq!(plain.shapes, free.shapes);
        assert_eq!(plain.points, free.points);
        let wire = box_of(&free, "w", "m2");
        assert_eq!(wire.x1, point(&free, "j").0 + 140);
    }

    #[test]
    fn a_wire_s_far_end_is_kept_apart_and_exported_as_its_wire() {
        // The pin of x, w's run exported, is drawn to w's far end.
        let mut m = short_wire(100, true);
        graph(&mut m).exports.push(graph::Export {
            net: "x".into(),
            segment: "w".into(),
            run: true,
            ..Default::default()
        });
        let d = drawn(&m);
        let wire = box_of(&d, "w", "m2");
        let pins: Vec<GeometryRect> = d
            .pins
            .iter()
            .map(|p| {
                let r = &p.shape.rect;
                GeometryRect::new(r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        assert_eq!(pins, [wire]);
    }

    #[test]
    fn the_orders_keep_another_net_from_a_wire_s_far_end() {
        // A pin s of y right of p, wide, from 600 to 2500 nm, as high as
        // p, and the via vs at it with its m2 wire up to k: vs stands as far
        // left as the orders that the lowering completes let it, which keep
        // its pad on m2 from w's far end, past j, as from w's wire. Were the
        // far end left out, the solve would stand vs nearer, where the proof
        // lacks the space.
        let mut m = short_wire(100, true);
        m.pins.push(request_pin(
            "s",
            shape("m1", "y", rect(600, -400, 2500, 400)),
        ));
        let g = graph(&mut m);
        g.nodes.extend([
            pin("s", "s", NativeArea::OFF),
            via("vs", "m1", "m2", Some("s"), None),
            junction("k", "m2", false),
        ]);
        g.segments
            .push(segment("ys", "m2", "vs", "k", UP, 0, false));
        let d = drawn(&m);
        let (wire, pad) = (box_of(&d, "w", "m2"), box_of(&d, "vs", "m2"));
        let j = point(&d, "j");
        assert!(wire.x1 > j.0 + 140, "past j: {wire:?}");
        assert!(pad.x0 - wire.x1 >= 280, "{wire:?} {pad:?}");
    }

    #[test]
    fn a_wire_stands_past_no_pinned_end() {
        // vp stands at the pin p: its end there is no free end.
        let mut m = short_wire(100, true);
        graph(&mut m).segments[0].start_overhang = true;
        assert_eq!(
            refusal(&m),
            "refused REQUEST: w: a wire stands past its end only at a free end of its straight \
             run, a via or a junction that ends no other segment of m2 and that nothing else \
             holds; p is a pin, where vp stands"
        );
    }

    /// A pin p of x above the m2 track w, from the boundary e at the cell's
    /// left edge right to the junction jr; L, a via from m1 to m2, on w
    /// between e and jr, its track's layer `layer`, reached by p's escape on
    /// m1, ep, down from p. A wire to the cell's edge is as long as the edge
    /// makes it, so the wire length pulls on none of w, and jr stands as far
    /// left as L and the area of w's run let it.
    fn landed(layer: &str) -> lowering::Request {
        let mut m = request_of(&[("p", (-115, 600, 115, 1400))]);
        let mut landing = via("L", "m1", "m2", None, Some(("e", "jr")));
        if let Some(Kind::Via(l)) = &mut landing.kind {
            l.on.get_or_insert_default().layer = layer.into();
        }
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            landing,
            boundary("e", "m2", Side::LEFT),
            junction("jr", "m2", false),
        ];
        g.segments = vec![
            segment("ep", "m1", "p", "L", DOWN, 0, false),
            segment("w", "m2", "e", "jr", RIGHT, 0, false),
        ];
        m
    }

    #[test]
    fn a_via_lands_on_a_track_of_its_top_between_a_boundary_and_a_junction() {
        let d = drawn(&landed("m2"));
        let (landing, e, jr) = (point(&d, "L"), point(&d, "e"), point(&d, "jr"));
        // On the track's line, between its ends.
        assert_eq!((landing.1, jr.1), (e.1, e.1));
        assert!(
            e.0 <= landing.0 && landing.0 <= jr.0,
            "{e:?} {landing:?} {jr:?}"
        );
        // It makes p's connection to w alone, so the census gives it room
        // for a second cut, which it takes.
        let cuts: Vec<GeometryRect> = d
            .shapes
            .iter()
            .filter(|s| s.owner == "L" && s.shape.layer == "via1")
            .map(|s| {
                let r = &s.shape.rect;
                GeometryRect::new(r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        // Its m2 pad is the track's metal, which meets the area: the cuts'
        // enclosure alone, gf180mcuD's 10 nm on the sides and 60 at the
        // ends, on the track's metal.
        let pad = box_of(&d, "L", "m2");
        let track = box_of(&d, "w", "m2");
        let held = GeometryRect::bounding(cuts.iter().copied()).expect("its cuts");
        let grown = (
            (pad.x1 - pad.x0) - (held.x1 - held.x0),
            (pad.y1 - pad.y0) - (held.y1 - held.y0),
        );
        assert!(matches!(grown, (120, 20) | (20, 120)), "{pad:?} {held:?}");
        assert!(pad.overlaps(&track), "{pad:?} {track:?}");
        assert!(
            union_area(&[track]).expect("an area") >= M2_AREA,
            "{track:?}"
        );
        // Its m1 pad, where p's escape ends.
        assert!(box_of(&d, "L", "m1").overlaps(&box_of(&d, "ep", "m1")));
        // The track's layer is the via's bottom or its top, and its ends
        // must reach it.
        assert_eq!(
            refusal(&landed("m3")),
            "refused REQUEST: L: lands on a track of m3, which is neither its bottom, m1, nor \
             its top, m2"
        );
        assert_eq!(
            refusal(&landed("")),
            "refused REQUEST: L: lands on a track of m1, which e doesn't reach"
        );
    }

    #[test]
    fn a_landing_that_names_its_bottom_is_drawn_as_one_that_names_none() {
        // A second landing, M, from m2 to m3 on the same track, its m3 wire
        // up to k: its track's layer named, its bottom, or left out.
        let with = |layer: &str| {
            let mut m = landed("m2");
            let mut landing = via("M", "m2", "m3", None, Some(("e", "jr")));
            if let Some(Kind::Via(l)) = &mut landing.kind {
                l.on.get_or_insert_default().layer = layer.into();
            }
            let g = graph(&mut m);
            g.nodes.push(landing);
            g.nodes.push(junction("k", "m3", false));
            g.segments.push(segment("up", "m3", "M", "k", UP, 0, false));
            drawn(&m)
        };
        let (named, unnamed) = (with("m2"), with(""));
        assert_eq!(named.shapes, unnamed.shapes);
        assert_eq!(named.points, unnamed.points);
    }

    /// Pins p above and q below, 150 nm apart across x, each an m1
    /// rectangle as wide as m1's least width; p's escape ep down to the turn
    /// t, the piece from t right to the via v, and q's escape eq up to v, all
    /// of m1, and v's m2 wire w right to the junction jw; with `groups`.
    fn reached(groups: Vec<graph::CopperGroup>) -> lowering::Request {
        let mut m = request_of(&[
            ("p", (-115, 600, 115, 1400)),
            ("q", (35, -1400, 265, -600)),
            ("r", (3000, -400, 3230, 400)),
        ]);
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            pin("r", "r", NativeArea::OFF),
            junction("t", "m1", false),
            via("v", "m1", "m2", None, None),
            junction("jw", "m2", false),
            junction("jr", "m1", false),
        ];
        g.segments = vec![
            segment("ep", "m1", "p", "t", DOWN, 0, false),
            segment("piece", "m1", "t", "v", RIGHT, 0, false),
            segment("eq", "m1", "q", "v", UP, 0, false),
            segment("w", "m2", "v", "jw", RIGHT, 0, false),
            segment("rs", "m1", "r", "jr", UP, 0, false),
        ];
        g.copper_groups = groups;
        m
    }

    fn edge(member: &str, side: Edge) -> graph::CoverEdge {
        graph::CoverEdge {
            member: member.into(),
            side: side.into(),
            ..Default::default()
        }
    }

    /// The group of p's and q's escapes, the piece and v's m1 pad, with the
    /// cover that t owns from ep's outer edge and end to v's pad's far
    /// edges, the piece's area waived.
    fn joined() -> graph::CopperGroup {
        graph::CopperGroup {
            name: "g".into(),
            net: "x".into(),
            layer: "m1".into(),
            members: ["ep", "piece", "eq", "v"].map(String::from).to_vec(),
            covers: vec![graph::CoverRect {
                owner: "t".into(),
                left: buffa::MessageField::some(edge("ep", Edge::LEFT)),
                bottom: buffa::MessageField::some(edge("ep", Edge::BOTTOM)),
                right: buffa::MessageField::some(edge("v", Edge::RIGHT)),
                top: buffa::MessageField::some(edge("v", Edge::TOP)),
                ..Default::default()
            }],
            area_waived: vec!["piece".into()],
            ..Default::default()
        }
    }

    #[test]
    fn a_copper_group_draws_one_conductor_with_its_cover_and_waived_piece() {
        // Unjoined, the escapes and v's pad, 150 nm apart, stand nearer than
        // m1's space: no layout of the plain graph holds.
        assert_ne!(outcome(first_of(&reached(vec![]))).0, "drawn");
        let d = drawn(&reached(vec![joined()]));
        let (t, v) = (point(&d, "t"), point(&d, "v"));
        assert_eq!((t.0, v.0), (0, 150));
        assert_eq!(t.1, v.1);
        // The cover, t's, from ep's outer edge and its end at t to v's pad's
        // far edges, as the solve placed them.
        let (ep, pad) = (box_of(&d, "ep", "m1"), box_of(&d, "v", "m1"));
        let cover = GeometryRect::new(ep.x0, ep.y0, pad.x1, pad.y1);
        assert!(
            d.shapes.iter().any(|s| {
                let r = &s.shape.rect;
                s.owner == "t"
                    && s.shape.layer == "m1"
                    && GeometryRect::new(r.x0, r.y0, r.x1, r.y1) == cover
            }),
            "t's cover {cover:?} among {:?}",
            d.shapes
        );
        // The piece, 150 nm between its ends, takes its area from the group:
        // with its own, its run would need more than the pins leave it.
        let piece = box_of(&d, "piece", "m1");
        assert_eq!(piece.x1 - piece.x0, 150 + 230);
        let mut unwaived = joined();
        unwaived.area_waived.clear();
        assert_eq!(refusal(&reached(vec![unwaived])), "conflict");
    }

    #[test]
    fn a_copper_group_that_does_not_hold_together_is_refused() {
        let group = |edit: fn(&mut graph::CopperGroup)| {
            let mut g = joined();
            edit(&mut g);
            refusal(&reached(vec![g]))
        };
        assert_eq!(
            group(|g| g.net = "y".into()),
            "refused REQUEST: copper group g: ep is on x, not on the group's net, y"
        );
        assert_eq!(
            group(|g| g.layer = "m2".into()),
            "refused REQUEST: copper group g: its member ep is a segment of m1, not of m2"
        );
        // r's stub, of x, stands 3 um away, which nothing joins to ep.
        assert_eq!(
            group(|g| g.members.push("rs".into())),
            "refused REQUEST: copper group g: rs's shape on m1 isn't proved to overlap the \
             group's others, nor through them, in every placement and every way of the vias' \
             cuts, as one conductor's shapes do"
        );
        // A cover whose left edge is v's pad's right one and whose right edge
        // is ep's left one spans nothing.
        assert_eq!(
            group(|g| {
                let cover = &mut g.covers[0];
                cover.left = buffa::MessageField::some(edge("v", Edge::RIGHT));
                cover.right = buffa::MessageField::some(edge("ep", Edge::LEFT));
            }),
            "refused REQUEST: copper group g: its cover 0, owned by t, isn't proved to span \
             left to right in every placement: its edges, as the solve may place them, may \
             meet or cross"
        );
    }

    #[test]
    fn a_copper_group_cover_owned_by_a_choice_via_survives_realization() {
        // Assign the cover's owner to `v`, which has a cut choice (taking two
        // cuts on via1). Realization must replace `v`'s pads without dropping
        // the cover rectangle.
        let mut g = joined();
        g.covers[0].owner = "v".into();
        let d = drawn(&reached(vec![g]));
        let cuts = d
            .shapes
            .iter()
            .filter(|s| s.owner == "v" && s.shape.layer == "via1")
            .count();
        assert_eq!(cuts, 2, "v should take a cut choice: {:?}", d.shapes);
        let ep = box_of(&d, "ep", "m1");
        let v_pads: Vec<GeometryRect> = d
            .shapes
            .iter()
            .filter(|s| s.owner == "v" && s.shape.layer == "m1")
            .map(|s| {
                let r = &s.shape.rect;
                GeometryRect::new(r.x0, r.y0, r.x1, r.y1)
            })
            .collect();
        // Both v's chosen m1 pad and the cover (reaching left to ep.x0, far
        // left of v's pad) must be drawn.
        assert!(
            v_pads.len() >= 2 && v_pads.iter().any(|r| r.x0 == ep.x0 && r.y0 == ep.y0),
            "choice-via-owned cover dropped from drawn shapes (ep={ep:?}, v m1={v_pads:?})"
        );
    }

    #[test]
    fn a_copper_group_cover_owner_outside_the_group_does_not_bypass_separation() {
        // Vertical bar `rs` (same net `x`, pinned between `r1` and `r2` at
        // x=220..450, y=-1400..1400) overlaps `g`'s cover (which reaches right
        // to `v`'s m1 pad at x>=280) and is NOT a member of `g`. Naming `r1`
        // as `g`'s cover owner must NOT make `one_conductor` treat `rs` and
        // `g`'s cover as one conductor: lowering must refuse the unseparated
        // pair rather than drawing an illegal m1 overlap/gap.
        let mut m = request_of(&[
            ("p", (-115, 600, 115, 1400)),
            ("q", (35, -1400, 265, -600)),
            ("r1", (220, -1400, 450, -600)),
            ("r2", (220, 600, 450, 1400)),
        ]);
        let mut g_group = joined();
        g_group.covers[0].owner = "r1".into();
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            pin("q", "q", NativeArea::OFF),
            pin("r1", "r1", NativeArea::OFF),
            pin("r2", "r2", NativeArea::OFF),
            junction("t", "m1", false),
            via("v", "m1", "m2", None, None),
            junction("jw", "m2", false),
        ];
        g.segments = vec![
            segment("ep", "m1", "p", "t", DOWN, 0, false),
            segment("piece", "m1", "t", "v", RIGHT, 0, false),
            segment("eq", "m1", "q", "v", UP, 0, false),
            segment("w", "m2", "v", "jw", RIGHT, 0, false),
            segment("rs", "m1", "r1", "r2", UP, 0, false),
        ];
        g.copper_groups = vec![g_group];
        assert_ne!(
            outcome(first_of(&m)).0,
            "drawn",
            "cover owned by unproved same-net node r1 must not bypass separation against rs"
        );
    }

    #[test]
    fn an_unknown_access_envelope_with_an_overhang_is_refused_without_panicking() {
        let mut m = request_of(&[("p", (-115, 0, 115, 400))]);
        let g = graph(&mut m);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            via("v", "m1", "m2", None, None),
            junction("j", "m2", false),
        ];
        let mut seg = segment("w", "m2", "v", "j", RIGHT, 0, false);
        seg.end_overhang = true;
        g.segments = vec![segment("e", "m1", "p", "v", UP, 0, false), seg];
        g.accesses = vec![graph::NativeAccess {
            name: "acc".into(),
            pin: "p".into(),
            landing: "v".into(),
            side: buffa::EnumValue::from(graph::native_access::Side::UP),
            envelope: vec!["missing".into()],
            ..Default::default()
        }];
        let refused = refusal(&m);
        assert!(refused.starts_with("refused REQUEST:"), "{refused}");
    }

    #[test]
    fn a_top_layer_landing_reserves_end_pad_room_on_a_narrow_track() {
        // On gf180mcuD, a top-layer m1->m2 landing on a narrow m2 track can
        // sit at the junction end `jr`, where G13 draws an m2 end pad. The
        // lowering must reserve an m2 end room for `L` unless `no_end_pads`
        // releases it.
        let d = drawn(&landed("m2"));
        assert!(
            d.end_rooms
                .iter()
                .any(|o| o.owner == "L" && o.shape.layer == "m2"),
            "expected m2 end_room for top-layer landing L, got {:?}",
            d.end_rooms
        );
        let mut released = landed("m2");
        released
            .stated
            .push(statements_rust_proto::ledare::Statement {
                kind: Some(
                    statements_rust_proto::ledare::__buffa::oneof::statement::Kind::NoEndPads(
                        Box::new(cell_rust_proto::ledare::RelaxationStatement {
                            at: vec!["L".into()],
                            layers: vec!["m2".into()],
                            why: "released for test".into(),
                            ..Default::default()
                        }),
                    ),
                ),
                ..Default::default()
            });
        let d_released = drawn(&released);
        assert!(
            !d_released
                .end_rooms
                .iter()
                .any(|o| o.owner == "L" && o.shape.layer == "m2"),
            "no_end_pads should release L's m2 end_room: {:?}",
            d_released.end_rooms
        );

        // A top-layer single-cut landing on a track with an interior junction
        // branching vertically (400 nm wide m2 up from `jm`) can sit at `jm`,
        // where G13 pads across the 400 nm branch (±200 + 60 = ±260 nm in x).
        // The reserved m2 end_room must cover that G13 pad (plus 15 nm width
        // growth -> ±275 nm in x around L.x).
        let mut branched = request_of(&[("p", (-115, -1400, 115, -600))]);
        let mut landing = via("L", "m1", "m2", None, Some(("jl", "jr")));
        if let Some(Kind::Via(l)) = &mut landing.kind {
            l.on.get_or_insert_default().layer = "m2".into();
        }
        let g = graph(&mut branched);
        g.nodes = vec![
            pin("p", "p", NativeArea::OFF),
            landing,
            junction("jl", "m2", false),
            junction("jm", "m2", false),
            junction("jr", "m2", false),
            junction("jt", "m2", false),
            junction("jb", "m2", false),
        ];
        // Include a short opposite stub (`stub_down`) at the same interior
        // junction `jm`: it must not mask the 400 nm upward branch's G13
        // reservation.
        g.segments = vec![
            segment("ep", "m1", "p", "L", UP, 0, false),
            segment("w1", "m2", "jl", "jm", RIGHT, 0, false),
            segment("w2", "m2", "jm", "jr", RIGHT, 0, false),
            segment("branch", "m2", "jm", "jt", UP, 400, false),
            segment("stub_down", "m2", "jm", "jb", DOWN, 0, false),
        ];
        let mut single = statements_rust_proto::ledare::Statement {
            kind: Some(
                statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(
                    Box::default(),
                ),
            ),
            ..Default::default()
        };
        if let Some(statements_rust_proto::ledare::__buffa::oneof::statement::Kind::SingleCuts(s)) =
            &mut single.kind
        {
            s.nets = vec!["x".into()];
            s.why = Some("keep L single-cut to measure G13 branch pad reach".into());
        }
        branched.stated.push(single);
        let d_branch = drawn(&branched);
        let lx = point(&d_branch, "L").0;
        let room = d_branch
            .end_rooms
            .iter()
            .find(|o| o.owner == "L" && o.shape.layer == "m2")
            .expect("m2 end_room for interior-branch landing");
        let r = &room.shape.rect;
        // 400/2 + 60 (end_pad_reach) = 260 nm pad half-width; + 15 nm growth = 275 nm.
        assert!(
            r.x0 <= lx - 275 && r.x1 >= lx + 275,
            "m2 end_room {r:?} at L.x={lx} must cover ±275 nm for 400 nm interior branch"
        );
    }

    #[test]
    fn wide_metal_spacing_flows_through_copper_groups_and_landings() {
        // On gf180mcuD m5 (`WideStubs::Whole`), width > 10.005 um raises m5
        // space from 460 nm to 600 nm for every narrow stub merged with it.
        // Verify both a `Via.on` top-layer landing on a wide m5 track and a
        // `CopperGroup` joining a wide m5 plate to a narrow m5 stub propagate
        // the 600 nm wide-metal space so the solve and merged-geometry proof
        // both succeed cleanly.
        let wide_m5 = |with_copper: bool| {
            let mut m = request_of(&[]);
            let add_pin = |m: &mut lowering::Request,
                           name: &str,
                           layer: &str,
                           net: &str,
                           r: (i64, i64, i64, i64)| {
                let s = shape(layer, net, rect(r.0, r.1, r.2, r.3));
                m.pins.push(request_pin(name, s.clone()));
                m.placed.get_or_insert_default().shapes.push(s);
            };
            // Wide m5 plate of net `x` spanning y=-5050..5050 (width 10100 nm)
            // anchored by left/right pins `pl` and `pr`, plus an unrelated
            // `y` wire on m5 rising from an m4 pin `oy` whose left edge starts
            // 460 nm right of `stub` (legal at ordinary m5 space, illegal at
            // wide-metal 600 nm space). Tie-breaks pull `vy` to the left edge
            // of `oy`, so without wide-metal propagation `other` stands 460 nm
            // from `stub` and fails the merged-geometry proof.
            add_pin(&mut m, "pl", "m5", "x", (-16000, -5050, -5000, 5050));
            add_pin(&mut m, "pr", "m5", "x", (5000, -5050, 16000, 5050));
            add_pin(&mut m, "oy", "m4", "y", (600, 6200, 4000, 7200));
            add_pin(&mut m, "ptop", "m5", "x", (-220, 7200, 220, 7700));
            if with_copper {
                // Separate narrow m5 stub `stub` of net `x` (y=5200..7700)
                // joined to `plate` only through a copper group's cover.
                add_pin(&mut m, "pstub", "m5", "x", (-220, 5200, 220, 5640));
                let g = graph(&mut m);
                g.nodes = vec![
                    pin("pl", "pl", NativeArea::REQUIRED),
                    pin("pr", "pr", NativeArea::REQUIRED),
                    pin("pstub", "pstub", NativeArea::OFF),
                    pin("ptop", "ptop", NativeArea::OFF),
                    pin("oy", "oy", NativeArea::OFF),
                    via("vy", "m4", "m5", Some("oy"), None),
                    junction("joy", "m5", false),
                ];
                g.segments = vec![
                    segment("plate", "m5", "pl", "pr", RIGHT, 10100, false),
                    segment("stub", "m5", "pstub", "ptop", UP, 440, false),
                    segment("other", "m5", "vy", "joy", UP, 440, false),
                ];
                g.copper_groups = vec![graph::CopperGroup {
                    name: "wide_join".into(),
                    net: "x".into(),
                    layer: "m5".into(),
                    members: vec!["plate".into(), "stub".into()],
                    covers: vec![graph::CoverRect {
                        owner: "pstub".into(),
                        left: buffa::MessageField::some(edge("stub", Edge::LEFT)),
                        bottom: buffa::MessageField::some(edge("plate", Edge::BOTTOM)),
                        right: buffa::MessageField::some(edge("stub", Edge::RIGHT)),
                        top: buffa::MessageField::some(edge("stub", Edge::TOP)),
                        ..Default::default()
                    }],
                    ..Default::default()
                }];
            } else {
                // Top-layer m4->m5 landing `L` on the wide m5 `plate`, with a
                // narrow m5 stub rising from `L` to `ptop` (y=0..7700) facing
                // net `y`'s `other` at y=6500..7700.
                add_pin(&mut m, "p4", "m4", "x", (-220, -8000, 220, -7000));
                let mut landing = via("L", "m4", "m5", None, Some(("jl", "jr")));
                if let Some(Kind::Via(l)) = &mut landing.kind {
                    l.on.get_or_insert_default().layer = "m5".into();
                }
                let g = graph(&mut m);
                g.nodes = vec![
                    pin("pl", "pl", NativeArea::REQUIRED),
                    pin("pr", "pr", NativeArea::REQUIRED),
                    junction("jl", "m5", false),
                    junction("jr", "m5", false),
                    pin("p4", "p4", NativeArea::OFF),
                    landing,
                    pin("ptop", "ptop", NativeArea::OFF),
                    pin("oy", "oy", NativeArea::OFF),
                    via("vy", "m4", "m5", Some("oy"), None),
                    junction("joy", "m5", false),
                ];
                g.segments = vec![
                    segment("p0", "m5", "pl", "jl", RIGHT, 10100, false),
                    segment("plate", "m5", "jl", "jr", RIGHT, 10100, false),
                    segment("p1", "m5", "jr", "pr", RIGHT, 10100, false),
                    segment("feed", "m4", "p4", "L", UP, 0, false),
                    segment("stub", "m5", "L", "ptop", UP, 440, false),
                    segment("other", "m5", "vy", "joy", UP, 440, false),
                ];
            }
            m
        };
        for with_copper in [false, true] {
            let d = drawn(&wide_m5(with_copper));
            let stub = box_of(&d, "stub", "m5");
            let other = box_of(&d, "other", "m5");
            let dx = (other.x0 - stub.x1).max(stub.x0 - other.x1);
            let dy = (other.y0 - stub.y1).max(stub.y0 - other.y1);
            assert!(
                dy < 0 && dx >= 600,
                "with_copper={with_copper}: expected overlapping-y >= 600 nm m5 wide space between stub={stub:?} and other={other:?} (dx={dx}, dy={dy})"
            );
        }
    }

    #[test]
    fn drawing_materializes_sites_and_the_entries_take_them() {
        // Build a native-row request with one via inside a Site; validate that
        // `first`, `room_of` and `needed_room` check sites and take
        // site-bearing graphs, while `passes::drawing` materializes a
        // site-bearing graph from `Decision.site_choices`, draws it cleanly
        // with `choices.sites` reported, and rejects `site_choices` on a
        // siteless graph.
        let base_req = |with_site: bool| {
            let mut m = request_of(&[]);
            m.rules = buffa::MessageField::some(descriptor("sky130A"));
            let r = placed::Row {
                name: "r0".into(),
                envelope: buffa::MessageField::some(rect(-500, -500, 500, -300)),
                ..Default::default()
            };
            m.placed.get_or_insert_default().native_rows =
                buffa::MessageField::some(placed::Rows {
                    rows: vec![r],
                    ..Default::default()
                });
            let p_shape = shape("m1", "x", rect(-100, -100, 100, 100));
            let q_shape = shape("m2", "x", rect(-100, 1200, 100, 1400));
            m.pins.push(request_pin("p", p_shape.clone()));
            m.pins.push(request_pin("q", q_shape.clone()));
            m.placed.get_or_insert_default().shapes.push(p_shape);
            m.placed.get_or_insert_default().shapes.push(q_shape);
            let g = graph(&mut m);
            g.nodes = vec![
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
            ];
            let v_node = via("v_alt", "m1", "m2", None, None);
            let s1 = segment("s1", "m1", "p", "v_alt", UP, 0, false);
            let s2 = segment("s2", "m2", "v_alt", "q", UP, 0, false);
            if with_site {
                g.sites = vec![graph::Site {
                    name: "s0".into(),
                    family: "simple".into(),
                    slots: vec!["s0.via".into()],
                    alternatives: vec![graph::Alternative {
                        name: "one_via".into(),
                        preference_tier: 0,
                        nodes: vec![v_node],
                        segments: vec![s1, s2],
                        bindings: vec![graph::SlotBinding {
                            slot: "s0.via".into(),
                            node: "v_alt".into(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }];
            } else {
                g.nodes.push(v_node);
                g.segments = vec![s1, s2];
            }
            m
        };
        let site_req = base_req(true);
        // `first` lowers construction sites jointly and records the winning
        // site choice; `room_of` and `needed_room` take them, and of one row,
        // which no gap parts, give no room.
        let Lowered::Drawn(first_drawn) = first_of(&site_req).expect("sites lowered in first")
        else {
            panic!("expected Lowered::Drawn");
        };
        assert_eq!(
            first_drawn.choices.sites,
            vec![("s0".into(), "one_via".into())]
        );
        let decoded_site = request(&site_req);
        assert!(matches!(
            needed_room(&decoded_site, Limits::DEFAULT, &mut Vec::new()),
            Ok(Lowered::NoRoom)
        ));
        let room_req = RoomRequest {
            request: decoded_site.clone(),
            conflict: conflicts::Conflict {
                rows: Vec::new(),
                grid: 5,
                factors: None,
                of: 0,
                stopped: String::new(),
                off_grid: false,
                chooses: false,
                parts: Vec::new(),
                sites: None,
            },
            orders: Vec::new(),
            crossings: BTreeSet::new(),
        };
        assert!(matches!(
            room_of(&room_req, Limits::DEFAULT, &mut Vec::new()),
            Ok(Lowered::NoRoom)
        ));

        // Invalid site is refused by sites::checked before the placeholder error.
        let mut bad_req = site_req.clone();
        graph(&mut bad_req).sites[0].alternatives.clear();
        let bad_err = first_of(&bad_req).expect_err("empty site refused");
        assert!(
            format!("{bad_err:?}").contains("has no alternatives"),
            "{bad_err:?}"
        );

        // A slot shadowing a placed object is refused before materialization.
        let mut shadow_req = site_req.clone();
        shadow_req
            .objects
            .get_or_insert_default()
            .objects
            .push(object("s0.via", rect(0, 0, 100, 100)));
        let shadow_err = first_of(&shadow_req).expect_err("slot shadowing object refused");
        assert!(
            format!("{shadow_err:?}").contains("shadows placed object"),
            "{shadow_err:?}"
        );

        // Build a valid Drawing message for the plain graph, then attach
        // `site_choices` and verify both positive materialization on `site_req`
        // and refusal on `plain_req`.
        let plain_req = base_req(false);
        let base_draw = pointed(lowering::Drawing {
            first: buffa::MessageField::some(plain_req.clone()),
            native_rows: plain_req.placed.native_rows.clone(),
            shapes: plain_req.placed.shapes.clone(),
            decision: buffa::MessageField::some(lowering::Decision {
                clusters: buffa::MessageField::some(lowering::Clusters::default()),
                targets: vec![lowering::Target {
                    via: "v_alt".into(),
                    cuts: vec!["via1".into()],
                    ..Default::default()
                }],
                discovery: buffa::MessageField::some(lowering::Discovery::default()),
                work: buffa::MessageField::some(lowering::Work::default()),
                levels: buffa::MessageField::some(lowering::DecidedLevels::default()),
                bounds: buffa::MessageField::some(lowering::DecidedBounds::default()),
                ..Default::default()
            }),
            ..Default::default()
        });
        let site_choice = lowering::SiteChoice {
            site: "s0".into(),
            alternative: "one_via".into(),
            ..Default::default()
        };

        let mut siteless_draw = base_draw.clone();
        siteless_draw
            .decision
            .get_or_insert_default()
            .site_choices
            .push(site_choice.clone());
        let siteless_asked =
            messages::drawing_of_message(&siteless_draw).expect("decode siteless drawing");
        let siteless_err = drawing(&siteless_asked, Limits::DEFAULT, &mut Vec::new())
            .expect_err("siteless with site_choices rejected");
        assert!(
            format!("{siteless_err:?}").contains("graph with no sites"),
            "{siteless_err:?}"
        );

        let mut unheld_draw = base_draw.clone();
        graph(unheld_draw.first.get_or_insert_default())
            .nodes
            .push(junction("existing geometry", "m1", false));
        let unheld_asked =
            messages::drawing_of_message(&unheld_draw).expect("decode unheld drawing");
        let unheld_err = drawing(&unheld_asked, Limits::DEFAULT, &mut Vec::new())
            .expect_err("existing geometry node on drawing path rejected");
        assert!(
            format!("{unheld_err:?}").contains("node 'existing geometry'"),
            "{unheld_err:?}"
        );

        let mut site_draw = base_draw;
        site_draw.first = buffa::MessageField::some(site_req);
        site_draw
            .decision
            .get_or_insert_default()
            .site_choices
            .push(site_choice);
        let site_asked = messages::drawing_of_message(&site_draw).expect("decode site drawing");
        let Lowered::Drawn(drawn) =
            drawing(&site_asked, Limits::DEFAULT, &mut Vec::new()).expect("site drawing draws")
        else {
            panic!("expected Lowered::Drawn");
        };
        assert_eq!(drawn.choices.sites, vec![("s0".into(), "one_via".into())]);
    }
}
