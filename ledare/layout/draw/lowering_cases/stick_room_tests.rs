//! What the production drawer diagnostic path (`draw_lowering::failed_of`)
//! makes of `room_test.py`'s three direct-`apply_lowering` `RoomTest` cases
//! (`stick_cases::stick_room`).

use draw_inputs::Failure;
use draw_lowering::{Refusal, RoomRecord};
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use stick_cases::stick_room::{conflict_across_x, on_free_gaps, where_no_gaps_would_do};

fn assert_constraint_failure(res: &lowering::Result) {
    let Some(Given::Failure(f)) = &res.result else {
        panic!("expected Failure, got {res:?}");
    };
    assert!(
        matches!(
            f.failure,
            Some(lowering::__buffa::oneof::failure::Failure::Conflict(_))
        ),
        "expected ConstraintFailure, got {f:?}"
    );
}

fn refused_words(refusal: &Refusal) -> &str {
    let Failure::Refused(words) = &refusal.failure else {
        panic!("expected Failure::Refused, got {:?}", refusal.failure);
    };
    words
}

#[test]
fn a_conflict_across_x_says_nothing_of_the_rows() {
    let mut recorded = Vec::new();
    let (first_res, refusal) = conflict_across_x(&mut recorded);
    assert_constraint_failure(&first_res);
    let lowering = refusal.lowering.as_deref().expect("lowering refusal");
    assert_eq!(lowering.room, Some(RoomRecord::None));
    let message = refused_words(&refusal);
    assert_eq!(
        message,
        "contradictory geometry constraints: these 2 can't all hold, as they add up to 0 >= 0.03 \
         um:\n  right_pin: native m1 pin window lower x (the m1 that lands on it, 0.26 um wide, \
         is wider than the window, 0.23 um): right_pin.x >= 7.615 um\n  right_pin: native m1 pin \
         window upper x (the m1 that lands on it, 0.26 um wide, is wider than the window, 0.23 \
         um): right_pin.x <= 7.585 um"
    );
    assert!(!message.contains("room"), "unexpected 'room' in: {message}");
}

#[test]
fn where_no_gaps_would_do_the_error_says_so() {
    let mut recorded = Vec::new();
    let (first_res, refusal) = where_no_gaps_would_do(&mut recorded);
    assert_constraint_failure(&first_res);
    let lowering = refusal.lowering.as_deref().expect("lowering refusal");
    let Some(RoomRecord::Found(room)) = &lowering.room else {
        panic!("expected RoomRecord::Found, got {:?}", lowering.room);
    };
    assert!(!room.gaps.is_set(), "expected no gaps, got {:?}", room.gaps);
    let conflict = room.conflict.as_option().expect("room conflict");
    assert_eq!(conflict.rows.len(), 3);
    let message = refused_words(&refusal);
    let lead = "\nMore room between the rows wouldn't let them all hold: whatever \
                the gaps, every row's order and x kept: these 3 can't all hold";
    let (_, after_lead) = message
        .split_once(lead)
        .unwrap_or_else(|| panic!("expected {lead:?} in:\n{message}"));
    assert!(
        after_lead.contains("order above: row.tail below via"),
        "{message}"
    );
    assert!(after_lead.contains("$row.tail >= pin.y"), "{message}");
}

#[test]
fn on_free_gaps_the_error_leads_with_what_no_gaps_fix() {
    let mut recorded = Vec::new();
    let free_lead = "contradictory geometry constraints, whatever the gaps between the rows, \
                     every row's order and x kept: these 3 can't all hold";
    let pinned_suffix = "\nMore room between the rows wouldn't let them all hold: whatever \
                         the gaps, every row's order and x kept: these 3 can't all hold";
    for (leads, first_res, refusal) in on_free_gaps(&mut recorded) {
        assert_constraint_failure(&first_res);
        let lowering = refusal.lowering.as_deref().expect("lowering refusal");
        let message = refused_words(&refusal);
        assert_eq!(
            message.starts_with(free_lead),
            leads,
            "leads={leads}:\n{message}"
        );
        assert!(message.contains("$row.tail >= pin.y"), "{message}");
        if leads {
            assert_eq!(lowering.room, None);
            assert!(
                message.contains("order above: row.tail below via"),
                "{message}"
            );
            assert!(
                !message.contains(pinned_suffix),
                "unexpected pinned suffix on free gaps:\n{message}"
            );
        } else {
            let Some(RoomRecord::Found(room)) = &lowering.room else {
                panic!("expected RoomRecord::Found, got {:?}", lowering.room);
            };
            assert!(!room.gaps.is_set());
            assert!(
                message.contains(pinned_suffix),
                "expected pinned suffix on pinned gaps:\n{message}"
            );
        }
    }
}
