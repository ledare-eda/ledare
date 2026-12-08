// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the lowering program made of `passives_test.py`'s four
//! `CapacitorsTest` lowering cases (`stick_cases::stick_passives`), holding
//! every refusal and Unproven message whole.

use cell_rust_proto::ledare::Shape;
use lowering_cases::{Given, failure, first, refused, result_of};
use lowering_rust_proto::ledare::lowering;
use lowering_rust_proto::ledare::lowering::refused::Kind;
use rows_cases::rect_of;
use stick_cases::stick_passives::{
    PDKS, invalid_own_space_requests, plate_widens_gap, via_down_from_b_request,
    without_space_request,
};

fn apart(a: geometry::Rect, b: geometry::Rect) -> i64 {
    (a.x0 - b.x1)
        .max(b.x0 - a.x1)
        .max(a.y0 - b.y1)
        .max(b.y0 - a.y1)
}

fn bottom_plate(shapes: &[Shape], tech: &tech::Tech) -> Shape {
    let caps = &tech.pdk().layout.capacitors;
    assert_eq!(caps.len(), 1);
    let rules = &caps[0];
    let tops: Vec<geometry::Rect> = shapes
        .iter()
        .filter(|s| s.layer == rules.plate)
        .map(rect_of)
        .collect();
    assert_eq!(tops.len(), 1);
    let top = tops[0];
    let plates: Vec<&Shape> = shapes
        .iter()
        .filter(|s| s.layer == rules.bottom && rect_of(s).contains(&top))
        .collect();
    assert_eq!(plates.len(), 1);
    plates[0].clone()
}

fn unproven_result(request: lowering::Request) -> (String, lowering::Unproven) {
    let res = result_of(&first(request));
    let Some(Given::Failure(f)) = &res.result else {
        panic!("expected Failure, got {res:?}");
    };
    let Some(lowering::__buffa::oneof::failure::Failure::Unproven(u)) = &f.failure else {
        panic!("expected Unproven, got {f:?}");
    };
    let text = failure_words::text(&failure(&res));
    (text, (**u).clone())
}

#[test]
fn without_its_space_the_proof_refuses_unrelated_metal() {
    let expected = [
        (
            "gf180mcuD",
            "strap.z.cc-rz/rz.RZ.b.via (m4, z) and row.cc (m4, out) lack a proven separation of \
             1.2 um from a MIM capacitor's bottom plate on another net; add a spatial order \
             between the relevant segments, junctions or placed objects, or change the explicit \
             path. No detour was chosen. (4 more pairs lack one too)",
        ),
        // On sky130A, whose decks measure the plate as drawn and hold it
        // from every m3 that doesn't touch it (capm.2b_a), its own net's
        // column too, which the routing doesn't join to it on m3.
        (
            "sky130A",
            "out_pin/cc-top (m3, out) and row.cc (m3, out) lack a proven separation of 1.2 um \
             from a MIM capacitor's bottom plate whatever the net, as shapes of one net that the \
             routing doesn't join on m3; add a spatial order between the relevant segments, \
             junctions or placed objects, or change the explicit path. No detour was chosen. (3 \
             more pairs lack one too)",
        ),
    ];
    for (pdk, want) in expected {
        assert!(PDKS.contains(&pdk));
        let (said, _) = unproven_result(without_space_request(pdk));
        assert_eq!(said, want, "pdk={pdk}");
    }
}

#[test]
fn the_plate_s_space_widens_a_gap() {
    let (prep, before, after) = plate_widens_gap();
    let gap_of = |p: &placement_rust_proto::ledare::rows::Placed| {
        let rows = &p.rows.as_option().expect("rows").rows;
        let upper = rows[0].envelope.as_option().expect("cc");
        let lower = rows[1].envelope.as_option().expect("rz");
        upper.y0 - lower.y1
    };
    assert_eq!((gap_of(&before), gap_of(&after)), (840, 1385));
    let plate = bottom_plate(&prep.placed.drawing.cell.shapes, &prep.placed.inputs.tech);
    let plate_rect = rect_of(&plate);
    let nearest = prep
        .placed
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.layer == "m3" && *s != &plate)
        .map(|s| apart(rect_of(s), plate_rect))
        .min()
        .expect("other m3 shapes");
    assert_eq!(nearest, 1200);
}

