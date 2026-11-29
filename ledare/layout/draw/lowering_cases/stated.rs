// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of requests_test.py's `StatedBackTest`: what a lowering
//! reported of its open choices, stated back as request_checks.py's
//! `stated_back` states it, draws the same. The statements and gaps that
//! routing/pins.py's `pinning` makes of each report are recorded in
//! routing/testdata/pins_cases.txtpb (`:update_pins_cases`, of the reports
//! that `baseline_choices` gives) and held there by pins_cases_test, so that
//! the Rust states back pins.py's own without copying it: on the rows, the
//! rows' gap and each way's rooms of one cut layer and of two; a stated
//! room, left as it is; a drawing request's via that two choices name; a
//! room that a drawing request narrows to one way; the frames' gaps; and the
//! matched rows' gaps, the pins standing in the pair's row placed again
//! with it.

use std::collections::BTreeMap;

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::Shape;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::cut_choice::Way;
use lowering_rust_proto::ledare::lowering::room_taken::Mode;
use pins_cases_rust_proto::ledare::routing::{PinsCase, PinsCases};
use statements_rust_proto::ledare::Statement;

use crate::asked::Asked;
use crate::declared::pin_declarations;
use crate::requests::{
    Lowering, PDK, STATED_VIAS, drawing, equal, equal_pins, frames, frames_graph, frames_pins,
    rows, single_cuts_at, stacked, stated_vias, vias, vias_pins, written,
};
use crate::single_cut_vias::state;
use crate::{Placed, place};

/// The id of requests_test.py's `StatedBackTest`'s test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.requests_test.StatedBackTest.",
            $name
        )
    };
}

/// The reason of a statement of single cuts that pins rooms of one cut
/// that the solve took (request_checks.py's `TAKEN`).
pub const TAKEN: &str = "the solve's choice";

/// The recorded `PinsCase`s' names of these cases, each of its report.
pub const VIAS: &str = "requests_vias_gf180mcuD";
pub const STACKED: &str = "requests_stacked_gf180mcuD";
pub const STATED_ROOM: &str = "requests_stated_room_gf180mcuD";
pub const TWO_CHOICES: &str = "requests_two_choices_gf180mcuD";
pub const NARROWED: &str = "requests_narrowed_gf180mcuD";
pub const FRAMES: &str = "requests_frames_gf180mcuD";
pub const MATCHED: &str = "requests_matched_gf180mcuD";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let [vias, stacked] = each_way();
    vec![
        (
            id!("test_the_rows_gap_and_each_ways_rooms_stated_back_draw_the_same"),
            [vias.asked, stacked.asked].concat(),
        ),
        (
            id!("test_a_stated_room_is_reported_stated_and_left_as_it_is"),
            stated_room().asked,
        ),
        (
            id!("test_a_via_that_two_choices_name_is_reported_in_the_room_that_drew_it"),
            two_choices().asked,
        ),
        (
            id!("test_a_room_that_a_drawing_request_narrows_to_one_way_is_pinned"),
            narrowed().1.asked,
        ),
        (
            id!("test_the_frames_gaps_stated_back_draw_the_same"),
            frames_stated().asked,
        ),
        (
            id!("test_the_matched_rows_gaps_stated_back_draw_the_same"),
            matched_stated().asked,
        ),
    ]
}

/// The recorded `PinsCase` `name`, from routing's pins_cases.binpb by the
/// variable PINS_CASES, which pins_cases_test holds pins.py's `pinning` to.
pub fn load_pins_case(name: &str) -> PinsCase {
    let all = PinsCases::decode_from_slice(&lowering_cases::testdata("PINS_CASES"))
        .expect("the recorded pins' cases");
    all.cases
        .into_iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("PinsCase {name:?} not found in pins_cases.binpb"))
}

/// What each of these cases' lowerings reported of its open choices, by its
/// `PinsCase`'s name, for `pinning` of `TAKEN`, the choices as the drawing
/// reads them (`lowering_cases::choices`): what `:pins_cases_choices` writes
/// for `:update_pins_cases` to record, which reads no recorded case.
pub fn baseline_choices() -> Vec<(&'static str, &'static str, lowering::Choices)> {
    let reported =
        |given: Lowering| lowering_cases::choices(&lowered(given, &mut Asked::default()));
    let redrawn = |message: lowering::Drawing| {
        lowering_cases::choices(&Asked::default().ask(drawing(message)))
    };
    vec![
        (VIAS, TAKEN, reported(on_rows(vias()))),
        (STACKED, TAKEN, reported(on_rows(stacked()))),
        (STATED_ROOM, TAKEN, reported(stated_room_given())),
        (
            TWO_CHOICES,
            TAKEN,
            redrawn(two_choices_drawing(&mut Asked::default()).1),
        ),
        (
            NARROWED,
            TAKEN,
            redrawn(narrowed_drawing(&mut Asked::default()).1),
        ),
        (FRAMES, TAKEN, reported(frames_given())),
        (MATCHED, TAKEN, reported(equal())),
    ]
}

