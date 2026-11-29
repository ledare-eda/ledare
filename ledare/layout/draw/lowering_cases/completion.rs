// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The requests of completion_test.py's cases on segment_cases.py's
//! dogleg: a segment or an object named as the shapes that no object holds,
//! refused; and an object of no layer, or of m4 alone, at R1's box, which
//! holds none of R1's shapes. Its case of no rows is the lowering's cases'
//! (routing/lowering/cases/no_rows.rs's `unheld`).

use lowering_cases::first;
use lowering_rust_proto::ledare::lowering;
use placed_rust_proto::ledare::rows as placed;

use crate::segment_cases::{Kind, Prepared, prepare, program};

/// The id of completion_test.py's test `$name` of `$class`.
macro_rules! id {
    ($class:literal, $name:literal) => {
        concat!(
            "ledare.layout.routing.lowering.completion_test.",
            $class,
            ".",
            $name
        )
    };
}

/// The owner of the shapes that no object holds, a name of the lowering's
/// own.
pub const UNHELD: &str = "existing geometry";

/// Each case here by its Python test's id, with its requests, in their
/// order.
pub fn cases() -> Vec<(&'static str, Vec<lowering::LoweringRequest>)> {
    vec![
        (
            id!(
                "UnheldTest",
                "test_an_item_or_an_object_named_as_the_unheld_shapes_is_refused"
            ),
            vec![first(spine_named_unheld()), first(object_named_unheld())],
        ),
        (
            id!(
                "HolderLayersTest",
                "test_an_object_of_no_layer_holds_none_of_the_shapes_in_it"
            ),
            held_beside(open_object)
                .into_iter()
                .map(|(_, request)| first(request))
                .collect(),
        ),
        (
            id!(
                "HolderLayersTest",
                "test_an_object_holds_none_of_the_shapes_of_other_layers"
            ),
            held_beside(m4_object)
                .into_iter()
                .map(|(_, request)| first(request))
                .collect(),
        ),
    ]
}

/// The dogleg on gf180mcuD without its order, which then completes its
/// spine left of R1.
pub fn unordered() -> (Prepared, graph_rust_proto::ledare::routing::Graph) {
    let mut graph = program(Kind::Dogleg);
    graph.orders.clear();
    (prepare("gf180mcuD", Kind::Dogleg), graph)
}

/// The dogleg without its order, its spine named as the unheld shapes.
pub fn spine_named_unheld() -> lowering::Request {
    let (case, mut graph) = unordered();
    for segment in &mut graph.segments {
        if segment.name == "link.spine" {
            segment.name = UNHELD.into();
        }
    }
    case.request(&graph, None, &[])
}

/// The dogleg without its order, an object keyed as the unheld shapes at
/// R1's box after the specimen's.
pub fn object_named_unheld() -> lowering::Request {
    let (case, graph) = unordered();
    let mut objects = case.objects.clone();
    objects.push(placed::Object {
        name: UNHELD.into(),
        rect: buffa::MessageField::some(case.object("R1")),
        ..Default::default()
    });
    case.request(&graph, Some(objects), &[])
}

/// An object at R1's box that stands for no layer, a row of cells' bound
/// where every cell leaves every layer open, "A.open".
pub fn open_object(case: &Prepared) -> placed::Object {
    placed::Object {
        name: "A.open".into(),
        rect: buffa::MessageField::some(case.object("R1")),
        no_layers: true,
        ..Default::default()
    }
}

/// An object at R1's box of m4 alone, a cell's m4 plate, "A.m4".
pub fn m4_object(case: &Prepared) -> placed::Object {
    placed::Object {
        name: "A.m4".into(),
        rect: buffa::MessageField::some(case.object("R1")),
        layers: vec!["m4".into()],
        ..Default::default()
    }
}

/// The dogleg without its order lowered alone, and again with the object
/// that `extra` gives first among the specimen's, as it comes first by its
/// name: each specimen and its request, in the test's order.
pub fn held_beside(extra: fn(&Prepared) -> placed::Object) -> Vec<(Prepared, lowering::Request)> {
    let (alone, graph) = unordered();
    let (beside, _) = unordered();
    let mut objects = vec![extra(&beside)];
    objects.extend(beside.objects.iter().cloned());
    let first_request = alone.request(&graph, None, &[]);
    let second_request = beside.request(&graph, Some(objects), &[]);
    vec![(alone, first_request), (beside, second_request)]
}
