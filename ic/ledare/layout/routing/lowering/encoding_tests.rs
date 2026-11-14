//! The results' encoding, its own cases, which stay after the Python's
//! encoders go (message_cases_tests.rs holds it to their bytes while they
//! stand): the hand-written messages, each written as messages.py writes
//! its records (its sets sorted), written again as they are; each value
//! that a message gives written back to a message that gives it again,
//! None and none told apart; an order written of its own fields alone; and
//! a conflict's factor of more than 4300 digits refused, in messages.py's
//! words, of a conflict alone, a room's and a failure's.

use buffa::{Message, MessageField};
use num_bigint::BigInt;

use super::*;
use crate::{
    decision_of_message, drawn_of_message, error_of_message, room_of_message,
    room_request_of_message,
};

fn runfile(variable: &str) -> Vec<u8> {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(variable).expect("an rlocation path");
    std::fs::read(runfiles.rlocation(&path).expect("the file")).expect("its bytes")
}

/// testdata/room.txtpb, drawn.txtpb and failure.txtpb, and drawing.txtpb's
/// decision and room_request.txtpb's conflict, as the build writes them.
fn written<M: Message>(variable: &str) -> (M, Vec<u8>) {
    let bytes = runfile(variable);
    (M::decode_from_slice(&bytes).expect("it decodes"), bytes)
}

#[test]
fn the_written_results_are_written_again_as_they_are() {
    let (room, bytes) = written::<lowering::Room>("ROOM");
    let value = room_of_message(&room).expect("the written room");
    assert_eq!(
        room_message(&value).expect("its factors").encode_to_vec(),
        bytes
    );
    let (drawn, bytes) = written::<lowering::Drawn>("DRAWN");
    let value = drawn_of_message(&drawn).expect("the written result");
    assert_eq!(drawn_message(&value).encode_to_vec(), bytes);
    let (failure, bytes) = written::<lowering::Failure>("FAILURE");
    let value = error_of_message(&failure).expect("the written failure");
    assert_eq!(
        failure_message(&value)
            .expect("its factors")
            .encode_to_vec(),
        bytes
    );
    let (drawing, _) = written::<lowering::Drawing>("DRAWING");
    let decision = drawing.decision.as_option().expect("a decision");
    let value = decision_of_message(decision).expect("the written decision");
    assert_eq!(decision_message(&value), *decision);
    let (request, _) = written::<lowering::RoomRequest>("ROOM_REQUEST");
    let conflict = request.conflict.as_option().expect("a conflict");
    let value = room_request_of_message(&request).expect("the written request");
    assert_eq!(
        conflict_message(&value.conflict).expect("its factors"),
        *conflict
    );
}

#[test]
fn a_rooms_none_and_its_none_are_told_apart() {
    let (room, _) = written::<lowering::Room>("ROOM");
    let value = room_of_message(&room).expect("the written room");
    let again = |r: &Room| room_of_message(&room_message(r).expect("its factors")).expect("taken");
    for edit in [
        |r: &mut Room| r.gaps = None,
        |r: &mut Room| r.gaps = Some(Vec::new()),
        |r: &mut Room| r.conflict = None,
        |r: &mut Room| r.undetermined = None,
        |r: &mut Room| r.undetermined = Some(results::Undetermined { names: None }),
        |r: &mut Room| {
            r.undetermined = Some(results::Undetermined {
                names: Some(Vec::new()),
            })
        },
    ] {
        let mut edited = value.clone();
        edit(&mut edited);
        assert_eq!(again(&edited), edited);
    }
    // Present though empty, as messages.py's `present` sets it.
    let mut none = value.clone();
    none.gaps = Some(Vec::new());
    let message = room_message(&none).expect("its factors");
    assert!(message.gaps.is_set() && message.gaps.gaps.is_empty());
}

