// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the program drew of matched_vias_test.py's request
//! (rows_cases' `matched_vias`).

use cell_rust_proto::ledare::Shape;
use lowering_cases::{drawn, first, result_of};
use rows_cases::descriptor;
use rows_cases::matched_vias::matched_vias;
use tech::Tech;

fn rect(shape: &Shape) -> geometry::Rect {
    let at = shape.rect.as_option().expect("a rect");
    geometry::Rect::new(at.x0, at.y0, at.x1, at.y1)
}

/// What b's shield by vss lacks among `shapes`, the shields' metal its pins
/// (statements.rs's `unshielded_columns`).
fn unshielded(tech: &Tech, shapes: &[Shape], shields: &[Shape]) -> Vec<String> {
    let read: Vec<spacing::Shape> = shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: rect(s),
            net: &s.net,
        })
        .collect();
    let landed: Vec<statements::Pin> = shields
        .iter()
        .map(|s| statements::Pin {
            net: "vss",
            layer: &s.layer,
            rect: rect(s),
        })
        .collect();
    statements::unshielded_columns(
        tech,
        &read,
        &landed,
        &[statements::Shielded {
            net: "b".into(),
            by: "vss".into(),
        }],
    )
    .expect("the shields read")
}

/// A matched via's filled cuts would stand their metal in the shield's gap,
/// which its check refuses: v keeps its one cut instead, as stated, and the
/// check finds nothing in the layout, before the routing or after what it
/// drew is applied (matched_vias_test.py).
#[test]
fn matched_metal_keeps_out_of_a_shield_s_gap() {
    let mut case = matched_vias();
    let tech = Tech::new(descriptor("gf180mcuD")).expect("gf180mcuD's rules");
    let unshielded_now = |case: &rows_cases::matched_vias::MatchedVias| {
        unshielded(&tech, &case.placed.drawing.cell.shapes, &case.shields)
    };
    assert_eq!(unshielded_now(&case), Vec::<String>::new());
    let result = result_of(&first(case.request.clone()));
    case.placed.apply(&result);
    assert_eq!(unshielded_now(&case), Vec::<String>::new());
    let cuts = drawn(&result)
        .shapes
        .iter()
        .filter_map(|owned| owned.shape.as_option())
        .filter(|s| s.layer == "via1")
        .count();
    assert_eq!(cuts, 1);
}