#[test]
fn a_via_down_from_terminal_b_is_refused_on_the_plate() {
    let (said, unproven) = unproven_result(via_down_from_b_request());
    assert_eq!(
        said,
        concat!(
            "down (via3, out) and native.cc.CC.b (via3, out) lack a proven separation, as shapes ",
            "of one net that the routing doesn't join on via3; no relation keeps them apart on ",
            "all the layers that it names together: each contradicts the differences there:\n",
            "  native.cc.CC.b below down on via3, m3, m4: these 4 can't all hold, as they add up ",
            "to 0 >= 0.465 um:\n",
            "    order completed: native.cc.CC.b below down: native.cc.CC.b below down on via3, ",
            "m3, m4: $pad.down.via3.y0 >= $row.cc + 5.265 um\n",
            "    down: its via3 by its cuts: down.y >= $pad.down.via3.y0 + 0.1 um\n",
            "    down at b: b.y >= down.y\n",
            "    b: native m4 pin window upper y: $row.cc >= b.y - 4.9 um\n",
            "  down below native.cc.CC.b on via3, m3, m4: these 4 can't all hold, as they add up ",
            "to 0 >= 0.465 um:\n",
            "    order completed: down below native.cc.CC.b: down below native.cc.CC.b on via3, ",
            "m3, m4: $row.cc >= $pad.down.via3.y1 + 0.265 um\n",
            "    b: native m4 pin window lower y: b.y >= $row.cc + 0.1 um\n",
            "    down at b: down.y >= b.y\n",
            "    down: its via3 by its cuts: $pad.down.via3.y1 >= down.y + 0.1 um\n",
            "  down left of native.cc.CC.b on via3, m3, m4: these 4 can't all hold, as they add ",
            "up to 0 >= 0.465 um:\n",
            "    order completed: down left of native.cc.CC.b: down left of native.cc.CC.b on ",
            "via3, m3, m4: $pad.down.via3.x1 <= -3.865 um\n",
            "    b: native m4 pin window lower x: b.x >= -3.5 um\n",
            "    down at b: down.x >= b.x\n",
            "    down: its via3 by its cuts: $pad.down.via3.x1 >= down.x + 0.1 um\n",
            "  native.cc.CC.b left of down on via3, m3, m4: these 4 can't all hold, as they add ",
            "up to 0 >= 0.465 um:\n",
            "    order completed: native.cc.CC.b left of down: native.cc.CC.b left of down on ",
            "via3, m3, m4: $pad.down.via3.x0 >= -3.135 um\n",
            "    down: its via3 by its cuts: down.x >= $pad.down.via3.x0 + 0.1 um\n",
            "    down at b: b.x >= down.x\n",
            "    b: native m4 pin window upper x: b.x <= -3.5 um\n",
            "An order of them on via3 alone isn't ruled out: state one, or change what these ",
            "rows state, or the explicit path. No detour was chosen. (13 more pairs lack one too)"
        )
    );
    assert!(
        unproven.lacks.iter().any(|l| {
            (
                l.first.as_str(),
                l.first_layer.as_str(),
                l.second.as_str(),
                l.second_layer.as_str(),
            ) == ("down", "m3", "row.cc", "m3")
        }),
        "lacks: {:?}",
        unproven.lacks
    );
}

#[test]
fn an_objects_own_space_is_on_a_metal_that_it_stands_for() {
    let got: Vec<_> = invalid_own_space_requests()
        .into_iter()
        .map(|(spec, req)| (spec, refused(&result_of(&first(req)))))
        .collect();
    assert_eq!(
        got,
        vec![
            (
                ("m5", 1200),
                (
                    Kind::REQUEST,
                    "row.cc: a space of its own is on a layer that it stands for, in nonnegative \
                     nm (positive only on metals and cuts), not 1200 on m5"
                        .to_string(),
                ),
            ),
            (
                ("capm", 1200),
                (
                    Kind::REQUEST,
                    "row.cc: a space of its own is on a layer that it stands for, in nonnegative \
                     nm (positive only on metals and cuts), not 1200 on capm"
                        .to_string(),
                ),
            ),
            (
                ("m3", -1),
                (
                    Kind::REQUEST,
                    "row.cc: a space of its own is on a layer that it stands for, in nonnegative \
                     nm (positive only on metals and cuts), not -1 on m3"
                        .to_string(),
                ),
            ),
        ]
    );
}
