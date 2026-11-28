//! The lowering requests of `ledare/layout/stick/cases/frames_test.py`'s
//! `FreeGapsTest` room cases: `frames/wide gaps=auto` on `gf180mcuD`, placed
//! again by the rules at its widened heights, and its room holding two gaps
//! of one frame equal (`alike`).

use buffa::MessageField;
use lowering_cases::{Given, needed_room, result_of};
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::{Alike, AlikeGap, Statement, statement};

use crate::StickPrepared;
use crate::stick_schematics::frames_wide;

macro_rules! id {
    ($name:literal) => {
        concat!("ledare.layout.stick.cases.frames_test.FreeGapsTest.", $name)
    };
}

/// Each case here by its Python test's id, with its requests, in their order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let mut heights_requests = Vec::new();
    let _ = frames_at_new_heights(&mut heights_requests);
    let mut alike_requests = Vec::new();
    let _ = room_holds_gaps_equal(&mut alike_requests);
    vec![
        (
            id!("test_frames_are_placed_again_by_the_rules_at_their_new_heights"),
            heights_requests,
        ),
        (
            id!("test_a_frames_room_holds_gaps_of_a_frame_equal"),
            alike_requests,
        ),
    ]
}

/// `frames/wide gaps=auto` on `gf180mcuD`: its `needed_room` as first placed,
/// then its lowering (first + drawing) and the rows before and after.
pub fn frames_at_new_heights(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (
    StickPrepared,
    lowering::Room,
    placement_rust_proto::ledare::rows::Placed,
    placement_rust_proto::ledare::rows::Placed,
) {
    let prep = StickPrepared::prepare(&frames_wide(), "gf180mcuD", None);
    let before = prep.rows();
    let room_req = needed_room(prep.first_request(None));
    recorded.push(room_req.clone());
    let room_res = result_of(&room_req);
    let Some(Given::Room(found)) = room_res.result else {
        panic!("expected a Room, got {room_res:?}");
    };
    let mut fresh = StickPrepared::prepare(&frames_wide(), "gf180mcuD", None);
    let (res, moved) = fresh.lower_recorded(fresh.first_request(None), recorded);
    assert!(moved.is_some(), "frames widened");
    let _ = fresh.apply_and_finish(&res, moved);
    let after = fresh.rows();
    (prep, *found, before, after)
}

/// `frames/wide gaps=auto` on `gf180mcuD`: `needed_room` alone, then with two
/// unequal free gaps of one frame held equal by `Alike`, returning both
/// `Room`s and the chosen pair of gap indices `(i, j)`.
pub fn room_holds_gaps_equal(
    recorded: &mut Vec<lowering::LoweringRequest>,
) -> (lowering::Room, lowering::Room, usize, usize) {
    let mut prep = StickPrepared::prepare(&frames_wide(), "gf180mcuD", None);
    let first_room = needed_room(prep.first_request(None));
    recorded.push(first_room.clone());
    let alone_res = result_of(&first_room);
    let Some(Given::Room(alone)) = alone_res.result else {
        panic!("expected alone Room, got {alone_res:?}");
    };
    let gaps = &alone.gaps.as_option().expect("alone room gaps").gaps;
    let (i, j) = (0..gaps.len())
        .flat_map(|i| ((i + 1)..gaps.len()).map(move |j| (i, j)))
        .find(|&(i, j)| {
            let (a, b) = (&gaps[i], &gaps[j]);
            a.frame == b.frame && a.free && b.free && a.least != b.least
        })
        .expect("two unequal free gaps in one frame");
    let alike = Statement {
        kind: Some(statement::Kind::Alike(Box::new(Alike {
            gaps: vec![
                AlikeGap {
                    upper: gaps[i].upper.clone(),
                    lower: gaps[i].lower.clone(),
                    ..Default::default()
                },
                AlikeGap {
                    upper: gaps[j].upper.clone(),
                    lower: gaps[j].lower.clone(),
                    ..Default::default()
                },
            ],
            why: "the test's subject".into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    prep.state(&[alike]);
    let second_room = needed_room(prep.first_request(None));
    recorded.push(second_room.clone());
    let held_res = result_of(&second_room);
    let Some(Given::Room(held)) = held_res.result else {
        panic!("expected held Room, got {held_res:?}");
    };
    (*alone, *held, i, j)
}

/// Helper for tests that build `Statement` values directly.
pub fn no_end_pads_message(why: &str) -> Statement {
    Statement {
        kind: Some(statement::Kind::NoEndPads(Box::new(
            cell_rust_proto::ledare::RelaxationStatement {
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

#[allow(dead_code)]
fn _keep_message_field_import(_: MessageField<Alike>) {}
