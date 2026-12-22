// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the lowering program made of `frames_test.py`'s `LowerTest` and
//! `FreeGapsTest` room, `keep_clear`, and `place_again_of` cases
//! (`stick_cases::stick_frames_rooms`): `frames/wide gaps=auto` placed again
//! by the rules at its widened heights (`placed::facing::clearance` == 0 and
//! `faces`), its room holding two gaps of one frame equal (`alike`),
//! per-frame `keep_clear` statement checks and recorded statements through
//! `draw_lowering::lowered` + `draw_finishing::checked`, and
//! `draw_lowering::place_again_of`'s checks on frame-gap count and
//! rule-mandated inter-frame spacing at widened heights.

use std::collections::HashMap;

use draw_lowering::request::ShapeKey;
use placed::facing;
use placement_rust_proto::ledare::rows::{Declarations, StatedGap, stated_gap};
use rows_cases::rect_of;
use statements_rust_proto::ledare::{Cleared, Statement, statement};
use stick_cases::stick_frames_rooms::{frames_at_new_heights, room_holds_gaps_equal};
use stick_cases::stick_schematics::{frames_bottom, frames_top};
use stick_cases::{StickPrepared, frame_gaps, row_gaps, stated_of, try_lower_and_finish};

fn facing_frame<'a>(
    rows: &'a placed_rust_proto::ledare::rows::Rows,
    frame_name: &str,
) -> facing::Frame<'a> {
    let mut owners_by_key: HashMap<ShapeKey, &'a str> = HashMap::new();
    for owner in &rows.owners {
        if let Some(shape) = rows.shapes.get(owner.shape as usize) {
            owners_by_key.insert(ShapeKey::of(shape), &owner.row);
        }
    }
    let mut edges_by_key: HashMap<ShapeKey, placed::Edges> = HashMap::new();
    for edge in &rows.edges {
        if let Some(shape) = rows.shapes.get(edge.shape as usize) {
            let b = edge.bottom.as_option().expect("bottom edge");
            let t = edge.top.as_option().expect("top edge");
            edges_by_key.insert(
                ShapeKey::of(shape),
                ((b.row.clone(), b.above), (t.row.clone(), t.above)),
            );
        }
    }
    let placed_frame = rows
        .frames
        .iter()
        .find(|f| f.name == frame_name)
        .expect("frame");
    let frame_rows: Vec<facing::Row<'a>> = rows
        .rows
        .iter()
        .filter(|r| r.frame == frame_name)
        .map(|r| {
            let env = r.envelope.as_option().expect("row envelope");
            facing::Row {
                name: &r.name,
                offset: r.offset,
                envelope: geometry::Rect::new(env.x0, env.y0, env.x1, env.y1),
                clearance: r.clearance,
                cells: false,
            }
        })
        .collect();
    let shapes: Vec<spacing::Shape<'a>> = placed_frame
        .shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: rect_of(s),
            net: &s.net,
        })
        .collect();
    let owners: Vec<Option<&'a str>> = placed_frame
        .shapes
        .iter()
        .map(|s| owners_by_key.get(&ShapeKey::of(s)).copied())
        .collect();
    let edges: Vec<Option<placed::Edges>> = placed_frame
        .shapes
        .iter()
        .map(|s| edges_by_key.get(&ShapeKey::of(s)).cloned())
        .collect();
    facing::Frame {
        rows: frame_rows,
        shapes,
        owners,
        edges,
        groups: Vec::new(),
        device_class: (!placed_frame.device_class.is_empty())
            .then_some(placed_frame.device_class.as_str()),
        mixed: None,
    }
}

fn unique_row<'a>(
    rows: &'a [placed_rust_proto::ledare::rows::Row],
    name: &str,
) -> &'a placed_rust_proto::ledare::rows::Row {
    let matches: Vec<_> = rows.iter().filter(|r| r.name == name).collect();
    assert_eq!(matches.len(), 1, "expected exactly one row named {name}");
    matches[0]
}

fn faces(placed: &placement_rust_proto::ledare::rows::Placed) -> bool {
    let rows = &placed.rows.as_option().expect("rows").rows;
    let resistor = unique_row(rows, "rz");
    let lowest = unique_row(rows, "ground2");
    let rz_env = resistor.envelope.as_option().expect("rz envelope");
    let g2_env = lowest.envelope.as_option().expect("ground2 envelope");
    g2_env.y0 < rz_env.y1 + resistor.clearance
}

#[test]
fn frames_are_placed_again_by_the_rules_at_their_new_heights() {
    let (prep, found, before, after) = frames_at_new_heights();
    let before_gaps = frame_gaps(&before);
    let [_, before_gap] = before_gaps.as_slice() else {
        panic!("expected 2 frame gaps before, got {before_gaps:?}");
    };
    let after_gaps = frame_gaps(&after);
    let [_, after_gap] = after_gaps.as_slice() else {
        panic!("expected 2 frame gaps after, got {after_gaps:?}");
    };
    assert!(found.frames[1].least < *after_gap);
    assert!(before_gap < after_gap);

    let after_rows = after.rows.as_option().expect("after rows");
    let left = [
        facing_frame(after_rows, "first"),
        facing_frame(after_rows, "second"),
    ];
    let right = facing_frame(after_rows, "compensation");
    let clearance = facing::clearance(
        &prep.placed.inputs.tech,
        tech::LeastRows::default(),
        &left,
        &right,
    )
    .expect("facing clearance");
    assert_eq!(clearance, 0);
    assert!(!faces(&before));
    assert!(faces(&after));
}

