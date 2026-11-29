// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! requests_test.py's `StatedBackTest` (stated.rs): what a first request's
//! lowering reports of its open choices, stated back by the statements that
//! routing/pins.py's `pinning` made of the report (pins_cases.txtpb), the
//! gaps pinned, draws the same shapes at the same points, and reports each
//! choice as stated. A report that named a gap of the rows as the first
//! request placed them, a room's other way, or an order's other relation
//! would pin other shapes.

use std::collections::{BTreeMap, BTreeSet};

use buffa::Message;
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::cut_choice::Way;
use lowering_rust_proto::ledare::lowering::room_taken::Mode;
use placed_rust_proto::ledare::rows::gap::Gap;
use rows_cases::stated::{
    StatedBack, assert_stated_back, each_way, frames_stated, matched_stated, narrowed, stated_room,
    two_choices,
};

/// `run`'s report stated back draws what it drew (request_checks.py's
/// `assert_stated_back`), the report the one that its case recorded.
fn held(run: &StatedBack) {
    assert_stated_back(&run.derived, &run.stated, recorded(&run.case));
}

/// The report that `case` recorded.
fn recorded(case: &pins_cases_rust_proto::ledare::routing::PinsCase) -> &lowering::Choices {
    case.choices.as_option().expect("the case's choices")
}

/// What `drawn` reported of its open choices.
fn choices(drawn: &lowering::Drawn) -> &lowering::Choices {
    drawn.choices.as_option().expect("its choices")
}

/// The gap as the first request's rows stated it.
fn stated(gap: &lowering::GapTaken) -> Option<Gap> {
    gap.stated.as_option().and_then(|s| s.gap.clone())
}

/// The room that the choice `name` took, the one of that name.
fn room<'a>(choices: &'a lowering::Choices, name: &str) -> &'a lowering::RoomTaken {
    let rooms: Vec<_> = choices.rooms.iter().filter(|r| r.choice == name).collect();
    let [room] = rooms[..] else {
        panic!("one room of {name}: {rooms:?}");
    };
    room
}

/// VIAS on the rows: the gap between upper and lower, auto, which the
/// solve widens for x's wide track, reported where the drawing request
/// stood the rows, not where the first request placed them; and u's and
/// v's rooms of one cut layer, each a choice of the solve's, reported by
/// the default mode (auto). STACKED's rooms take both of their stacks' cut
/// layers.
#[test]
fn the_rows_gap_and_each_ways_rooms_stated_back_draw_the_same() {
    for (run, cuts) in each_way()
        .iter()
        .zip([&["via1"][..], &["via1", "via2"][..]])
    {
        held(run);
        let placed = run.given.rows();
        let rows = &placed.rows.as_option().expect("the rows").rows;
        let envelope = |n: usize| rows[n].envelope.as_option().expect("its envelope");
        let between = envelope(0).y0 - envelope(1).y1;
        let taken = choices(&run.derived);
        let [widened, pinned] = &taken.gaps[..] else {
            panic!("two gaps: {:?}", taken.gaps);
        };
        assert_eq!(
            (stated(widened), stated(pinned)),
            (Some(Gap::AtLeast(0)), Some(Gap::Nm(0)))
        );
        assert!(widened.nm > between, "{} > {between}", widened.nm);
        let modes: BTreeMap<&str, Option<Mode>> = taken
            .rooms
            .iter()
            .map(|r| (r.choice.as_str(), r.mode.as_known()))
            .collect();
        assert_eq!(
            modes,
            BTreeMap::from([("u", Some(Mode::AUTO)), ("v", Some(Mode::AUTO))])
        );
        let taken_cuts: BTreeMap<&str, BTreeSet<&str>> = taken
            .rooms
            .iter()
            .flat_map(|r| &r.vias)
            .map(|v| (v.via.as_str(), v.cuts.iter().map(String::as_str).collect()))
            .collect();
        let cuts: BTreeSet<&str> = cuts.iter().copied().collect();
        assert_eq!(
            taken_cuts,
            BTreeMap::from([("u", cuts.clone()), ("v", cuts)])
        );
    }
}

/// VIAS with v's one cut stated: v's room stated, u's the solve's, each
/// reported so, and u's alone stated back.
#[test]
fn a_stated_room_is_reported_stated_and_left_as_it_is() {
    let run = stated_room();
    held(&run);
    let rooms: BTreeMap<&str, (Option<Way>, Option<Mode>)> = choices(&run.derived)
        .rooms
        .iter()
        .map(|r| (r.choice.as_str(), (r.way.as_known(), r.mode.as_known())))
        .collect();
    assert_eq!(
        rooms,
        BTreeMap::from([
            ("u", (Some(Way::Y), Some(Mode::AUTO))),
            ("v", (Some(Way::ONE_CUT), Some(Mode::STATED))),
        ])
    );
}

