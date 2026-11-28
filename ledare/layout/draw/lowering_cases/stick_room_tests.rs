//! What the production drawer diagnostic path (`draw_lowering::failed_of`),
//! pre-routing shape guards (`draw_lowering::lowered`), and applied choices
//! (`draw_lowering::applied::applied`) make of `room_test.py` and
//! `orders_test.py`'s cases (`stick_cases::stick_room`, `landings/track`,
//! `crossings/latch`).

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{Rect as RectMessage, Shape, shape};
use draw_inputs::Failure;
use draw_lowering::{Refusal, RoomRecord, Said};
use graph_rust_proto::ledare::routing::spatial_order::Direction;
use lowering_cases::Given;
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::ordered::Relation;
use stick_cases::stick_frames_rooms::no_end_pads_message;
use stick_cases::stick_room::{conflict_across_x, on_free_gaps, where_no_gaps_would_do};
use stick_cases::stick_schematics::{crossings_latch, landings_track};
use stick_cases::{StickPrepared, at_gaps, row_gaps};

const PRE_ROUTING_REFUSAL: &str = "\
landing_track_255c70439c80: the routing needs the rows further apart, but shapes, pins, blocks or \
passives drawn before the routing would no longer stand where the rows are: draw them after it, \
or pin the gaps (place_rows's gaps as numbers, or place_frames's and its frames')";

fn m4_block_shape() -> Shape {
    Shape {
        layer: "m4".into(),
        net: "x".into(),
        rect: MessageField::some(RectMessage {
            x0: 30_000,
            y0: 0,
            x1: 30_500,
            y1: 500,
            ..Default::default()
        }),
        source: shape::Source::BLOCK.into(),
        ..Default::default()
    }
}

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

#[test]
fn nothing_drawn_after_the_rows_is_left_behind() {
    // A shape added after row placement (counts != after_rows while
    // before_rows == [0, 0, 0]): forcing the free gaps to widen must trip the
    // first half of `lowering.rs`'s `alone` guard and refuse before moving
    // the rows.
    let placing = at_gaps(&[None, None]);
    let (mut placed, mut expanded, diagram, _) =
        StickPrepared::prepare_rows(&landings_track(), "gf180mcuD", Some(&placing));
    expanded
        .statements
        .push(no_end_pads_message("the test's subject isn't the rooms"));
    let before_gaps = row_gaps(&draw_lowering::placed_of(&placed.drawing).expect("placed rows"));
    assert_eq!(placed.drawing.rows.before_rows, vec![0, 0, 0]);
    placed.drawing.cell.shapes.push(m4_block_shape());
    let counts = vec![
        placed.drawing.cell.shapes.len(),
        placed.drawing.cell.pins.len(),
        placed.drawing.cell.placements.len(),
    ];
    assert_ne!(counts, placed.drawing.rows.after_rows);
    let block = placed.inputs.package.top.clone();
    let said = Said {
        block: &block,
        name: "landings_track.stk",
        path: diagram.as_os_str(),
        script: false,
    };
    let refusal =
        draw_lowering::lowered(&mut placed.drawing, &placed.inputs, &expanded, &said, &[])
            .err()
            .expect("widening must refuse when shapes were drawn after row placement");
    assert_eq!(refused_words(&refusal), PRE_ROUTING_REFUSAL);
    assert_eq!(
        row_gaps(&draw_lowering::placed_of(&placed.drawing).expect("placed rows")),
        before_gaps
    );
}