#[test]
fn a_frames_room_holds_gaps_of_a_frame_equal() {
    let (alone, held, i, j) = room_holds_gaps_equal();
    let held_gaps = &held.gaps.as_option().expect("held gaps").gaps;
    assert_eq!(held_gaps[i].least, held_gaps[j].least);
    assert_eq!(held.frames.len(), alone.frames.len());
}

#[test]
fn frames_are_placed_again_with_a_gap_between_them_each() {
    // Placed again, every gap between frames has its least, so that none that
    // the lowering may widen stands nearer than the room found: refused
    // without them (`frames_test.py::FreeGapsTest`).
    let prep = StickPrepared::prepare(&frames_top(), "gf180mcuD", None);
    let rows: Vec<i64> = row_gaps(&prep.rows()).into_iter().flatten().collect();
    let error = prep
        .try_place_again(&rows, &[])
        .expect_err("placing frames again with 0 inter-frame gaps must be refused");
    assert_eq!(
        error.said(),
        "two_stages_01d8e8884e84: the frames are placed again with 0 gaps between them, \
         where they have 2"
    );
}

#[test]
fn frames_placed_again_stand_as_the_rules_ask_at_their_new_heights() {
    // Pinned, a gap between frames is what the rules between them ask at
    // their heights, where that is more than stated: BOTTOM's frames, aligned
    // at their bottoms, pinned 0 nm apart, the second stage's gap above its
    // NMOS row widened by 4 um. Placed again, they stand as the rules ask
    // there, exactly: refused at [0, 0], and placed at [860, 0]
    // (`frames_test.py::FreeGapsTest`).
    let placing = |declared: &mut Declarations| {
        declared.gaps = vec![
            StatedGap {
                gap: Some(stated_gap::Gap::Nm(0)),
                ..Default::default()
            },
            StatedGap {
                gap: Some(stated_gap::Gap::Nm(0)),
                ..Default::default()
            },
        ];
    };
    let prep = StickPrepared::prepare(&frames_bottom(), "gf180mcuD", Some(&placing));
    assert_ne!(frame_gaps(&prep.rows()), vec![860, 0]);
    let mut widened: Vec<i64> = row_gaps(&prep.rows()).into_iter().flatten().collect();
    widened[4] += 4000;
    let error = prep
        .try_place_again(&widened, &[0, 0])
        .expect_err("placing frames again at [0, 0] must be refused");
    assert_eq!(
        error.said(),
        "two_stages_01d8e8884e84: frames 'first' and 'second' placed again 0 nm apart, \
         where the gap stated between them, 0, and the rules between their shapes ask \
         exactly 860 nm"
    );
    let again = prep
        .try_place_again(&widened, &[860, 0])
        .expect("placing frames again at the rules' exact [860, 0] must succeed");
    assert_eq!(frame_gaps(&again), vec![860, 0]);
}

fn cleared(rows: &[&str]) -> Statement {
    Statement {
        kind: Some(statement::Kind::Cleared(Box::new(Cleared {
            rows: rows.iter().map(|&r| r.to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

#[test]
fn a_frames_rows_are_kept_clear_and_checked_on_their_own() {
    // finish finds each frame's rows among its own shapes, its dummies and
    // the rows that a statement keeps clear; a statement keeps rows of one
    // frame clear (`frames_test.py::LowerTest`).
    let spec = frames_top();
    for (rows, expected) in [
        (
            &["input", "source"][..],
            "two_stages_01d8e8884e84: keep_clear(\"input\", through=\"source\"): no row named source; \
             the rows are power, load, input, ground",
        ),
        (
            &["nosuch", "load"][..],
            "two_stages_01d8e8884e84: keep_clear(\"nosuch\", through=\"load\"): no row named nosuch; \
             the rows are power, load, input, ground",
        ),
        (
            &["driver", "input"][..],
            "two_stages_01d8e8884e84: keep_clear(\"driver\", through=\"input\"): no row named input; \
             the rows are power2, source, driver, ground2",
        ),
    ] {
        let (mut placed, mut expanded, diagram, _) =
            StickPrepared::prepare_rows(&spec, "gf180mcuD", None);
        expanded.statements.push(cleared(rows));
        let error = try_lower_and_finish(&mut placed, &expanded, spec.diagram, &diagram)
            .expect_err("invalid clear statement must be refused");
        assert_eq!(error, expected);
    }

    let (mut placed, mut expanded, diagram, _) =
        StickPrepared::prepare_rows(&spec, "gf180mcuD", None);
    let clear_input = cleared(&["input"]);
    let clear_driver = cleared(&["driver"]);
    expanded.statements.push(clear_input.clone());
    expanded.statements.push(clear_driver.clone());
    let cells = try_lower_and_finish(&mut placed, &expanded, spec.diagram, &diagram)
        .expect("per-frame clear statements must draw and finish");
    assert!(!cells.is_empty());
    let recorded = stated_of(&placed.drawing);
    assert!(
        recorded.contains(&clear_input),
        "expected {clear_input:?} in recorded statements {recorded:?}"
    );
    assert!(
        recorded.contains(&clear_driver),
        "expected {clear_driver:?} in recorded statements {recorded:?}"
    );
}
