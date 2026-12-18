// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! plate_reach_check_test.py's tests (plate_reach_check.rs): DRC of the
//! landings on MIM capacitors' bottom plates that the lowering accepts. On
//! gf180mcuD, a leg that reaches where the decks' plate ends, its pads
//! steered 1.2 um past it, and a long leg; on sky130A, a via on the plate
//! itself, its cuts the top plate's space from it. Where its Python test
//! held DRC's report to no violation, each holds what the report says of
//! the mandatory rules whole (drc_cases' `mandatory`): no violation, of no
//! rule, in either deck (`clean`).

use buffa::MessageField;
use cell_rust_proto::ledare::{EndPadOutcome, EndPadStatus, Rect, Shape};
use drc_cases::{clean, mandatory, outputs, program, violations, violations_of};
use plate_reach_check_cases::{PDKS, accepted, build, finished, gds, library, two_cuts_across};

/// Each PDK's accepted landings, as the lowering left them, written as a
/// GDS with the units' cell that the case places: DRC finds nothing.
#[test]
fn the_accepted_landings_pass_drc() {
    for pdk in PDKS {
        for &(leg, held) in accepted(pdk) {
            let case = build(pdk, leg, held, Vec::new(), false);
            let name = format!("drc_leg{leg}_held{}", u8::from(held));
            assert_eq!(
                mandatory(violations(
                    &case.laid.tech,
                    &library(&case, pdk),
                    &name,
                    &program(),
                    &outputs(pdk)
                )),
                clean(pdk, &case.placed.inputs.package.top),
                "{pdk} {name}"
            );
        }
    }
}

/// An outcome of the end pads of the via4 cut at x `x0`, whose pad on
/// `metal` is drawn where `drawn`, else withheld by the MIM plate's space,
/// as the Python's finish recorded it at the base and its cell's message
/// held it (cell.py's `_records`, which writes no cut's source).
fn outcome(x0: i64, metal: &str, drawn: bool) -> EndPadOutcome {
    EndPadOutcome {
        cut: MessageField::some(Shape {
            layer: "via4".into(),
            rect: MessageField::some(Rect {
                x0,
                y0: -2005,
                x1: x0 + 260,
                y1: -1745,
                ..Default::default()
            }),
            net: "bottom".into(),
            ..Default::default()
        }),
        metal: metal.into(),
        status: if drawn {
            EndPadStatus::END_PAD_DRAWN
        } else {
            EndPadStatus::END_PAD_BLOCKED
        }
        .into(),
        why: if drawn {
            String::new()
        } else {
            "the MIM plate's space".into()
        },
        ..Default::default()
    }
}

/// gf180mcuD's 0.46 um leg, held by an object that ends at its foot, as a
/// capacitor row's bound does, each via two cuts along x: the lowering
/// keeps the vias' pads 1.275 um and the rooms of their end pads 1.2 um
/// below where the leg leaves the decks' plate, but G13's reading of each
/// cut again with the other's pad asks pads 1.14 um from it, which the
/// deck refuses (MIMTM.1 x4 at 4e2e37ed9's parent, as commit 74e9dbce8
/// found). G13 draws none of them on m4, each outcome saying the plate's
/// space, as the Python's finish recorded them, every outcome whole; and
/// the finished cell, as the drawing wrote its GDS, passes DRC.
#[test]
fn two_cuts_across_below_a_leg_finish_clean() {
    let pdk = "gf180mcuD";
    let mut case = two_cuts_across();
    let checked = finished(&mut case);
    assert_eq!(
        case.placed.drawing.cell.end_pad_outcomes,
        vec![
            outcome(2710, "m4", false),
            outcome(2710, "m5", true),
            outcome(3230, "m4", false),
            outcome(28910, "m4", false),
            outcome(29430, "m4", false),
            outcome(29430, "m5", true),
        ]
    );
    assert_eq!(
        mandatory(violations_of(
            &case.laid.tech,
            gds(&checked),
            "drc_two_cuts_across",
            &program(),
            &outputs(pdk)
        )),
        clean(pdk, &case.placed.inputs.package.top)
    );
}