#[test]
fn a_conflicts_optional_bounds_and_factors_are_told_apart() {
    let (room, _) = written::<lowering::Room>("ROOM");
    let value = room_of_message(&room).expect("the written room");
    let mut conflict = value.conflict.clone().expect("a conflict");
    conflict.rows[0].upper = Some(0);
    conflict.rows[1].upper = None;
    let message = conflict_message(&conflict).expect("its factors");
    assert_eq!(
        (message.rows[0].upper, message.rows[1].upper),
        (Some(0), None)
    );
    conflict.factors = None;
    assert!(!conflict_message(&conflict).expect("none").factors.is_set());
    conflict.factors = Some(Vec::new());
    let message = conflict_message(&conflict).expect("none");
    assert!(message.factors.is_set() && message.factors.factors.is_empty());
}

#[test]
fn a_failures_none_and_its_none_are_told_apart() {
    let (failure, _) = written::<lowering::Failure>("FAILURE");
    let Failure::Constraint(written) = error_of_message(&failure).expect("the written failure")
    else {
        panic!("a constraint's failure");
    };
    let again = |c: &ConstraintFailure| {
        let message = failure_message(&Failure::Constraint(c.clone())).expect("its factors");
        error_of_message(&message).expect("taken")
    };
    let mut none = written.clone();
    none.crossings = None;
    assert_eq!(again(&none), Failure::Constraint(none.clone()));
    let mut empty = written.clone();
    empty.crossings = Some(Default::default());
    assert_eq!(again(&empty), Failure::Constraint(empty.clone()));
    let mut held = written.clone();
    held.held = Some(Held::OffGrid);
    held.conflict = None;
    assert_eq!(again(&held), Failure::Constraint(held));
}

#[test]
fn an_order_is_written_of_its_own_fields_alone() {
    let (drawn, bytes) = written::<lowering::Drawn>("DRAWN");
    // The written result's first order again, with a field that its file
    // doesn't know, 99, a varint, which the decoding keeps and the Python's
    // record doesn't.
    let mut order = drawn.orders[0].encode_to_vec();
    order.extend([0x98, 0x06, 0x01]);
    let mut odd = drawn.clone();
    odd.orders[0] = SpatialOrder::decode_from_slice(&order).expect("the order decodes");
    assert_ne!(odd.orders[0], drawn.orders[0]);
    let value = drawn_of_message(&odd).expect("taken");
    assert_eq!(drawn_message(&value).encode_to_vec(), bytes);
}

/// A conflict of one row whose factor is `factor`.
fn conflict_of(factor: BigInt) -> Conflict {
    Conflict {
        rows: vec![Row::new(&[("p.y", 1)], 1, None, "p")],
        grid: 5,
        factors: Some(vec![factor]),
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
    }
}

#[test]
fn a_factor_of_more_than_4300_digits_is_refused() {
    let past = BigInt::from(10).pow(4300);
    let refused = "a conflict's factor 0: more than the 4300 digits that a factor may have";
    for factor in [past.clone(), -past.clone()] {
        let conflict = conflict_of(factor);
        assert_eq!(conflict_message(&conflict).err().as_deref(), Some(refused));
        let room = Room {
            gaps: None,
            of: String::new(),
            conflict: Some(conflict.clone()),
            frames: Vec::new(),
            framed: false,
            undetermined: None,
        };
        assert_eq!(room_message(&room).err().as_deref(), Some(refused));
        let failure = Failure::Constraint(ConstraintFailure {
            held: Some(Held::Unheld),
            conflict: Some(conflict),
            reason: String::new(),
            lead: Lead::Conflict,
            notes: Vec::new(),
            orders: Vec::new(),
            crossings: None,
        });
        assert_eq!(failure_message(&failure).err().as_deref(), Some(refused));
    }
    // Of 4300 digits, written as `str` writes it.
    for (factor, text) in [
        (&past - 1, "9".repeat(4300)),
        (1 - &past, format!("-{}", "9".repeat(4300))),
    ] {
        let message = conflict_message(&conflict_of(factor)).expect("4300 digits");
        assert_eq!(message.factors.factors, [text]);
    }
    let message = conflict_message(&conflict_of(BigInt::from(0))).expect("0");
    assert_eq!(
        message.factors,
        MessageField::some(lowering::Factors {
            factors: vec!["0".into()],
            ..Default::default()
        })
    );
}
