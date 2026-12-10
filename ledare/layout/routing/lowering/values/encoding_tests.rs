// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The results' encoding, its own cases: the hand-written messages, each
//! written as messages.py writes its records (its sets sorted), written
//! again as they are; each value that a message gives written back to a
//! message that gives it again, None and none told apart; a work limit and
//! the budget run out written apart, and each refusal of its own kind; an
//! order written of its own fields alone; and a conflict's factor of more
//! than 4300 digits refused, in messages.py's words, of a conflict alone, a
//! room's and a failure's; the limits, each in its field; and an unproven's
//! pair ruled out, or none, written again as it was.

use buffa::{Message, MessageField};
use geometry::Rect;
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
fn the_limits_are_written_each_in_its_field() {
    // Each value its own, so that two written in each other's fields show;
    // one worker is left unset (0), more than one written.
    let message = limits_message(20.0, 200_000, 220.0, 1);
    assert_eq!(
        (
            message.work,
            message.conflicts,
            message.budget,
            message.workers
        ),
        (20.0, 200_000, 220.0, 0)
    );
    let parallel = limits_message(20.0, 200_000, 220.0, 4);
    assert_eq!(
        (
            parallel.work,
            parallel.conflicts,
            parallel.budget,
            parallel.workers
        ),
        (20.0, 200_000, 220.0, 4)
    );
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
    // A drawing whose decide pass drew, which reports no levels of its
    // own, is written again without them.
    let (mut undecided, _) = written::<lowering::Drawn>("DRAWN");
    drop(undecided.decided.take());
    let value = drawn_of_message(&undecided).expect("a drawing whose decide pass drew");
    assert_eq!(drawn_message(&value), undecided);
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
fn an_unproven_pair_ruled_out_and_none_are_told_apart() {
    // An Unproven whose first lack is of a pair ruled out, the written
    // decision's (pa left of pc), with the rows that rule its relation
    // out, as the proof finds them, its lack marked so, written and taken
    // again as it was; and one of none, its lack unmarked, none again: a
    // writer that dropped either, or wrote a lack's mark as a constant,
    // would give the other back.
    let (drawing, _) = written::<lowering::Drawing>("DRAWING");
    let decision =
        decision_of_message(drawing.decision.as_option().expect("a decision")).expect("taken");
    let pair = decision.discovery.passes[0]
        .candidates
        .as_ref()
        .expect("candidates")
        .ruled_out[0]
        .clone();
    let ruled = RuledOut {
        items: pair.items,
        relations: pair
            .relations
            .into_iter()
            .map(|order| results::Ruled {
                order,
                conflict: Conflict {
                    rows: vec![
                        Row::new(&[("pc.x", 1), ("pa.x", -1)], 20, None, "pa left of pc"),
                        Row::new(
                            &[("pa.x", 1), ("pc.x", -1)],
                            -12,
                            None,
                            "pa at most 60 nm left of pc",
                        ),
                    ],
                    grid: 5,
                    factors: Some(vec![BigInt::from(1); 2]),
                    of: 9,
                    stopped: String::new(),
                    off_grid: false,
                    chooses: false,
                    parts: Vec::new(),
                    sites: None,
                },
            })
            .collect(),
    };
    let lack = |ruled_out: bool| failures::Lack {
        first: "pa".into(),
        first_layer: "m1".into(),
        second: "pc".into(),
        second_layer: "m1".into(),
        first_fill: String::new(),
        second_fill: String::new(),
        ruled_out,
        unseparated: true,
    };
    let unseparated = failures::Unseparated {
        first: "pa".into(),
        first_layer: "m1".into(),
        first_net: "a".into(),
        second: "pc".into(),
        second_layer: "m1".into(),
        second_net: "b".into(),
        by: failures::By::None,
        gap: 0,
        statement: String::new(),
        one_net: false,
    };
    for ruled_out in [Some(ruled), None] {
        let failure = Failure::Unproven(failures::Unproven {
            lacking: failures::Lacking::Unseparated(unseparated.clone()),
            lacks: vec![lack(ruled_out.is_some())],
            others: 0,
            ruled_out,
        });
        let message = failure_message(&failure).expect("its factors");
        assert_eq!(error_of_message(&message).expect("taken"), failure);
    }
}

/// What `failure_message` writes of `failure`, which holds no conflict.
fn failure_written(failure: &Failure) -> lowering::__buffa::oneof::failure::Failure {
    failure_message(failure)
        .expect("no factor to refuse")
        .failure
        .expect("a failure's kind")
}

#[test]
fn a_work_limit_and_the_budget_run_out_are_written_apart() {
    use lowering::__buffa::oneof::failure::Failure as F;
    use lowering::__buffa::oneof::work_limit::Limit as L;
    // lowering.proto's WorkLimit: a solve that met its work limit or its
    // conflict limit, or the metric's budget run out, each limit in its own
    // field of the oneof at its value, `out_of_budget` the budget's alone;
    // the pass, a different one each; what met it; and the calls' spent
    // work, each kind in its order, its calls and its units. The work
    // limit and the budget are both doubles, 10 and 110, so that the one
    // written in the other's field shows; a flag written as a constant,
    // either way, writes one of the three wrongly; and the minimum's three
    // calls and 0.75 units, written in each other's fields or after the
    // narrowing's one call, show.
    let spent = vec![
        work::Spent {
            call: Call::Minimum,
            calls: 3,
            units: 0.75,
        },
        work::Spent {
            call: Call::Narrow,
            calls: 1,
            units: 1.5,
        },
    ];
    for (pass, what, limit, written_pass, written_limit, out_of_budget) in [
        (
            Pass::SingleCut,
            "the minimum of b - a",
            Limit::Work(10.0),
            lowering::Pass::SINGLE_CUT,
            L::Work(10.0),
            false,
        ),
        (
            Pass::Decide,
            "the tie-break for a",
            Limit::Conflicts(100_000),
            lowering::Pass::DECIDE,
            L::Conflicts(100_000),
            false,
        ),
        (
            Pass::Draw,
            "",
            Limit::Budget(110.0),
            lowering::Pass::DRAW,
            L::Budget(110.0),
            true,
        ),
        (
            Pass::Room,
            "",
            Limit::Budget(110.0),
            lowering::Pass::ROOM,
            L::Budget(110.0),
            true,
        ),
    ] {
        let failure = Failure::WorkLimit {
            pass,
            limited: Limited {
                what: what.into(),
                limit,
                spent: spent.clone(),
            },
            open: None,
        };
        let F::WorkLimit(written) = failure_written(&failure) else {
            panic!("a work limit: {failure:?}");
        };
        assert_eq!(
            (
                written.out_of_budget,
                written.what.as_str(),
                written.limit.clone(),
                written.r#pass.as_known(),
            ),
            (out_of_budget, what, Some(written_limit), Some(written_pass)),
            "{failure:?}"
        );
        let calls: Vec<_> = written
            .spent
            .iter()
            .map(|s| (s.call.as_known(), s.calls, s.units))
            .collect();
        assert_eq!(
            calls,
            [
                (Some(lowering::spent::Call::MINIMUM), 3, 0.75),
                (Some(lowering::spent::Call::NARROW), 1, 1.5),
            ]
        );
    }
}

#[test]
fn each_refusals_kind_is_written_as_its_own() {
    use lowering::__buffa::oneof::failure::Failure as F;
    use lowering::refused::Kind;
    // lowering.proto's Refused.kind, one for each class of a refusal that
    // stays text: REQUEST for a LayoutError, GEOMETRY for an
    // UnspecifiedGeometry, FAULT for the lowering's own Fault, its text as
    // given. Three classes to three kinds: writing one class as another's
    // kind, a Fault as GEOMETRY among them, writes two rows alike.
    for (kind, text, written_kind) in [
        (
            RefusedKind::Request,
            "w1: unknown terminal w1",
            Kind::REQUEST,
        ),
        (RefusedKind::Geometry, "the box decides x", Kind::GEOMETRY),
        (
            RefusedKind::Fault,
            "the metric solver failed: x: a fault of the solver",
            Kind::FAULT,
        ),
    ] {
        let failure = Failure::Refused {
            kind,
            text: text.into(),
        };
        let F::Refused(written) = failure_written(&failure) else {
            panic!("a refusal: {failure:?}");
        };
        assert_eq!(
            (written.kind.as_known(), written.text.as_str()),
            (Some(written_kind), text),
            "{failure:?}"
        );
    }
}

#[test]
fn an_order_is_written_of_its_own_fields_alone() {
    let (drawn, bytes) = written::<lowering::Drawn>("DRAWN");
    // The written result's first order again, with a field that its file
    // doesn't know, 99, a varint, which the decoding keeps and an order's
    // record, which holds its fields alone, doesn't.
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
        parts: Vec::new(),
        sites: None,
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

#[test]
fn a_drawn_shapes_relaxed_strip_preserves_its_identity_and_rectangle() {
    let (mut message, _) = written::<lowering::Drawn>("DRAWN");
    message.shapes[0]
        .shape
        .get_or_insert_default()
        .relaxed_strip = true;
    let taken = drawn_of_message(&message).expect("relaxed strip is a flag");
    let (owner, shape) = &taken.shapes[0];
    // Shape equality omits provenance; check source and the flag explicitly.
    assert_eq!(owner, "w");
    assert_eq!((shape.layer.as_str(), shape.net.as_str()), ("m2", "x"));
    assert_eq!(shape.rect, Rect::new(0, 0, 100, 100));
    assert_eq!((shape.source, shape.relaxed_strip), (1, true));
    assert_eq!(drawn_message(&taken).shapes, message.shapes);
}

#[test]
fn duplicate_kept_statements_survive_in_their_input_order() {
    let (mut message, _) = written::<lowering::Drawn>("DRAWN");
    let spaced = message.kept[0].clone();
    let widened = message.kept[1].clone();
    let same_metal = message.kept[2].clone();
    message.kept = vec![
        spaced.clone(),
        widened.clone(),
        spaced.clone(),
        same_metal.clone(),
    ];
    let taken = drawn_of_message(&message).expect("kept is a list, not a set");
    assert_eq!(taken.kept.len(), 4);
    assert_eq!(taken.kept[0], taken.kept[2]);
    assert_ne!(taken.kept[0], taken.kept[1]);
    // The width interrupts the duplicate; the distinct final same metal makes
    // reversing the list observable as well as preserving multiplicity.
    assert_eq!(
        drawn_message(&taken).kept,
        [spaced.clone(), widened, spaced, same_metal]
    );
}

#[test]
fn empty_drawing_and_empty_discovery_do_not_erase_each_other() {
    for (clear_drawing, cause) in [
        (true, "empty drawing leaves discovery intact"),
        (false, "empty discovery leaves the drawing intact"),
    ] {
        let (mut message, _) = written::<lowering::Drawn>("DRAWN");
        if clear_drawing {
            message.points.clear();
            message.shapes.clear();
            message.kept.clear();
            message.orders_found.clear();
            message.named_cuts.clear();
            message.vias_found.clear();
        } else {
            *message.discovery.get_or_insert_default() = Default::default();
        }
        let taken = drawn_of_message(&message).expect(cause);
        let encoded = drawn_message(&taken);
        if clear_drawing {
            assert!(taken.points.is_empty() && taken.shapes.is_empty());
            assert!(taken.kept.is_empty() && taken.named_cuts.is_empty());
            assert!(taken.orders_found.is_empty());
            assert!(taken.vias_found.is_empty());
            assert_eq!(
                taken.discovery.groups,
                [vec!["u".to_string(), "v".to_string()]]
            );
            assert_eq!(taken.discovery.passes.len(), 1);
            assert_eq!(
                taken.discovery.passes[0]
                    .clusters
                    .as_ref()
                    .expect("clusters")
                    .gaps
                    .get("via1"),
                Some(&(360, 405))
            );
        } else {
            assert!(taken.discovery.groups.is_empty() && taken.discovery.passes.is_empty());
            assert_eq!(taken.shapes[0].1.rect, Rect::new(0, 0, 100, 100));
            assert_eq!(taken.named_cuts[0].cut.rect, Rect::new(10, 10, 60, 60));
            assert_eq!(taken.kept.len(), 3);
            // drawn.txtpb's rooms: u's at x, of u and w; v's at one cut;
            // t's at y.
            assert_eq!(
                taken.choices.ways().into_iter().collect::<Vec<_>>(),
                [("t", Way::Y), ("u", Way::X), ("v", Way::One), ("w", Way::X)]
            );
        }
        // Every untouched result submessage is a field copy, including the
        // cuts kept, the choices' values, the runs and the bounds retained
        // when the drawable payload was cleared.
        assert_eq!(encoded.discovery, message.discovery, "{cause}");
        assert_eq!(encoded.shapes, message.shapes, "{cause}");
        assert_eq!(encoded.named_cuts, message.named_cuts, "{cause}");
        assert_eq!(encoded.kept, message.kept, "{cause}");
        assert_eq!(encoded.choices, message.choices, "{cause}");
        assert_eq!(encoded.cuts_kept, message.cuts_kept, "{cause}");
        assert_eq!(encoded.runs, message.runs, "{cause}");
        assert_eq!(encoded.access_bounds, message.access_bounds, "{cause}");
    }
}
