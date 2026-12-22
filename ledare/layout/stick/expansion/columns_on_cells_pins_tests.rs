// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of two columns that stand on the pins of a row of cells: ordered
//! where their runs overlap in height as placed, and unordered, so free to
//! stand at one x under a `mirror_y`, where they don't.

use crate::expand::fixtures::expanded;

#[test]
fn mirror_y_columns_flush_cell_pins_at_disjoint_heights() {
    // X7 turned 270° places `l` ("outp", m3) at y = [1600, 2000] and
    // `r` ("outn", m3) at y = [400, 800], both at x = [1400, 2000].
    let flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(flush).expect("flush straps at disjoint pin heights should expand");
    let graph = found.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| o.label == "left_of(a, b)"),
        "disjoint top/bottom cell pins must not emit left_of(a, b): {:?}",
        graph.orders
    );
    assert!(
        graph.correspondences.iter().any(|c| {
            c.transform.as_known()
                == Some(graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_Y)
        }),
        "expected MIRROR_Y correspondence: {:?}",
        graph.correspondences
    );

    // Edge-only runs without tracks (landing flush on top/bottom pins and running to top/bottom).
    let edge_only = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(edge_only).expect("edge-only flush straps at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint edge-only pins must not emit left_of(a, b)"
    );

    // Bracketed m4 columns landing by via over m3 straps on disjoint pins (hits
    // both run-vs-run on m4 and join-vs-join on m3), and single-station m4 vias
    // (hits join-vs-join on both m3 and m4).
    let via_runs = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\", centred_on = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\", centred_on = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(via_runs).expect("m4 via runs over m3 straps at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint m4-over-m3 runs must not emit left_of(a, b)"
    );

    // Two cells (even count of m3 pins -> middle-two gap via on the m3 strap).
    let two_cells_gap = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", to = \"top\", centred_on = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", to = \"bottom\", centred_on = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7 X9\", turned = {\"X7\": 270, \"X9\": 270}),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(two_cells_gap).expect("two-cell gap via runs at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint two-cell gap vias must not emit left_of(a, b)"
    );

    let single_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", centred_on = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", centred_on = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(single_vias).expect("single-station m4 vias at disjoint heights");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint single-station m4 vias must not emit left_of(a, b)"
    );

    // Mixed run-vs-pin: a runs up from top pin, b is a single-station flush pin
    // on bottom pin -> apart; reversing a to run down from top pin crosses bottom
    // pin -> left_of(a, b) emitted.
    let mixed_apart = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(mixed_apart).expect("run up from top pin vs bottom flush pin");
    assert!(
        !found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "run up from top pin must not face bottom flush pin"
    );

    let mixed_cross = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"bottom\"),
                b := column(\"outn\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(mixed_cross).expect("run down from top pin vs bottom flush pin");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "run down from top pin crosses bottom flush pin and must emit left_of(a, b)"
    );
}

