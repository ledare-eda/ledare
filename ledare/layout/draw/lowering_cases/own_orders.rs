// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of own_orders_test.py: the dogleg's order of its spine and
//! R1, stated by the layout too, which the open orders hold at its stated
//! side, labelled or not.

use lowering_cases::first;
use lowering_rust_proto::ledare::lowering;
use statements_rust_proto::ledare::__buffa::oneof::statement::Kind as Stated;
use statements_rust_proto::ledare::{Ordered, Statement, ordered};

use crate::segment_cases::{Kind, left_to_right, prepare, program};

const ID: &str = "ledare.layout.routing.lowering.own_orders_test.LabelTest.\
                  test_a_label_changes_nothing_that_the_lowering_reports";

/// The labels of the spine's order, in the test's order.
pub const LABELS: [&str; 2] = ["", "caption"];

/// The case here by its Python test's id, with its requests.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![(ID, LABELS.into_iter().map(|l| first(labelled(l))).collect())]
}

/// The dogleg on gf180mcuD, the layout stating the spine left of R1
/// (`order`), and the graph's order of the spine and R1, `label` its label,
/// in place of its own.
pub fn labelled(label: &str) -> lowering::Request {
    let case = prepare("gf180mcuD", Kind::Dogleg);
    let stated = Statement {
        kind: Some(Stated::Ordered(Box::new(Ordered {
            first: "link.spine".into(),
            second: "R1".into(),
            relation: ordered::Relation::LEFT_OF.into(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let mut graph = program(Kind::Dogleg);
    let mut spine = left_to_right(&["link.spine", "R1"]);
    spine.label = label.into();
    graph.orders = vec![spine];
    case.request(&graph, None, &[stated])
}
