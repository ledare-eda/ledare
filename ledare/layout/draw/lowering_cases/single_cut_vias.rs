// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of single_cut_vias_test.py's cases on segment_cases.py's
//! `three_vias`: single cuts stated at the routing's vias (`single_cuts`'s
//! `at`), as `Layout.state` states them on the placed rows, the drawing's
//! own `state` (draw_lowering's `state_of`), which places the rows again
//! where the nets whose rows' heads keep single cuts change; the vias
//! named, a via named without its mirror image, names of no via of the
//! statement's nets, and a name that no lowering finds.

use expansion_rust_proto::ledare::stick::Expanded;
use lowering_cases::first;
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::Statement;

use crate::Placed;
use crate::segment_cases::{Prepared, three_vias};

/// The id of single_cut_vias_test.py's test `$name`.
macro_rules! id {
    ($name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.single_cut_vias_test.NamedViasTest.",
            $name
        )
    };
}

/// The PDKs that these cases run on, in their order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// Why the statements say that the vias keep one cut.
pub const WHY: &str = "the test's subject";

/// The vias that each case's statement names, the via that no lowering
/// finds last, as the test named it.
pub const UNFOUND: [&str; 3] = ["vp", "vq", "via.E.sink1+3"];

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    let each = |f: &dyn Fn(&str) -> Vec<lowering::Request>| -> Vec<lowering::LoweringRequest> {
        PDKS.iter().flat_map(|pdk| f(pdk)).map(first).collect()
    };
    vec![
        (
            id!("test_the_named_vias_keep_one_cut_and_the_others_take_two"),
            each(&|pdk| {
                vec![
                    at_vias(pdk, &[], false).1,
                    at_vias(pdk, &["vp", "vq"], false).1,
                ]
            }),
        ),
        (
            id!("test_a_named_via_that_would_take_two_keeps_one"),
            each(&|pdk| vec![at_vias(pdk, &["vj", "vp", "vq"], false).1]),
        ),
        (
            id!("test_a_via_named_without_its_mirror_image_is_refused"),
            each(&|pdk| {
                vec![
                    at_vias(pdk, &["vp"], true).1,
                    at_vias(pdk, &["vp", "vq"], true).1,
                ]
            }),
        ),
        (
            id!("test_a_name_of_no_via_of_the_nets_is_refused"),
            each(&|pdk| {
                misnamed(pdk)
                    .into_iter()
                    .map(|(_, _, request)| request)
                    .collect()
            }),
        ),
        (
            id!("test_a_name_that_no_lowering_found_is_refused"),
            each(&|pdk| vec![at_vias(pdk, &UNFOUND, false).1]),
        ),
    ]
}

/// The statement that `nets`' vias `at` keep one cut, for `why`, its vias
/// sorted, as statements.py's `single_cuts` sorts them.
pub fn single_cuts(nets: &str, at: &[&str], why: &str) -> Statement {
    let mut at: Vec<String> = at.iter().map(|&a| a.into()).collect();
    at.sort();
    Statement {
        kind: Some(Stated::SingleCuts(Box::new(
            parameters_rust_proto::ledare::SingleCuts {
                nets: vec![nets.into()],
                why: Some(why.into()),
                at,
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// `statements` stated on `placed` at once, as one call of `Layout.state`
/// states them: by the drawing's own `state`, which checks them and places
/// the rows again where they change the nets whose rows' heads keep single
/// cuts; its refusal fails the test, as no case here expects one.
pub fn state(placed: &mut Placed, statements: Vec<Statement>) {
    let expanded = Expanded {
        statements,
        ..Default::default()
    };
    if let Err(refusal) = draw_lowering::state_of(&mut placed.drawing, &placed.inputs, &expanded) {
        panic!("the statement stated: {}", refusal.failure.said());
    }
}

/// `three_vias` on `pdk`, mirrored where `mirrored`, link's single cuts
/// stated at the vias `at` where it names any (the test's `_lowered`): the
/// specimen and the first request of its graph.
pub fn at_vias(pdk: &str, at: &[&str], mirrored: bool) -> (Prepared, lowering::Request) {
    let (mut case, graph) = three_vias(pdk, mirrored);
    if !at.is_empty() {
        state(&mut case.placed, vec![single_cuts("link", at, WHY)]);
    }
    let request = case.request(&graph, None, &[]);
    (case, request)
}

/// `three_vias` on `pdk` stated each of the statements that name no via of
/// their nets: link's at its wire `link.rise` and at its pin `p`, and b0's
/// at link's via `vp`; each statement, the specimen and its first request.
pub fn misnamed(pdk: &str) -> Vec<(Statement, Prepared, lowering::Request)> {
    [
        single_cuts("link", &["link.rise"], WHY),
        single_cuts("link", &["p"], WHY),
        single_cuts("b0", &["vp"], WHY),
    ]
    .into_iter()
    .map(|statement| {
        let (mut case, graph) = three_vias(pdk, false);
        state(&mut case.placed, vec![statement.clone()]);
        let request = case.request(&graph, None, &[]);
        (statement, case, request)
    })
    .collect()
}

/// `three_vias` on `pdk`, link's single cuts stated at `vp`, and nothing
/// lowered: a layout that names vias of a routing that it doesn't lower.
pub fn unlowered(pdk: &str) -> Prepared {
    let (mut case, _) = three_vias(pdk, false);
    state(&mut case.placed, vec![single_cuts("link", &["vp"], WHY)]);
    case
}
