// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program drew or refused of the layouts of no rows
//! (lowering_cases' `no_rows`).

use lowering_cases::no_rows::{NET, arrays_before, own_net, unheld};
use lowering_cases::{Given, drawn, first, result_of};
use lowering_rust_proto::ledare::lowering;

/// A via ordered beside an array of cuts drawn before the routing keeps
/// the array's space from it, where the order once kept the m2 pads' space
/// and stood the cut within the decks' reach under the array's; an object
/// of m2 alone would hold none of the cuts (graph_order.rs's
/// `Holders::holder`) (arrays_before_test.py).
#[test]
fn a_via_ordered_beside_an_array_drawn_before_keeps_its_space() {
    let case = arrays_before();
    let result = result_of(&first(case.request));
    let cuts: Vec<_> = drawn(&result)
        .shapes
        .iter()
        .filter_map(|owned| owned.shape.as_option())
        .filter(|shape| shape.layer == "via1")
        .collect();
    let [cut] = cuts[..] else {
        panic!("one via1 cut: {cuts:?}");
    };
    let at = cut.rect.as_option().expect("a rect");
    assert_eq!(at.x0 - case.pad.x1, case.array);
}

/// A fill beside a piece of the net's own metal carries its joints no
/// further than the shapes that it joins: h, which stands at m, is no
/// more one with A2 for g's fill, and the proof lacks h's separation from
/// the fill, and the gap between them, which nothing fills (own_net_test.py).
#[test]
fn a_fill_beside_the_piece_carries_its_joints_no_further() {
    let case = own_net();
    let result = result_of(&first(case.request));
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Unproven(unproven)) = &failure.failure
    else {
        panic!("unproven: {failure:?}");
    };
    // h faces the fill at the same gap as A2: that fill can't be filled in
    // turn. Its height is that gap too, narrower than m1's width.
    let fill = "$native_fill:g:0";
    assert_eq!(
        unproven.lacking,
        Some(lowering::__buffa::oneof::unproven::Lacking::Unfilled(
            Box::new(lowering::Unfilled {
                first: "h".into(),
                first_net: NET.into(),
                second: fill.into(),
                second_net: NET.into(),
                layer: "m1".into(),
                gap: case.gap,
                space: case.space,
                fill: true,
                across: Some(case.gap),
                least: case.width,
                ..Default::default()
            })
        ))
    );
    // The fill's gap is unfilled; the piece drawn before lacks a
    // separation (`Lack.unseparated`).
    let lack = |second: &str, second_fill: &str, unseparated: bool| lowering::Lack {
        first: "h".into(),
        first_layer: "m1".into(),
        second: second.into(),
        second_layer: "m1".into(),
        second_fill: second_fill.into(),
        unseparated,
        ..Default::default()
    };
    assert_eq!(
        unproven.lacks,
        vec![lack("g", fill, false), lack("existing geometry", "", true)]
    );
}

/// The Unproven that `result` gave, or a panic naming what it gave
/// instead.
fn unproven(result: &lowering::Result) -> &lowering::Unproven {
    let Some(Given::Failure(failure)) = &result.result else {
        panic!("a failure: {result:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Unproven(unproven)) = &failure.failure
    else {
        panic!("unproven: {failure:?}");
    };
    unproven
}

/// w rises on m1 from pin a to pin c, a grid step under m1's space beside
/// a piece of another net's m1, drawn before the routing, which no object
/// holds. An order names objects, so the completion relates none with that
/// piece, and the proof, which nothing else lets keep the two apart, lacks
/// them: no completed order can prove w apart from it at the layout's
/// drawn space for two nets' m1 (completion_test.py's `UnheldTest`).
#[test]
fn no_order_keeps_apart_a_shape_that_no_object_holds() {
    let case = unheld();
    let result = result_of(&first(case.request));
    let unproven = unproven(&result);
    assert_eq!(
        unproven.lacks,
        vec![lowering::Lack {
            first: "w".into(),
            first_layer: "m1".into(),
            second: "existing geometry".into(),
            second_layer: "m1".into(),
            unseparated: true,
            ..Default::default()
        }]
    );
    assert_eq!(
        unproven.lacking,
        Some(lowering::__buffa::oneof::unproven::Lacking::Unseparated(
            Box::new(lowering::Unseparated {
                first: "w".into(),
                first_layer: "m1".into(),
                first_net: NET.into(),
                second: "existing geometry".into(),
                second_layer: "m1".into(),
                second_net: "m".into(),
                by: lowering::unseparated::By::SPACING.into(),
                gap: case.drawn_space,
                statement:
                    "Ledare's relaxed space, which allow_min_space(...) would let stand at the \
                            least"
                        .into(),
                ..Default::default()
            })
        ))
    );
}
