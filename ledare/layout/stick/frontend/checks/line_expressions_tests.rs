// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `align_lines`, and of the direction of the lines that `line_at`
//! and `midline` take.

use crate::tests::fixtures::{capped_facts, inverter_facts, resolve_text, resolved_with, schema};
use crate::*;

#[test]
fn align_lines_parses_round_trips_and_checks_structure() {
    let mut facts = capped_facts();
    let mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    facts.devices.insert("M0".to_string(), mos("out0", "in0"));
    facts.devices.insert("M3".to_string(), mos("outn", "inp"));
    facts.devices.insert("M4".to_string(), mos("outp", "inn"));
    let schema = schema();

    let two_frames = |extra_layout: &str, stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1, l1), right_end(u1, g1, l1)],
            rows = [
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
                l1 := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(net(\"vss\")),
                l2 := row(\"M4\", sd = \"down\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
    ],
{extra_layout}    statements = [
        {stmt}
    ],
)
"
        )
    };

    // Valid full-coverage align_lines parses, checks, and round-trips through print.
    let valid = two_frames("", "align_lines(axis(s1), axis(s2)),");
    let variant = resolved_with(&valid, &facts).unwrap();
    assert!(variant.statements.iter().any(|s| matches!(
        s.kind,
        crate::variant::StatementKind::AlignLines { ref lines } if lines.len() == 2
    )));
    let parsed = read(&valid, &schema).unwrap();
    let printed = print(&parsed);
    assert!(
        printed.contains("align_lines(axis(s1), axis(s2)),"),
        "{printed}"
    );

    // Fewer than two lines refused at parse time.
    let too_few = two_frames("", "align_lines(axis(s1)),");
    assert!(read(&too_few, &schema).is_err());

    // Retired align_axes is rejected cleanly at parse time.
    let retired = two_frames("", "align_axes(left, right),");
    let errs = read(&retired, &schema).unwrap_err();
    assert!(
        errs.iter().any(|d| d.message.contains("align_axes")),
        "{errs:?}"
    );

    // Two lines from one frame refused.
    let same_frame = two_frames("", "align_lines(axis(s1), midline(g1), axis(s2)),");
    let errs = resolved_with(&same_frame, &facts).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("belongs to the same frame")),
        "{errs:?}"
    );

    // Full-coverage align_lines beside layout(align = "bottom") refused.
    let redundant_align = two_frames(
        "    align = \"bottom\",\n",
        "align_lines(axis(s1), axis(s2)),",
    );
    let errs = resolved_with(&redundant_align, &facts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("already aligns every frame")),
        "{errs:?}"
    );

    // Three frames: partial align_lines + layout(align = "bottom") accepted,
    // shared-frame merge accepted, and conflicting items on shared frame refused.
    let three_frames = |extra_layout: &str, stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(u1, g1, l1), right_end(u1, g1, l1)],
            rows = [
                u1 := row(\"M1\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
                l1 := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [s1 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row(\"M3\", sd = \"up\"),
                g2 := rail(net(\"vss\")),
                l2 := row(\"M4\", sd = \"down\"),
            ],
            symmetry = [s2 := mirror_y(nets = schematic())],
        ),
        frame(
            columns = [left_end(b, gb), right_end(b, gb)],
            rows = [
                b := row(\"M0\", sd = \"down\"),
                gb := rail(net(\"vss\")),
            ],
        ),
    ],
{extra_layout}    statements = [
        {stmts}
    ],
)
"
        )
    };
    assert!(
        resolved_with(
            &three_frames(
                "    align = \"bottom\",\n",
                "align_lines(axis(s1), axis(s2)),"
            ),
            &facts
        )
        .is_ok()
    );
    assert!(
        resolved_with(
            &three_frames(
                "",
                "align_lines(axis(s1), axis(s2)), align_lines(axis(s2), midline(gb)),"
            ),
            &facts
        )
        .is_ok()
    );
    // Two statements sharing a frame (via axis alias midline(g2)) merge cleanly in frontend
    // (row-anchor agreement is verified during declarations lowering).
    assert!(
        resolved_with(
            &three_frames(
                "",
                "align_lines(axis(s1), axis(s2)), align_lines(midline(g2), midline(gb)),"
            ),
            &facts
        )
        .is_ok()
    );
}

#[test]
fn vertical_rows_strap_allows_x_line_at_and_column_midline_and_rejects_y() {
    let facts = inverter_facts();
    let make_doc = |label_w_y: bool, label_bridge: bool, stmt: &str| {
        let w_y_decl = if label_w_y {
            "w_y := wire(net(\"y\"), in_order(y_pin, contacts(pmos)))"
        } else {
            "wire(net(\"y\"), in_order(y_pin, contacts(pmos)))"
        };
        let bridge_decl = if label_bridge {
            "bridge := strap(net(\"a\"), gate(pmos), gate(nmos))"
        } else {
            "strap(net(\"a\"), gate(pmos), gate(nmos))"
        };
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("a"), a_pin),
            expose(port("y"), y_pin),
            expose(port("vdd"), vdd_pin),
            expose(port("vss"), vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column(net("a"), to = ["top", "bottom"]),
                vdd_pin := column(net("vdd"), to = ["top", "bottom"]),
                left_end(vdd, pmos, nmos, vss),
                y_pin := column(net("y"), to = "top"),
                right_end(vdd, pmos, nmos, vss),
                vss_pin := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail(net("vdd"), contacts(pmos), vdd_pin),
                pmos := row(
                    "MP",
                    below = [t_y_pmos := track({w_y_decl})],
                    sd = "up",
                ),
                t_a := track(wire(net("a"), gate(pmos), a_pin)),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track(wire(net("y"), in_order(y_pin, contacts(nmos))))],
                    sd = "down",
                ),
                vss := rail(net("vss"), contacts(nmos), vss_pin),
            ],
            straps = [
                {bridge_decl},
            ],
        ),
    ],
    statements = [
        {stmt},
    ],
)
"#
        )
    };

    // Vertical gate-to-gate strap takes `x = ...` and pairs with a vertical column.
    resolve_text(
        &make_doc(false, true, "line_at(midline(bridge), x = 0)"),
        &facts,
    )
    .unwrap_or_else(|e| panic!("vertical strap with x=0 must pass: {e:?}"));
    resolve_text(
        &make_doc(false, true, "line_at(midline(bridge, y_pin), x = 0)"),
        &facts,
    )
    .unwrap_or_else(|e| panic!("vertical strap paired with vertical column must pass: {e:?}"));

    // Rejects `y = ...` on vertical gate-to-gate strap with clear orientation error.
    let err_y = resolve_text(
        &make_doc(false, true, "line_at(midline(bridge), y = 0)"),
        &facts,
    )
    .expect_err("vertical strap with y=0 must fail");
    let joined_y = err_y.join("\n");
    assert!(
        joined_y.contains("vertical") && joined_y.contains("`x`"),
        "{joined_y}"
    );

    // Rejects pairing vertical strap with a horizontal wire.
    let err_mix = resolve_text(
        &make_doc(true, true, "line_at(midline(bridge, w_y), x = 0)"),
        &facts,
    )
    .expect_err("vertical strap paired with horizontal wire must fail");
    assert!(
        err_mix.join("\n").contains("parallel conductors"),
        "{err_mix:?}"
    );

    // Still statically rejects horizontal wire with `x = ...` and vertical column with `y = ...`.
    let err_wx = resolve_text(
        &make_doc(true, false, "line_at(midline(w_y), x = 0)"),
        &facts,
    )
    .expect_err("horizontal wire with x=0 must fail");
    assert!(err_wx.join("\n").contains("horizontal"), "{err_wx:?}");
    let err_cy = resolve_text(
        &make_doc(false, false, "line_at(midline(y_pin), y = 0)"),
        &facts,
    )
    .expect_err("vertical column with y=0 must fail");
    assert!(err_cy.join("\n").contains("vertical"), "{err_cy:?}");
}