#[test]
fn nothing_drawn_before_the_rows_is_left_behind() {
    // A shape already in the cell before row placement (counts == after_rows
    // while before_rows == [1, 0, 0]): forcing the free gaps to widen must
    // trip the second half of `lowering.rs`'s `alone` guard and refuse before
    // moving the rows.
    let placing = at_gaps(&[None, None]);
    let (mut placed, mut expanded, diagram, _) =
        StickPrepared::prepare_rows(&landings_track(), "gf180mcuD", Some(&placing));
    expanded
        .statements
        .push(no_end_pads_message("the test's subject isn't the rooms"));
    let before_gaps = row_gaps(&draw_lowering::placed_of(&placed.drawing).expect("placed rows"));
    placed.drawing.cell.shapes.insert(0, m4_block_shape());
    placed.drawing.rows.before_rows = vec![1, 0, 0];
    placed.drawing.rows.native_at[0] += 1;
    placed.drawing.rows.native_at[1] += 1;
    placed.drawing.rows.after_rows[0] = placed.drawing.cell.shapes.len();
    let counts = vec![
        placed.drawing.cell.shapes.len(),
        placed.drawing.cell.pins.len(),
        placed.drawing.cell.placements.len(),
    ];
    assert_eq!(counts, placed.drawing.rows.after_rows);
    let block = placed.inputs.package.top.clone();
    let said = Said {
        block: &block,
        name: "landings_track.stk",
        path: diagram.as_os_str(),
        script: false,
    };
    let refusal =
        draw_lowering::lowered(&mut placed.drawing, &placed.inputs, &expanded, &said, &[])
            .err()
            .expect("widening must refuse when shapes were drawn before row placement");
    assert_eq!(refused_words(&refusal), PRE_ROUTING_REFUSAL);
    assert_eq!(
        row_gaps(&draw_lowering::placed_of(&placed.drawing).expect("placed rows")),
        before_gaps
    );
}

#[test]
fn latch_applied_choices_match_raw_solver_orders() {
    // `draw_lowering::applied::applied` (`applied::choices` in `applied.rs`)
    // must record the latch's nonempty completed orders onto `drawing.choices`,
    // matching the raw `lowering::Result` returned by `lower` (independent of
    // `draw`'s `--drawn` / `--choices` files).
    let (mut placed, expanded, diagram, _) =
        StickPrepared::prepare_rows(&crossings_latch(), "gf180mcuD", None);
    let block = placed.inputs.package.top.clone();
    let said = Said {
        block: &block,
        name: "crossings_latch.stk",
        path: diagram.as_os_str(),
        script: false,
    };
    let lowered =
        draw_lowering::lowered(&mut placed.drawing, &placed.inputs, &expanded, &said, &[])
            .unwrap_or_else(|r| panic!("latch unexpectedly refused: {}", r.failure.said()));
    let raw = lowering::Result::decode_from_slice(&lowered.result).expect("raw lowering Result");
    let Some(Given::Drawn(raw_drawn)) = raw.result else {
        panic!("expected Drawn from raw solver result, got {raw:?}");
    };
    assert!(
        !raw_drawn.orders.is_empty(),
        "expected latch to complete open orders"
    );
    let expected: Vec<(String, String, Relation, Vec<String>)> = raw_drawn
        .orders
        .iter()
        .map(|o| {
            let relation = match o.direction.as_known() {
                Some(Direction::LEFT_TO_RIGHT) => Relation::LEFT_OF,
                Some(Direction::BOTTOM_TO_TOP) => Relation::BELOW,
                other => panic!("unexpected order direction: {other:?}"),
            };
            assert_eq!(o.items.len(), 2, "expected pair in {o:?}");
            (
                o.items[0].clone(),
                o.items[1].clone(),
                relation,
                o.layers.clone(),
            )
        })
        .collect();
    draw_lowering::applied::applied(
        &mut placed.drawing,
        &placed.inputs,
        &lowered.result,
        lowered.moved,
        &lowered.choices,
    )
    .unwrap_or_else(|r| panic!("applied failed: {}", r.failure.said()));
    assert_eq!(placed.drawing.choices.len(), 1);
    let applied_choices =
        lowering::Choices::decode_from_slice(&placed.drawing.choices[0]).expect("applied Choices");
    let recorded: Vec<(String, String, Relation, Vec<String>)> = applied_choices
        .orders
        .iter()
        .map(|taken| {
            let ordered = taken.order.as_option().expect("OrderTaken.order");
            (
                ordered.first.clone(),
                ordered.second.clone(),
                ordered.relation.as_known().expect("Ordered.relation"),
                ordered.layers.clone(),
            )
        })
        .collect();
    assert_eq!(recorded, expected);
}
