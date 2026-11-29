// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program made of completion_test.py's requests on the dogleg
//! (rows_cases' `completion`).

use lowering_cases::{drawn, first, result_of};
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::completion::{
    held_beside, m4_object, object_named_unheld, open_object, spine_named_unheld, unordered,
};

use super::refusal;

/// The owners of shapes and lacks are names, one namespace with "existing
/// geometry", the owner of the shapes that no object holds: the dogleg's
/// spine named so would be taken for such shapes, which no order can name.
/// The lowering refuses it, as an object keyed so.
#[test]
fn an_item_or_an_object_named_as_the_unheld_shapes_is_refused() {
    assert_eq!(
        [
            refusal(spine_named_unheld()),
            refusal(object_named_unheld())
        ],
        [
            (
                Kind::REQUEST,
                "segment 'existing geometry': the name is the lowering's own, for the shapes \
                 drawn before the routing that no object holds; name it otherwise"
                    .to_string()
            ),
            (
                Kind::REQUEST,
                "object 'existing geometry': the name is the lowering's own, for the shapes \
                 drawn before the routing that no object holds; name it otherwise"
                    .to_string()
            ),
        ]
    );
}

/// The shapes drawn of each of `cases`, alone and beside an object, each
/// applied to its layout, as `apply_lowering` applied it, the same.
fn drawn_alike(
    cases: Vec<(
        rows_cases::segment_cases::Prepared,
        lowering_rust_proto::ledare::lowering::Request,
    )>,
) {
    let drawn: Vec<_> = cases
        .into_iter()
        .map(|(mut case, request)| {
            let result = result_of(&first(request));
            case.placed.apply(&result);
            drawn(&result).shapes.clone()
        })
        .collect();
    assert!(!drawn[0].is_empty(), "the dogleg drawn");
    assert_eq!(drawn[0], drawn[1]);
}

/// The dogleg without its order completes its spine left of R1, the holder
/// of R1's shapes. An object at R1's box that stands for no layer comes
/// first by its name among the two, but holds none of them: the spine is
/// completed left of R1, where the lowering draws it so without the object.
#[test]
fn an_object_of_no_layer_holds_none_of_the_shapes_in_it() {
    drawn_alike(held_beside(open_object));
}

/// So too an object at R1's box of m4 alone, where R1's shapes and the
/// dogleg's lie on the layers below: R1 holds them, and the spine is
/// completed left of R1 as without the object.
#[test]
fn an_object_holds_none_of_the_shapes_of_other_layers() {
    let (case, _) = unordered();
    assert!(
        case.placed
            .drawing
            .cell
            .shapes
            .iter()
            .all(|s| s.layer != "m4"),
        "nothing drawn on m4"
    );
    drawn_alike(held_beside(m4_object));
}
