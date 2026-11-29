// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The request of sides_test.py's `SideStatementTest` that lowers: a side
//! stated of a via that no lowering's graph holds, vz's pads left of vq on
//! m2, as a picture edit that renames a via leaves it, on segment_cases.py's
//! `three_vias` on sky130A, stated as `Layout.state` states it (the
//! drawing's `state_of`), lowered and applied, which `finish` refuses. Its
//! other tests, of `Layout.state`'s own record and refusals, stay with the
//! Python.

use lowering_cases::first;
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Sided, Statement, ordered::Relation};

use crate::segment_cases::{Prepared, three_vias};
use crate::single_cut_vias::state;

/// The id of the test.
pub const UNHELD: &str = "ledare.layout.routing.lowering.sides_test.SideStatementTest.\
                          test_a_side_whose_via_no_lowering_held_is_refused_at_finish";

/// vz's pads left of vq on m2 (`side("vz", "vq", "left of", layer="m2")`).
pub fn unheld_side() -> Statement {
    Statement {
        kind: Some(Stated::Sided(Box::new(Sided {
            via: "vz".into(),
            other: "vq".into(),
            relation: Relation::LEFT_OF.into(),
            layer: "m2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// `three_vias` on sky130A, stated `unheld_side`: the specimen and its
/// first request.
pub fn unheld() -> (Prepared, lowering::Request) {
    let (mut case, graph) = three_vias("sky130A", false);
    state(&mut case.placed, vec![unheld_side()]);
    let request = case.request(&graph, None, &[]);
    (case, request)
}

/// The case here by its Python test's id, with its request.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![(UNHELD, vec![first(unheld().1)])]
}