/// VIAS's drawing request, its decision's choice v kept and v added to the
/// later choice u, v's option x and u's y: the footprints read a via of two
/// choices by the later, so both draw y, each via's way its room's; and the
/// report gives the one room that drew them, u's, which stated back draws
/// the same shapes. The choices' own memberships would report v's room at x
/// too, which no via drew, whose statement contradicts u's.
#[test]
fn a_via_that_two_choices_name_is_reported_in_the_room_that_drew_it() {
    let run = two_choices();
    let drawn = choices(&run.drawn);
    assert_eq!(drawn.encode_to_vec(), recorded(&run.case).encode_to_vec());
    assert_eq!(
        lowering_cases::ways(drawn),
        [("u".to_string(), Way::Y), ("v".to_string(), Way::Y)]
    );
    let rooms: Vec<(&str, Vec<&str>, Option<Way>)> = drawn
        .rooms
        .iter()
        .map(|r| {
            (
                r.choice.as_str(),
                r.vias.iter().map(|v| v.via.as_str()).collect(),
                r.way.as_known(),
            )
        })
        .collect();
    assert_eq!(rooms, [("u", vec!["u", "v"], Some(Way::Y))]);
    assert_eq!(run.stated.points, run.drawn.points);
    assert_eq!(run.stated.shapes, run.drawn.shapes);
}

/// VIAS's drawing request, its first request stating nothing, its
/// decision's choice u offered two cuts along x alone, taken so, where the
/// open solve takes y: the drawing reports u's room at x, of one way by its
/// mode, which no statement gives (`stated` false). Stated back, `pinning`
/// states it, and the lowering draws the same points and shapes, u's stated
/// now. A pinning that took a room of one way for the layout's own would
/// leave u to the solve, which takes y, its cuts other rectangles. The
/// decision is the first request's with u stated so, whose point, which the
/// drawing draws, is its decide pass's with u at x; its first request is
/// then the layout's, which states nothing.
#[test]
fn a_room_that_a_drawing_request_narrows_to_one_way_is_pinned() {
    let (derived, run) = narrowed();
    let way_of_u = lowering_cases::ways(choices(&derived))
        .into_iter()
        .find(|(via, _)| via == "u")
        .map(|(_, way)| way);
    assert_eq!(way_of_u, Some(Way::Y));
    let decision = run.message.decision.as_option().expect("its decision");
    let us: Vec<_> = decision.choices.iter().filter(|c| c.name == "u").collect();
    let [u] = us[..] else {
        panic!("one choice u: {us:?}");
    };
    let offered: Vec<Vec<Option<Way>>> = u
        .options
        .iter()
        .map(|o| o.ways.iter().map(|w| w.way.as_known()).collect())
        .collect();
    assert_eq!(offered, [vec![Some(Way::X); u.options[0].ways.len()]]);
    // By its place among its every way: x, y and one cut.
    let chosen: Vec<i64> = decision
        .chosen
        .iter()
        .filter(|c| c.choice == "u")
        .map(|c| c.option)
        .collect();
    assert_eq!(chosen, [0]);
    let drawn = choices(&run.drawn);
    assert_eq!(drawn.encode_to_vec(), recorded(&run.case).encode_to_vec());
    let at = room(drawn, "u");
    assert_eq!(
        (at.way.as_known(), at.mode.as_known(), at.stated),
        (Some(Way::X), Some(Mode::STATED), false)
    );
    assert_eq!(run.stated.points, run.drawn.points);
    assert_eq!(run.stated.shapes, run.drawn.shapes);
    let at = room(choices(&run.stated), "u");
    assert_eq!((at.way.as_known(), at.stated), (Some(Way::X), true));
}

/// FRAMES: the gap between the two frames, auto, which the solve widens
/// for x's wide column, and each frame's gap between its row and its tap,
/// reported by their frames.
#[test]
fn the_frames_gaps_stated_back_draw_the_same() {
    let run = frames_stated();
    held(&run);
    let placed = run.given.rows();
    let frames = &placed.rows.as_option().expect("the rows").frames;
    let [left, right] = &frames[..] else {
        panic!("two frames: {frames:?}");
    };
    let (left, right) = (
        left.envelope.as_option().expect("its envelope"),
        right.envelope.as_option().expect("its envelope"),
    );
    let taken = choices(&run.derived);
    let [between] = &taken.frame_gaps[..] else {
        panic!("one gap between frames: {:?}", taken.frame_gaps);
    };
    assert_eq!(
        (between.left.as_str(), between.right.as_str()),
        ("one", "two")
    );
    assert!(between.nm > right.x0 - left.x1, "{}", between.nm);
    let gaps: Vec<(&str, &str, &str)> = taken
        .gaps
        .iter()
        .map(|g| (g.upper.as_str(), g.lower.as_str(), g.frame.as_str()))
        .collect();
    assert_eq!(gaps, [("left", "lt", "one"), ("right", "rt", "two")]);
}

/// The matched pair's columns under equal coverage, whose pins stand within
/// the pair's row and move with it: the gap that the solve widens and the
/// one that the layout pins, 1000 nm.
#[test]
fn the_matched_rows_gaps_stated_back_draw_the_same() {
    let run = matched_stated();
    held(&run);
    let gaps: Vec<Option<Gap>> = choices(&run.derived).gaps.iter().map(stated).collect();
    assert_eq!(gaps, [Some(Gap::AtLeast(0)), Some(Gap::Nm(1000))]);
}
