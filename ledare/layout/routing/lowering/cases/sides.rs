// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of sides_test.py's `LoweredSideTest`, which it wrote by
//! hand, rows included, and lowered through lowered.py: two vias, vp and
//! vq, up from m1 pin windows p and q of net x, joined by an m2 wire, on a
//! cell whose other net is y (`_wire`); on two native rows, an m2 obstacle
//! of y in the lower (`_on_rows`), or m2 shapes of y that no object holds,
//! "existing geometry", some of them the upper row's (`_two_on_rows`); and
//! the sides of vp's pads stated of them. Each request in the order that
//! its test made it.
//!
//! A drawing request after a first request's decision is arranged as the
//! test's `_placed_again` arranged it, by hand, of the test's own rows: the
//! upper row moved up by the decision's offset of it, with every pin of the
//! rows and the shapes that the rows say it owns (`placed_again`), as
//! `Snapshot.widened` would place rows written by hand; the program's own
//! reading of the drawing request holds the rows where the decision put
//! them (row_places' `moved_again`). The stated-back cases' statements are
//! routing/pins.py's `pinning` of what each reported, as `pins_case`
//! reads them from routing/testdata/pins_cases.txtpb, which
//! draw/lowering_cases' `:pins_cases_choices` writes of `baseline_choices`.

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::Shape;
use circuit_rust_proto::ledare::__buffa::oneof::module::Body;
use circuit_rust_proto::ledare::Netlist;
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::pin::NativeArea;
use graph_rust_proto::ledare::routing::segment::Direction;
use lowering::__buffa::oneof::failure::Failure as FailureKind;
use lowering_rust_proto::ledare::lowering;
use pins_cases_rust_proto::ledare::routing::{PinsCase, PinsCases};
use placed_rust_proto::ledare::rows as placed;
use placed_rust_proto::ledare::rows::__buffa::oneof::gap::Gap as GapKind;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Sided, Statement, ordered::Relation};

use crate::hand_written::{circuit, module_of};
use crate::request_testing::{descriptor, pin, rect, request_pin, segment, shape, via};
use crate::{Given, first, needed_room, result_of};

/// The id of sides_test.py's test `$name` of `LoweredSideTest`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.sides_test.LoweredSideTest.",
            $name
        )
    };
}

pub const TWO_SHAPES: &str = id!("test_two_shapes_of_one_item_are_two_sides_each_stated_back");
pub const ROOMS: &str = id!("test_a_rooms_builds_hold_the_stated_side");
pub const DECIDE: &str = id!("test_the_decide_pass_holds_a_side_and_widens_the_rows_for_it");
pub const SINGLE_CUT: &str = id!("test_the_single_cut_pass_holds_no_side_where_one_cut_cant");
pub const MOVES: &str = id!("test_a_place_names_one_shape_however_the_rows_move_it");
pub const REPORTED: &str = id!("test_a_reported_place_names_the_shape_in_the_first_request_too");
pub const STRETCHED: &str = id!("test_a_place_holds_where_the_placement_stretches_a_rows_piece");

/// The stated-back cases' names among the recorded pins' cases, and the
/// reason that `pinning` gives their statements.
pub const TWO_SHAPES_PINS: &str = "sides_two_shapes";
pub const REPORTED_PINS: &str = "sides_reported_place";
pub const WHY: &str = "the solve's choice";

/// "existing geometry", the item of the shapes that no object holds.
pub const EXISTING: &str = "existing geometry";