/// `lowering`'s first request lowered by the drawing's own lowering
/// (`Lowering::lowered`, draw_lowering's `lowered_from`), as lowered.py's
/// `lower` lowered it, each request that it sends kept in `asked`; what it
/// gave. The layout is the lowering's own, which the drawing is applied to,
/// so that no later request is of it.
pub fn lowered(mut lowering: Lowering, asked: &mut Asked) -> lowering::Result {
    let request = lowering.request();
    let lowered = lowering.lowered(&request, asked);
    lowering::Result::decode_from_slice(&lowered.result).expect("the drawing's lowering's result")
}

/// What `result` drew, or a panic naming what it gave instead.
pub fn drew(result: lowering::Result) -> lowering::Drawn {
    let Some(Given::Drawn(drawn)) = result.result else {
        panic!("a drawing: {result:?}");
    };
    *drawn
}

/// The pins of a lowering's rows as they are placed, by name (`equal_pins`).
pub type PinsOf = fn(&Placed) -> Vec<(&'static str, Shape)>;

/// `given` with `case`'s report stated back by the statements and gaps
/// that `pinning` made of it, as request_checks.py's `stated_back` states
/// them: each gap of the rows, and between frames side by side, pinned at
/// its nm, the rows placed again there of the layout's declarations; the
/// layout's `own` statements stated again, then `case`'s rooms, orders and
/// sides; the pins that `pins_of` gives of the rows placed so, or `given`'s
/// where None, as none of the rows' own pins is named as one of them; and
/// the rows' objects, those placed again.
pub fn stated_back(
    given: &Lowering,
    own: Vec<Statement>,
    case: &PinsCase,
    pins_of: Option<PinsOf>,
) -> Lowering {
    let gaps: BTreeMap<&str, &[i64]> = case
        .gaps
        .iter()
        .map(|g| (g.frame.as_str(), g.nm.as_slice()))
        .collect();
    let of = |frame: &str| gaps.get(frame).copied().unwrap_or(&[]).to_vec();
    let rows = given.rows();
    let frames = &rows.rows.as_option().expect("the rows").frames;
    let by_frame: Vec<Vec<i64>> = if frames.is_empty() {
        vec![of("")]
    } else {
        frames.iter().map(|f| of(&f.name)).collect()
    };
    let mut declared = given.placed.inputs.declarations.clone();
    pin_declarations(&mut declared, &by_frame, &case.frame_gaps);
    let mut placed = place(given.placed.inputs.package.clone(), PDK, declared);
    state(&mut placed, own);
    let pinned = [&case.rooms, &case.orders, &case.sides]
        .into_iter()
        .filter_map(|s| s.as_option())
        .flat_map(|s| s.statements.iter().cloned())
        .collect();
    state(&mut placed, pinned);
    let pins = pins_of.map_or_else(|| given.pins.clone(), |of| of(&placed));
    Lowering::of(placed, given.graph.clone(), pins)
}

/// A lowering's report and its report stated back, both drawn, with the
/// recorded `PinsCase` of that report and the requests that drew them.
pub struct StatedBack {
    pub given: Lowering,
    pub derived: lowering::Drawn,
    pub case: PinsCase,
    pub stated: lowering::Drawn,
    pub asked: Vec<lowering::LoweringRequest>,
}

/// `make`'s lowering lowered, and lowered again with `name`'s report
/// stated back (request_checks.py's `assert_stated_back`), each on a layout
/// of its own; `given`, `make`'s, as the report is stated back on it.
fn run(
    make: fn() -> Lowering,
    own: Vec<Statement>,
    name: &str,
    pins_of: Option<PinsOf>,
) -> StatedBack {
    let mut asked = Asked::default();
    let derived = drew(lowered(make(), &mut asked));
    let case = load_pins_case(name);
    let given = make();
    let again = stated_back(&given, own, &case, pins_of);
    let stated = drew(lowered(again, &mut asked));
    StatedBack {
        given,
        derived,
        case,
        stated,
        asked: asked.0,
    }
}

/// `graph` on the rows, M1's gap to M2 at least, at VIAS's pins of m1.
fn on_rows(graph: graph_rust_proto::ledare::routing::Graph) -> Lowering {
    Lowering::of(rows(None), graph, vias_pins())
}

/// VIAS and STACKED on the rows, each stated back.
pub fn each_way() -> [StatedBack; 2] {
    [
        run(|| on_rows(vias()), Vec::new(), VIAS, None),
        run(|| on_rows(stacked()), Vec::new(), STACKED, None),
    ]
}

/// VIAS on the rows, v's one cut stated.
fn stated_room_given() -> Lowering {
    Lowering::of(stated_vias(), vias(), vias_pins())
}

/// VIAS with v's one cut stated, stated back, the layout's statement
/// stated again before the report's.
pub fn stated_room() -> StatedBack {
    run(
        stated_room_given,
        vec![single_cuts_at("x", "v", STATED_VIAS)],
        STATED_ROOM,
        None,
    )
}

/// A drawing request's lowering and its report stated back: the drawing
/// request, edited (`message`), what it drew (`drawn`), the recorded
/// `PinsCase` of that report, and the report stated back on the layout as
/// `given` stands it (`stated`), with the requests that drew them.
pub struct Redrawn {
    pub given: Lowering,
    pub message: lowering::Drawing,
    pub drawn: lowering::Drawn,
    pub case: PinsCase,
    pub stated: lowering::Drawn,
    pub asked: Vec<lowering::LoweringRequest>,
}

/// `message` drawn, and `name`'s report stated back on `given`, the
/// requests after those in `asked`.
fn redrawn(given: Lowering, message: lowering::Drawing, name: &str, mut asked: Asked) -> Redrawn {
    let drawn = drew(asked.ask(drawing(message.clone())));
    let case = load_pins_case(name);
    let again = stated_back(&given, Vec::new(), &case, None);
    let stated = drew(lowered(again, &mut asked));
    Redrawn {
        given,
        message,
        drawn,
        case,
        stated,
        asked: asked.0,
    }
}

/// VIAS's drawing request on the rows, its decision's choice v kept and v
/// added to the later choice u, of via1, v's option x and u's y, each by
/// its place among its every way (x, y, one cut), its first request sent
/// in `asked`.
fn two_choices_drawing(asked: &mut Asked) -> (Lowering, lowering::Drawing) {
    let given = on_rows(vias());
    let mut message = written(&given, asked).drawing;
    let decision = message.decision.as_option_mut().expect("its decision");
    let u = decision
        .choices
        .iter_mut()
        .find(|c| c.name == "u")
        .expect("u's choice");
    u.members.push(lowering::Member {
        via: "v".into(),
        cuts: vec!["via1".into()],
        ..Default::default()
    });
    for chosen in &mut decision.chosen {
        chosen.option = match chosen.choice.as_str() {
            "v" => 0,
            "u" => 1,
            other => panic!("a choice of neither via: {other}"),
        };
    }
    (given, message)
}

/// `two_choices_drawing` drawn, and its report stated back.
pub fn two_choices() -> Redrawn {
    let mut asked = Asked::default();
    let (given, message) = two_choices_drawing(&mut asked);
    redrawn(given, message, TWO_CHOICES, asked)
}

/// The statement that `at`'s cuts stand two along x (`TwoCuts`).
fn two_cuts_along_x(at: Vec<String>) -> Statement {
    use statements_rust_proto::ledare::__buffa::oneof::statement::Kind;
    use statements_rust_proto::ledare::{TwoCuts, two_cuts};
    Statement {
        kind: Some(Kind::TwoCuts(Box::new(TwoCuts {
            at,
            along: two_cuts::Axis::X.into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// VIAS's drawing request on the rows, its first request stating nothing,
/// its decision that of the first request with u's room stated two cuts
/// along x, where the open solve takes y, and the open lowering's drawing:
/// the open lowering's requests appended to `asked`, then the stated first
/// request's.
fn narrowed_drawing(asked: &mut Asked) -> (Lowering, lowering::Drawing, lowering::Drawn) {
    let derived = drew(lowered(on_rows(vias()), asked));
    let taken = derived
        .choices
        .as_option()
        .expect("its choices")
        .rooms
        .iter()
        .find(|r| r.choice == "u")
        .expect("u's room");
    let mut placed = rows(None);
    state(
        &mut placed,
        vec![two_cuts_along_x(
            taken.vias.iter().map(|v| v.via.clone()).collect(),
        )],
    );
    let at_x = Lowering::of(placed, vias(), vias_pins());
    let mut message = written(&at_x, asked).drawing;
    let given = on_rows(vias());
    message.first = MessageField::some(given.request());
    (given, message, derived)
}

/// `narrowed_drawing` drawn, and its report stated back, with the open
/// lowering's drawing: the open lowering's requests, the stated first
/// request, the drawing request and the report's first request.
pub fn narrowed() -> (lowering::Drawn, Redrawn) {
    let mut asked = Asked::default();
    let (given, message, derived) = narrowed_drawing(&mut asked);
    (derived, redrawn(given, message, NARROWED, asked))
}

/// FRAMES on the frames.
fn frames_given() -> Lowering {
    Lowering::of(frames(), frames_graph(), frames_pins())
}

/// FRAMES on the frames, stated back.
pub fn frames_stated() -> StatedBack {
    run(frames_given, Vec::new(), FRAMES, None)
}

/// The matched pair's columns under equal coverage on the matched rows,
/// stated back, their pins those of the pair's row placed again.
pub fn matched_stated() -> StatedBack {
    run(equal, Vec::new(), MATCHED, Some(equal_pins))
}

/// `derived`, a lowering's drawing, and `stated`, its report stated back
/// (request_checks.py's `assert_stated_back`), both drawn: the report the
/// recorded case's `expected`, byte for byte; the same points and shapes;
/// each gap pinned at its nm; each room at its way, every one stated; the
/// same orders, each open one stated; and no side left to the solve.
pub fn assert_stated_back(
    derived: &lowering::Drawn,
    stated: &lowering::Drawn,
    expected: &lowering::Choices,
) {
    assert_eq!(stated.points, derived.points);
    assert_eq!(stated.shapes, derived.shapes);
    let taken = derived.choices.as_option().expect("derived choices");
    assert_eq!(
        taken.encode_to_vec(),
        expected.encode_to_vec(),
        "derived choices diverged from committed pins_cases.txtpb"
    );
    let pinned = stated.choices.as_option().expect("stated choices");
    fn gap_view(g: &lowering::GapTaken) -> (&str, &str, &str, i64, Option<i64>) {
        let stated_nm = match g.stated.as_option().and_then(|s| s.gap.as_ref()) {
            Some(placed_rust_proto::ledare::rows::gap::Gap::Nm(nm)) => Some(*nm),
            _ => None,
        };
        (
            g.upper.as_str(),
            g.lower.as_str(),
            g.frame.as_str(),
            g.nm,
            stated_nm,
        )
    }
    assert_eq!(
        pinned.gaps.iter().map(gap_view).collect::<Vec<_>>(),
        taken
            .gaps
            .iter()
            .map(|g| (
                g.upper.as_str(),
                g.lower.as_str(),
                g.frame.as_str(),
                g.nm,
                Some(g.nm)
            ))
            .collect::<Vec<_>>()
    );
    fn frame_gap_view(g: &lowering::FrameGapTaken) -> (&str, &str, i64, Option<i64>) {
        let stated_nm = match g.stated.as_option().and_then(|s| s.gap.as_ref()) {
            Some(placed_rust_proto::ledare::rows::gap::Gap::Nm(nm)) => Some(*nm),
            _ => None,
        };
        (g.left.as_str(), g.right.as_str(), g.nm, stated_nm)
    }
    assert_eq!(
        pinned
            .frame_gaps
            .iter()
            .map(frame_gap_view)
            .collect::<Vec<_>>(),
        taken
            .frame_gaps
            .iter()
            .map(|g| (g.left.as_str(), g.right.as_str(), g.nm, Some(g.nm)))
            .collect::<Vec<_>>()
    );
    fn ways(c: &lowering::Choices) -> BTreeMap<&str, Way> {
        c.rooms
            .iter()
            .flat_map(|r| {
                let way = r.way.as_known().expect("way");
                r.vias.iter().map(move |v| (v.via.as_str(), way))
            })
            .collect()
    }
    assert_eq!(ways(pinned), ways(taken));
    assert!(
        pinned
            .rooms
            .iter()
            .all(|r| r.mode.as_known() == Some(Mode::STATED))
    );
    assert_eq!(
        pinned
            .orders
            .iter()
            .map(|o| o.order.as_option())
            .collect::<Vec<_>>(),
        taken
            .orders
            .iter()
            .map(|o| o.order.as_option())
            .collect::<Vec<_>>()
    );
    assert_eq!(
        pinned.orders.iter().map(|o| o.stated).collect::<Vec<_>>(),
        taken
            .orders
            .iter()
            .map(|o| o.stated || o.open)
            .collect::<Vec<_>>()
    );
    assert!(pinned.sides.is_empty());
}