#[test]
fn mirror_y_columns_cell_pins_refuse_real_vertical_overlaps() {
    // 1. Crossed directions: `a` lands on bottom pin (`outn`, y=[400, 800]) and
    //    runs UP, while `b` lands on top pin (`outp`, y=[1600, 2000]) and runs DOWN.
    let crossed = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outn\", to = \"top\"),
                b := column(\"outp\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outn\", [contacts(stage, \"outn\"), a], layer = \"m3\"),
                strap(\"outp\", [contacts(stage, \"outp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = expanded(crossed).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed top/bottom pin runs must still be refused, got {err:?}"
    );

    // 2. Unturned X7: `outp` and `outn` stand at the same height y = [1400, 2000],
    //    so opposite-direction runs overlap across [1400, 2000] and emit left_of(a, b)
    //    (and conflict with `mirror_y` when paired).
    let same_height_runs = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\"),
                t_dn := track(wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_height_runs).expect("same-height runs without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "same-height cell pins with opposite runs must emit left_of(a, b)"
    );

    // 3. Unturned X7 with single-station m4 vias over m3 straps: vias overlap
    //    at y = [1400, 2000], so left_of(a, b) is emitted.
    let same_height_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", layer = \"m4\", centred_on = contact_set(stage, \"outp\")),
                b := column(\"outn\", layer = \"m4\", centred_on = contact_set(stage, \"outn\")),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\"),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_height_vias).expect("same-height m4 vias without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "same-height single-station m4 vias must emit left_of(a, b)"
    );

    // 3b. Crossed m4 via runs over m3 straps on X7 turned 270° with mirror_y:
    //     refused in expansion.
    let crossed_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outn\", layer = \"m4\", to = \"top\", centred_on = contact_set(stage, \"outn\")),
                b := column(\"outp\", layer = \"m4\", to = \"bottom\", centred_on = contact_set(stage, \"outp\")),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outn\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outn\", [contacts(stage, \"outn\"), a], layer = \"m3\"),
                strap(\"outp\", [contacts(stage, \"outp\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"outp\": \"outn\"}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = expanded(crossed_vias).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed m4-over-m3 pin runs must still be refused, got {err:?}"
    );

    // 4. Same direction: both run UP from X7 (turned 270°).
    let same_dir = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"top\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {\"X7\": 270}),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(same_dir).expect("same-direction runs without mirror_y expand");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "both runs going up overlap above the top pin and must emit left_of(a, b)"
    );

    // 5. Passing through: `a` runs from t_up through stage to t_dn while `b` runs
    //    down from bottom pin.
    let passing_through = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(\"outp\", to = \"top\"),
                b := column(\"outn\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"outp\", a, to = \"right\")),
                stage := cells(\"X7\", turned = {\"X7\": 270}),
                t_dn := track(wire(\"outp\", a, to = \"left\"), wire(\"outn\", b, to = \"right\")),
            ],
            straps = [
                strap(\"outp\", [contacts(stage, \"outp\"), a], layer = \"m3\"),
                strap(\"outn\", [contacts(stage, \"outn\"), b], layer = \"m3\"),
            ],
        ),
    ],
)
";
    let found = expanded(passing_through).expect("passing-through without mirror_y expands");
    assert!(
        found
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "column passing strictly through cells row must emit left_of(a, b)"
    );
}

#[test]
fn mirror_y_columns_cross_frame_cell_pins_respect_vertical_direction() {
    // Second frame holds only `stage` (X7 turned 270°), so both columns have
    // frame-local span (0, 0) while extending up/down to tracks in the
    // neighbouring frame.
    let make = |a_net: &str, b_net: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(plug),
                right_end(plug),
            ],
            rows = [
                t_up := track(wire(\"{a_net}\", va_up := via(a), to = \"left\")),
                plug := cells(\"X3\"),
                t_dn := track(wire(\"{b_net}\", vb_dn := via(b), to = \"left\")),
            ],
        ),
        frame(
            columns = [
                left_end(stage),
                a := column(\"{a_net}\"),
                b := column(\"{b_net}\"),
                right_end(stage),
            ],
            rows = [
                stage := cells(\"X7\", turned = {{\"X7\": 270}}),
            ],
            straps = [
                strap(\"{a_net}\", [contacts(stage, \"{a_net}\"), va_cell := via(a)], layer = \"m3\"),
                strap(\"{b_net}\", [contacts(stage, \"{b_net}\"), vb_cell := via(b)], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {{\"outp\": \"outn\"}}, columns = {{a: b}}),
            ],
        ),
    ],
    align = \"bottom\",
    statements = [
        above(va_up, va_cell),
        above(vb_cell, vb_dn),
    ],
)
"
        )
    };
    let ok = expanded(&make("outp", "outn"))
        .expect("cross-frame columns leaving top/bottom pins outward should expand");
    assert!(
        !ok.graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint cross-frame cell-pin runs must not emit left_of(a, b)"
    );

    let err = expanded(&make("outn", "outp")).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed cross-frame cell-pin runs must still be refused, got {err:?}"
    );

    // Also verify non-flush (`layer = "m5"` over `m4` straps above `m3` cell
    // pins) cross-frame cell pins: the front end defers via
    // `cells_pin_only_overlap` and expansion preserves each run's own-frame
    // `Def::Cells` endpoint.
    let make_m5 = |a_net: &str, b_net: &str| {
        make(a_net, b_net)
            .replace(
                &format!("a := column(\"{a_net}\"),"),
                &format!("a := column(\"{a_net}\", layer = \"m5\"),"),
            )
            .replace(
                &format!("b := column(\"{b_net}\"),"),
                &format!("b := column(\"{b_net}\", layer = \"m5\"),"),
            )
            .replace("layer = \"m3\"", "layer = \"m4\"")
    };
    let ok_m5 = expanded(&make_m5("outp", "outn"))
        .expect("non-flush cross-frame columns leaving top/bottom pins outward should expand");
    assert!(
        !ok_m5
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint non-flush cross-frame cell-pin runs must not emit left_of(a, b)"
    );
    let err_m5 = expanded(&make_m5("outn", "outp")).unwrap_err();
    assert!(
        err_m5
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, b)")),
        "crossed non-flush cross-frame cell-pin runs must still be refused, got {err_m5:?}"
    );

    // Different-layer same-direction case: M5 mixed column `a` leaves `stage`'s
    // bottom pin (`outn`) upward via an M4 strap to frame 0, while M4 local
    // column `b` leaves `stage`'s top pin (`outp`) upward. Their only shared
    // metal is M4 at `stage` (`va_cell`'s M4 via vs `b`'s upward M4 run), so
    // `cells_pin_only_overlap` defers to expansion and `left_of(b, va_cell,
    // layers = ["m4"])` is accepted when disjoint (`outn`/`outp`) and refused
    // when crossed (`outp`/`outn`) or when `b` passes strictly through `stage`.
    let make_mixed_diff_layer = |a_net: &str, b_net: &str, b_below: bool| {
        let extra_row = if b_below {
            format!("\n                t_dn := track(wire(\"{b_net}\", b, to = \"right\")),")
        } else {
            String::new()
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(plug),
                right_end(plug),
            ],
            rows = [
                t_f := track(wire(\"{a_net}\", va_up := via(a), to = \"left\", layer = \"m4\")),
                plug := cells(\"X3\"),
            ],
        ),
        frame(
            columns = [
                left_end(stage),
                a := column(\"{a_net}\", layer = \"m5\"),
                b := column(\"{b_net}\", layer = \"m4\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(\"{b_net}\", b, to = \"right\", layer = \"m4\")),
                stage := cells(\"X7\", turned = {{\"X7\": 270}}),{extra_row}
            ],
            straps = [
                strap(\"{a_net}\", [contacts(stage, \"{a_net}\"), va_cell := via(a)], layer = \"m4\"),
                strap(\"{b_net}\", [contacts(stage, \"{b_net}\"), b], layer = \"m4\"),
            ],
        ),
    ],
    align = \"bottom\",
    statements = [
        above(va_up, va_cell),
        left_of(b, va_cell, layers = [\"m4\"]),
    ],
)
"
        )
    };
    let ok_diff = expanded(&make_mixed_diff_layer("outn", "outp", false))
        .expect("disjoint mixed M5-via vs local M4-run at cell pins should expand");
    assert!(
        !ok_diff
            .graph
            .as_option()
            .expect("graph")
            .orders
            .iter()
            .any(|o| o.label == "left_of(a, b)"),
        "disjoint M4 via and upward M4 run must not emit bound left_of(a, b)"
    );
    let err_diff_crossed = expanded(&make_mixed_diff_layer("outp", "outn", false)).unwrap_err();
    assert!(
        err_diff_crossed
            .iter()
            .any(|m| m.contains("left_of(b, va_cell") && m.contains("left_of(a, b)")),
        "crossed M4 via and upward M4 run must be refused in expansion, got {err_diff_crossed:?}"
    );
    let err_diff_through = expanded(&make_mixed_diff_layer("outn", "outp", true)).unwrap_err();
    assert!(
        err_diff_through
            .iter()
            .any(|m| m.contains("against the written order")),
        "local M4 column passing strictly through stage must be refused by front end, \
         got {err_diff_through:?}"
    );
}