/// The side of vp's pads `relation` the shape of `other` on m2, of the
/// item's shape at place `shape` where given (`side`).
pub fn side(other: &str, relation: Relation, shape: Option<i64>) -> Statement {
    Statement {
        kind: Some(Stated::Sided(Box::new(Sided {
            via: "vp".into(),
            other: other.into(),
            relation: relation.into(),
            layer: "m2".into(),
            shape,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// One cut at vp and vq, for x, which the upper row's room allows
/// (`single_cuts("x", at=("vp", "vq"), why="one cut's room")`).
pub fn one_cut() -> Statement {
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec!["x".into()],
                why: Some("one cut's room".into()),
                at: vec!["vp".into(), "vq".into()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// An m2 shape of y at `x0, y0` to `x1, y1`.
pub fn of_y(x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    shape("m2", "y", rect(x0, y0, x1, y1))
}

/// `_wire`: m1 pins of x, p's window from (-1400, -400) to (-600, 400) and
/// q's from (600, -400) to (1400, 400), each with a via up to m2, vp and
/// vq, joined by an m2 wire, on `pdk`; the cell's other net, y.
pub fn wire(pdk: &str) -> lowering::Request {
    let mut module = module_of("wire", &["x", "y"]);
    module.body = Some(Body::Netlist(Box::new(Netlist {
        nets: vec!["x".into(), "y".into()],
        ..Default::default()
    })));
    lowering::Request {
        rules: MessageField::some(descriptor(pdk)),
        circuit: MessageField::some(circuit(module)),
        placed: MessageField::some(lowering::Placed::default()),
        graph: MessageField::some(graph::Graph {
            nodes: vec![
                pin("p", "p", NativeArea::OFF),
                pin("q", "q", NativeArea::OFF),
                via("vp", "m1", "m2", Some("p"), None),
                via("vq", "m1", "m2", Some("q"), None),
            ],
            segments: vec![segment(
                "wire",
                "m2",
                "vp",
                "vq",
                Direction::RIGHT,
                0,
                false,
            )],
            ..Default::default()
        }),
        pins: vec![
            request_pin("p", shape("m1", "x", rect(-1400, -400, -600, 400))),
            request_pin("q", shape("m1", "x", rect(600, -400, 1400, 400))),
        ],
        objects: MessageField::some(lowering::Objects::default()),
        widen: true,
        completion: lowering::request::Completion::RULE.into(),
        ..Default::default()
    }
}

/// `m` with vp alone at p, its pin `p`, no wire.
fn vp_alone(m: &mut lowering::Request, p: Shape) {
    let graph = m.graph.get_or_insert_default();
    graph.nodes = vec![
        pin("p", "p", NativeArea::OFF),
        via("vp", "m1", "m2", Some("p"), None),
    ];
    graph.segments.clear();
    m.pins = vec![request_pin("p", p)];
}

/// The upper row, from y = 1000 to 2000, and the lower, below it, as
/// `_on_rows` and `_two_on_rows` give them.
fn two_rows() -> Vec<placed::Row> {
    vec![
        placed::Row {
            name: "upper".into(),
            offset: 1000,
            envelope: MessageField::some(rect(-5000, 1000, 5000, 2000)),
            ..Default::default()
        },
        placed::Row {
            name: "lower".into(),
            envelope: MessageField::some(rect(-5000, 0, 5000, 1000)),
            ..Default::default()
        },
    ]
}

/// The gap between the rows: 0, pinned, or at least 0, free to widen.
fn gap(free: bool) -> placed::Gap {
    placed::Gap {
        gap: Some(if free {
            GapKind::AtLeast(0)
        } else {
            GapKind::Nm(0)
        }),
        ..Default::default()
    }
}

/// The row `row` of the request's name `name` (`anchors`).
fn anchor(name: &str, row: &str) -> placed::Anchor {
    placed::Anchor {
        name: name.into(),
        row: row.into(),
        ..Default::default()
    }
}

/// `_on_rows`: `_wire`'s pins in the upper row, from y = 1000 to 1320, and
/// the m2 obstacle of y, the object "obstacle", from (3000, 900) to (3200,
/// 1000) in the lower row; the gap 0, `free` to widen; one cut at vp and
/// vq, and vp's m2 pads stated above the obstacle.
pub fn on_rows(free: bool) -> lowering::Request {
    let mut m = wire("sky130A");
    let obstacle = of_y(3000, 900, 3200, 1000);
    let pins = vec![
        request_pin("p", shape("m1", "x", rect(-1400, 1000, -600, 1320))),
        request_pin("q", shape("m1", "x", rect(600, 1000, 1400, 1320))),
    ];
    let object = placed::Object {
        name: "obstacle".into(),
        rect: obstacle.rect.clone(),
        layers: vec!["m2".into()],
        row: "lower".into(),
        role: placed::object::Role::METAL.into(),
        net: "y".into(),
        ..Default::default()
    };
    let rows = placed::Rows {
        rows: two_rows(),
        pins: pins.clone(),
        objects: vec![object.clone()],
        anchors: vec![
            anchor("p", "upper"),
            anchor("q", "upper"),
            anchor("obstacle", "lower"),
        ],
        owners: vec![placed::Owner {
            shape: 0,
            row: "lower".into(),
            ..Default::default()
        }],
        least: vec![1000],
        stated: vec![gap(free)],
        shapes: vec![obstacle.clone()],
        ..Default::default()
    };
    m.pins = pins;
    m.objects = MessageField::some(lowering::Objects {
        objects: vec![object],
        ..Default::default()
    });
    let placed = m.placed.get_or_insert_default();
    placed.shapes = vec![obstacle];
    placed.native_rows = MessageField::some(rows);
    m.stated = vec![one_cut(), side("obstacle", Relation::ABOVE, None)];
    m
}

/// `_two_on_rows`: `m` on the two rows, its pins in the upper, the gap 0
/// and free to widen, with m2 shapes of y that no object holds: `moving`,
/// and `more` after it, which the upper row owns and moves, then
/// `staying`, which no row owns; stated `stated`.
pub fn two_on_rows(
    mut m: lowering::Request,
    moving: Shape,
    staying: Shape,
    stated: Vec<Statement>,
    more: Vec<Shape>,
) -> lowering::Request {
    let mut shapes = vec![moving];
    shapes.extend(more);
    let owned = shapes.len();
    shapes.push(staying);
    let rows = placed::Rows {
        rows: two_rows(),
        pins: m.pins.clone(),
        anchors: m.pins.iter().map(|p| anchor(&p.name, "upper")).collect(),
        owners: (0..owned)
            .map(|shape| placed::Owner {
                shape: i32::try_from(shape).expect("a shape's place"),
                row: "upper".into(),
                ..Default::default()
            })
            .collect(),
        least: vec![1000],
        stated: vec![gap(true)],
        shapes: shapes.clone(),
        ..Default::default()
    };
    m.objects = MessageField::some(lowering::Objects::default());
    let placed = m.placed.get_or_insert_default();
    placed.shapes = shapes;
    placed.native_rows = MessageField::some(rows);
    m.stated = stated;
    m
}

/// `shape` moved up by `dy`.
fn up(shape: &mut Shape, dy: i64) {
    let rect = shape.rect.get_or_insert_default();
    rect.y0 += dy;
    rect.y1 += dy;
}

/// The decision of the first request's result `result`, or a panic
/// naming what it gave instead.
pub fn decision(result: &lowering::Result) -> lowering::Decision {
    let Some(Given::Decision(decision)) = &result.result else {
        panic!("a decision: {result:?}");
    };
    (**decision).clone()
}

/// The offset by which `decision` moves the upper row from where the first
/// request `m` stands it.
pub fn moved_by(m: &lowering::Request, decision: &lowering::Decision) -> i64 {
    let rows = m.placed.native_rows.as_option().expect("the rows");
    let at = decision
        .row_offsets
        .iter()
        .find(|o| o.row == "upper")
        .expect("the upper row's offset")
        .offset;
    at - rows.rows[0].offset
}

/// `_placed_again`: the drawing request of the first request `m` and its
/// `decision`, its rows arranged by hand as the test arranged them: the
/// upper row moved up by `dy`, the decision's offset of it, with every pin
/// of the rows and the shapes that the rows say it owns. It arranges the
/// test's input, of the test's own rows, as the Python's did; the decision
/// is the program's, read and written again as lowered.py's caller wrote
/// it (`decision_message`).
pub fn placed_again(
    m: &lowering::Request,
    decision: &lowering::Decision,
    dy: i64,
) -> lowering::Drawing {
    let mut rows = m.placed.native_rows.as_option().expect("the rows").clone();
    let upper = &mut rows.rows[0];
    upper.offset += dy;
    let envelope = upper.envelope.get_or_insert_default();
    envelope.y0 += dy;
    envelope.y1 += dy;
    for pin in &mut rows.pins {
        up(pin.shape.get_or_insert_default(), dy);
    }
    let owned: Vec<usize> = rows
        .owners
        .iter()
        .map(|o| usize::try_from(o.shape).expect("a shape's place"))
        .collect();
    for place in owned {
        up(&mut rows.shapes[place], dy);
    }
    let read = messages::decision_of_message(decision).expect("the decision read");
    lowering::Drawing {
        first: MessageField::some(m.clone()),
        decision: MessageField::some(messages::encoding::decision_message(&read)),
        shapes: rows.shapes.clone(),
        native_rows: MessageField::some(rows),
        ..Default::default()
    }
}

/// A drawing request of `m`.
pub fn drawing(m: lowering::Drawing) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(crate::Kind::Drawing(Box::new(m))),
        ..Default::default()
    }
}

/// A room request of `m`.
pub fn room_request(m: lowering::RoomRequest) -> lowering::LoweringRequest {
    lowering::LoweringRequest {
        request: Some(crate::Kind::Room(Box::new(m))),
        ..Default::default()
    }
}

/// The room request of the failed first request `m`, its result `result`:
/// the conflict, orders and crossings of its failure, read and written
/// again as lowered.py's caller wrote them, as the test built it
/// (`RoomRequest(request, failed.conflict, failed.orders,
/// failed.crossings)`).
pub fn room_of(m: &lowering::Request, result: &lowering::Result) -> lowering::RoomRequest {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(FailureKind::Conflict(found)) = &failure.failure else {
        panic!("a conflict: {failure:?}");
    };
    let failures::Failure::Constraint(read) =
        messages::error_of_message(failure).expect("the failure read")
    else {
        panic!("a constraint's failure");
    };
    let conflict = read.conflict.as_ref().expect("its conflict");
    lowering::RoomRequest {
        request: MessageField::some(m.clone()),
        conflict: MessageField::some(
            messages::encoding::conflict_message(conflict).expect("the conflict written"),
        ),
        orders: found.orders.clone(),
        crossings: found
            .crossings
            .as_option()
            .map(|c| c.crossings.clone())
            .unwrap_or_default(),
        ..Default::default()
    }
}

/// The recorded `PinsCase` `name`, from routing's pins_cases.binpb by the
/// variable PINS_CASES, which pins_cases_test holds pins.py's `pinning` to.
pub fn pins_case(name: &str) -> PinsCase {
    let all = PinsCases::decode_from_slice(&crate::testdata("PINS_CASES"))
        .expect("the recorded pins' cases");
    all.cases
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("PinsCase {name:?} not found in pins_cases.binpb"))
}

/// The statements that `pinning` made of the recorded case `name`, as
/// `Pins.statements` gives them: its rooms', then its orders', then its
/// sides'.
pub fn pinned(name: &str) -> Vec<Statement> {
    let case = pins_case(name);
    [&case.rooms, &case.orders, &case.sides]
        .into_iter()
        .filter_map(|held| held.as_option())
        .flat_map(|held| held.statements.iter().cloned())
        .collect()
}

/// `test_two_shapes_of_one_item_are_two_sides_each_stated_back`'s request:
/// `_wire` with two m2 shapes of y that no object holds, from x = -900 to
/// -500, the upper from y = 500 to 700 and the lower from -700 to -500.
pub fn two_shapes() -> lowering::Request {
    let mut m = wire("sky130A");
    m.placed.get_or_insert_default().shapes =
        vec![of_y(-900, 500, -500, 700), of_y(-900, -700, -500, -500)];
    m
}

/// The two refused statements of `two_shapes`: a side of the item without
/// a place, and one of a place past its two shapes, each with its words.
pub fn unplaced() -> [(Statement, &'static str); 2] {
    [
        (
            side(EXISTING, Relation::ABOVE, None),
            "existing geometry holds 2 shapes on m2, or on a layer that the rules keep a space \
             from it: name one by its place among them, shape=0 to 1",
        ),
        (
            side(EXISTING, Relation::ABOVE, Some(2)),
            "existing geometry holds 2 shapes on m2, or on a layer that the rules keep a space \
             from it, at places 0 to 1",
        ),
    ]
}

/// `m` stated `stated` instead.
pub fn stated(m: &lowering::Request, stated: Vec<Statement>) -> lowering::Request {
    let mut m = m.clone();
    m.stated = stated;
    m
}

/// `test_the_single_cut_pass_holds_no_side_where_one_cut_cant`'s request:
/// gf180mcuD, vp alone, its m1 window from (-1400, -1000) to (-600,
/// 1000), an m2 shape of y from x = -735, far above, and vp's pads stated
/// left of it.
pub fn single_cut() -> lowering::Request {
    let mut m = wire("gf180mcuD");
    vp_alone(&mut m, shape("m1", "x", rect(-1400, -1000, -600, 1000)));
    m.placed.get_or_insert_default().shapes = vec![far()];
    m.stated = vec![side(EXISTING, Relation::LEFT_OF, None)];
    m
}

/// The m2 shape of y far above vp (`far`).
pub fn far() -> Shape {
    of_y(-735, 5000, -535, 5200)
}

/// `test_a_place_names_one_shape_however_the_rows_move_it`'s request:
/// `_wire` on the rows, its pins from y = 1000 to 1320, one cut at its
/// vias, with shape 0, the upper row's, from (3000, 1500) to (3200, 1600),
/// and shape 1, which no row owns, from 2200 to 2300; vp's pads stated
/// below shape 0 and above shape 1.
pub fn moves() -> lowering::Request {
    let mut m = wire("sky130A");
    m.pins = vec![
        request_pin("p", shape("m1", "x", rect(-1400, 1000, -600, 1320))),
        request_pin("q", shape("m1", "x", rect(600, 1000, 1400, 1320))),
    ];
    two_on_rows(
        m,
        of_y(3000, 1500, 3200, 1600),
        of_y(3000, 2200, 3200, 2300),
        vec![
            one_cut(),
            side(EXISTING, Relation::BELOW, Some(0)),
            side(EXISTING, Relation::ABOVE, Some(1)),
        ],
        Vec::new(),
    )
}

/// `test_a_reported_place_names_the_shape_in_the_first_request_too`'s
/// request: vp alone, its window in the upper row from (-1400, 1300) to
/// (-600, 1700), with shape 0, the upper row's, from (-560, 1100) to
/// (-260, 1200), and shape 1, which no row owns, from 2000 to 2500; vp's
/// pads stated above shape 1.
pub fn reported() -> lowering::Request {
    let mut m = wire("sky130A");
    vp_alone(&mut m, shape("m1", "x", rect(-1400, 1300, -600, 1700)));
    two_on_rows(
        m,
        of_y(-560, 1100, -260, 1200),
        of_y(-560, 2000, -260, 2500),
        vec![side(EXISTING, Relation::ABOVE, Some(1))],
        Vec::new(),
    )
}

/// `test_a_place_holds_where_the_placement_stretches_a_rows_piece`'s
/// request: vp alone, its window in the upper row from (-1400, 1300) to
/// (-600, 1620), with shapes 0 and 1, the upper row's, from x = 3000 to
/// 3200 and from y = 1000 to 1100 and to 1150, and shape 2, which no row
/// owns, from (-560, 2000) to (-260, 2500); vp's pads stated above shape 2
/// and above shape 1.
pub fn stretched() -> lowering::Request {
    let mut m = wire("sky130A");
    vp_alone(&mut m, shape("m1", "x", rect(-1400, 1300, -600, 1620)));
    two_on_rows(
        m,
        of_y(3000, 1000, 3200, 1100),
        of_y(-560, 2000, -260, 2500),
        vec![
            side(EXISTING, Relation::ABOVE, Some(2)),
            side(EXISTING, Relation::ABOVE, Some(1)),
        ],
        vec![of_y(3000, 1000, 3200, 1150)],
    )
}

/// `drawing` with the shape at place 0, which the upper row owns, drawn
/// 600 nm taller than as the row moved it, from the row's bottom up, as a
/// guard ring's column's piece in a row is drawn again: the test's own
/// stretch of it, by hand.
pub fn stretch(drawing: &mut lowering::Drawing) {
    let rows = drawing.native_rows.get_or_insert_default();
    let rect = rows.shapes[0].rect.get_or_insert_default();
    rect.y1 += 600;
    drawing.shapes = rows.shapes.clone();
}

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (TWO_SHAPES, two_shapes_asked()),
        (ROOMS, rooms_asked()),
        (DECIDE, vec![first(on_rows(true))]),
        (SINGLE_CUT, vec![first(single_cut())]),
        (MOVES, first_and_drawing(&moves(), None).0),
        (REPORTED, reported_asked()),
        (STRETCHED, first_and_drawing(&stretched(), Some(stretch)).0),
    ]
}

/// The first request of `m` and the drawing request of its decision, edited
/// by `edit` where given, with the program's results of each.
pub fn first_and_drawing(
    m: &lowering::Request,
    edit: Option<fn(&mut lowering::Drawing)>,
) -> (Vec<lowering::LoweringRequest>, [lowering::Result; 2]) {
    let asked = first(m.clone());
    let decided = result_of(&asked);
    let decision = decision(&decided);
    let mut again = placed_again(m, &decision, moved_by(m, &decision));
    if let Some(edit) = edit {
        edit(&mut again);
    }
    let drawing = drawing(again);
    let drawn = result_of(&drawing);
    (vec![asked, drawing], [decided, drawn])
}

fn two_shapes_asked() -> Vec<lowering::LoweringRequest> {
    let m = two_shapes();
    let mut asked = vec![first(m.clone()), first(stated(&m, pinned(TWO_SHAPES_PINS)))];
    asked.extend(unplaced().map(|(statement, _)| first(stated(&m, vec![statement]))));
    asked
}

fn rooms_asked() -> Vec<lowering::LoweringRequest> {
    let pinned = on_rows(false);
    let failed = result_of(&first(pinned.clone()));
    vec![
        first(pinned.clone()),
        room_request(room_of(&pinned, &failed)),
        needed_room(on_rows(true)),
        needed_room(pinned),
    ]
}

/// `reported`'s first and drawing requests, then those of it stated
/// again with what `pinning` made of the drawing's report.
pub fn reported_asked() -> Vec<lowering::LoweringRequest> {
    let m = reported();
    let (mut asked, _) = first_and_drawing(&m, None);
    let mut statements = m.stated.clone();
    statements.extend(pinned(REPORTED_PINS));
    asked.extend(first_and_drawing(&stated(&m, statements), None).0);
    asked
}

/// What the two stated-back cases' drawings reported of their open
/// choices, by their `PinsCase`'s names, for `pinning` of `WHY`, the
/// choices as the drawing reads them (`choices`): what draw/lowering_cases'
/// `:pins_cases_choices` writes for `:update_pins_cases` to record, which
/// reads no recorded case.
pub fn baseline_choices() -> Vec<(&'static str, &'static str, lowering::Choices)> {
    let [_, drawn] = first_and_drawing(&reported(), None).1;
    vec![
        (
            TWO_SHAPES_PINS,
            WHY,
            crate::choices(&result_of(&first(two_shapes()))),
        ),
        (REPORTED_PINS, WHY, crate::choices(&drawn)),
    ]
}
