// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a port's access: the endpoints that `between_joins` takes, and
//! the rows that a `contact_set` names there.

use crate::tests::fixtures::{inverter_facts, resolve_text, schema, simple_facts};
use crate::*;

#[test]
fn between_joins_enforces_exact_run_ownership_and_accepts_crossed_tracks() {
    let facts = inverter_facts();

    // 1. Valid track endpoints on a column (`between_joins(y_pin, t_y_pmos, t_y_nmos)`)
    //    pass frontend check and round-trip cleanly through canonical formatting.
    let valid_track_endpoints = r#"layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", between_joins(y_pin, t_y_pmos, t_y_nmos)),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column("a", to = ["top", "bottom"]),
                vdd_pin := column("vdd", to = ["top", "bottom"]),
                left_end(vdd, pmos, nmos, vss),
                y_pin := column("y", to = "top"),
                right_end(vdd, pmos, nmos, vss),
                vss_pin := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", contacts(pmos, "vdd"), vdd_pin),
                pmos := row(
                    "MP",
                    below = [t_y_pmos := track(wire("y", y_pin, contacts(pmos, "y")))],
                    sd = "up",
                ),
                t_a := track(wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track(wire("y", y_pin, contacts(nmos, "y")))],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin),
            ],
        ),
    ],
)
"#;
    resolve_text(valid_track_endpoints, &facts)
        .unwrap_or_else(|e| panic!("track endpoints on column must pass: {e:?}"));
    let doc = read(valid_track_endpoints, &schema()).expect("read");
    let formatted = print(&doc);
    assert!(
        formatted.contains("between_joins(y_pin, t_y_pmos, t_y_nmos)"),
        "{formatted}"
    );
    let reparsed = read(&formatted, &schema()).expect("reparse formatted");
    assert_eq!(print(&reparsed), formatted);

    // 2. A track that the column does NOT cross (`t_a`) is rejected.
    let uncrossed_track = valid_track_endpoints.replace(
        "between_joins(y_pin, t_y_pmos, t_y_nmos)",
        "between_joins(y_pin, t_y_pmos, t_a)",
    );
    let errs = resolve_text(&uncrossed_track, &facts)
        .expect_err("uncrossed track endpoint on column must fail");
    let joined = errs.join("\n");
    assert!(
        joined.contains("`y_pin`") && joined.contains("`t_a`") && joined.contains("does not cross"),
        "{joined}"
    );

    // 3. Column `between_joins(y_pin, other, yn)` referencing a labelled via on a
    //    DIFFERENT same-net column (`aux`) sharing the same track is rejected,
    //    naming both columns (`y_pin` and `aux`).
    let wrong_column_via = r#"layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", between_joins(y_pin, other, yn)),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column("a", to = ["top", "bottom"]),
                vdd_pin := column("vdd", to = ["top", "bottom"]),
                left_end(vdd, pmos, nmos, vss),
                y_pin := column("y", to = "top"),
                aux := column("y", to = "bottom"),
                right_end(vdd, pmos, nmos, vss),
                vss_pin := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", contacts(pmos, "vdd"), vdd_pin),
                pmos := row(
                    "MP",
                    below = [
                        t_y_pmos := track(
                            wire("y", y_pin, other := via(aux), contacts(pmos, "y")),
                        ),
                    ],
                    sd = "up",
                ),
                t_a := track(wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track(wire("y", yn := via(y_pin), contacts(nmos, "y")))],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin),
            ],
        ),
    ],
)
"#;
    let errs = resolve_text(wrong_column_via, &facts)
        .expect_err("via from another same-net column must be rejected");
    let joined = errs.join("\n");
    assert!(
        joined.contains("`y_pin`") && joined.contains("`aux`") && joined.contains("`other`"),
        "{joined}"
    );

    // Valid vias belonging to `y_pin` itself succeed.
    let valid_column_vias = wrong_column_via
        .replace(
            "between_joins(y_pin, other, yn)",
            "between_joins(y_pin, yp, yn)",
        )
        .replace(
            "wire(\"y\", y_pin, other := via(aux), contacts(pmos, \"y\"))",
            "wire(\"y\", yp := via(y_pin), aux, contacts(pmos, \"y\"))",
        );
    resolve_text(&valid_column_vias, &facts)
        .unwrap_or_else(|e| panic!("valid column vias must pass: {e:?}"));

    // 4. Horizontal wire `between_joins(w_top, j_bot, yp)` referencing a labelled
    //    join on a DIFFERENT wire/track (`w_bot`) is rejected, naming both wires;
    //    referencing a labelled via `yn` from `w_bot` on the SAME column is also
    //    rejected, naming both wires; valid labelled join + via on `w_top` succeed.
    let make_horiz = |expr: &str, top_wire: &str, bot_wire: &str, stmts: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", {expr}),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column("a", to = ["top", "bottom"]),
                vdd_pin := column("vdd", to = ["top", "bottom"]),
                left_end(vdd, pmos, nmos, vss),
                y_pin := column("y", to = "top"),
                right_end(vdd, pmos, nmos, vss),
                vss_pin := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", contacts(pmos, "vdd"), vdd_pin),
                pmos := row(
                    "MP",
                    below = [t_y_pmos := track({top_wire})],
                    sd = "up",
                ),
                t_a := track(wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track({bot_wire})],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin),
            ],
        ),
    ],
    statements = [{stmts}],
)
"#
        )
    };
    let bad_join_wire = make_horiz(
        "between_joins(w_top, j_bot, yp)",
        "w_top := wire(\"y\", yp := via(y_pin), contacts(pmos, \"y\"))",
        "w_bot := wire(\"y\", y_pin, j_bot := contacts(nmos, \"y\"))",
        "above(w_top, w_bot)",
    );
    let errs = resolve_text(&bad_join_wire, &facts)
        .expect_err("join label from another wire must be rejected");
    let joined = errs.join("\n");
    assert!(
        joined.contains("`w_top`") && joined.contains("`w_bot`") && joined.contains("`j_bot`"),
        "{joined}"
    );

    let bad_via_wire = make_horiz(
        "between_joins(w_top, j_top, yn)",
        "w_top := wire(\"y\", y_pin, j_top := contacts(pmos, \"y\"))",
        "w_bot := wire(\"y\", yn := via(y_pin), contacts(nmos, \"y\"))",
        "above(w_top, w_bot)",
    );
    let errs = resolve_text(&bad_via_wire, &facts)
        .expect_err("via from another wire on the same column must be rejected");
    let joined = errs.join("\n");
    assert!(
        joined.contains("`w_top`") && joined.contains("`w_bot`") && joined.contains("`yn`"),
        "{joined}"
    );

    let ok_wire = make_horiz(
        "between_joins(w_top, j_top, yp)",
        "w_top := wire(\"y\", yp := via(y_pin), j_top := contacts(pmos, \"y\"))",
        "wire(\"y\", y_pin, contacts(nmos, \"y\"))",
        "",
    );
    resolve_text(&ok_wire, &facts)
        .unwrap_or_else(|e| panic!("valid join label + via on target wire must pass: {e:?}"));

    let ok_wire_col = make_horiz(
        "between_joins(w_top, j_top, y_pin)",
        "w_top := wire(\"y\", y_pin, j_top := contacts(pmos, \"y\"))",
        "wire(\"y\", y_pin, contacts(nmos, \"y\"))",
        "",
    );
    resolve_text(&ok_wire_col, &facts)
        .unwrap_or_else(|e| panic!("valid column endpoint on target wire must pass: {e:?}"));
}

#[test]
fn port_access_rejects_device_row_contact_set_bare_and_in_union() {
    let facts = inverter_facts();
    let base = |label_w_y: bool, y_access: &str| {
        let w_y_decl = if label_w_y {
            "w_y := wire(\"y\", y_pin, contacts(pmos, \"y\"))"
        } else {
            "wire(\"y\", y_pin, contacts(pmos, \"y\"))"
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", {y_access}),
            port("vdd", vdd_pin),
            port("vss", vss_pin),
        ],
    ),
    frames = [
        frame(
            columns = [
                a_pin := column("a", to = ["top", "bottom"]),
                vdd_pin := column("vdd", to = ["top", "bottom"]),
                left_end(vdd, pmos, nmos, vss),
                y_pin := column("y", to = "top"),
                right_end(vdd, pmos, nmos, vss),
                vss_pin := column("vss", to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail("vdd", contacts(pmos, "vdd"), vdd_pin),
                pmos := row(
                    "MP",
                    below = [t_y_pmos := track({w_y_decl})],
                    sd = "up",
                ),
                t_a := track(wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track(wire("y", y_pin, contacts(nmos, "y")))],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin),
            ],
        ),
    ],
)
"#
        )
    };

    // Bare device-row `contact_set(pmos, "y")` rejected.
    let errs_bare = resolve_text(&base(false, "contact_set(pmos, \"y\")"), &facts)
        .expect_err("bare device-row contact_set in port access must fail");
    let msg_bare = errs_bare.join("\n");
    assert!(
        msg_bare.contains("`pmos`") && msg_bare.contains("placed block or private subcell site"),
        "{msg_bare}"
    );

    // Device-row `contact_set(pmos, "y")` inside `union(...)` rejected.
    let errs_union = resolve_text(
        &base(false, "union(y_pin, contact_set(pmos, \"y\"))"),
        &facts,
    )
    .expect_err("device-row contact_set inside union in port access must fail");
    let msg_union = errs_union.join("\n");
    assert!(
        msg_union.contains("`pmos`") && msg_union.contains("placed block or private subcell site"),
        "{msg_union}"
    );

    // Device-row `contact_set(pmos, "y")` as an endpoint of `between_joins(...)` remains valid.
    resolve_text(
        &base(true, "between_joins(w_y, contact_set(pmos, \"y\"), y_pin)"),
        &facts,
    )
    .unwrap_or_else(|e| panic!("contact_set as between_joins endpoint must remain allowed: {e:?}"));
}

#[test]
fn between_joins_rejects_repeated_contact_set_gate_and_label_alias_endpoints() {
    use circuit_rust_proto::ledare::module;

    let mut facts = simple_facts(&["outn", "outp", "vdd", "vss"], &[]);
    if let Some(module::Body::Netlist(nl)) = &mut facts.module.body {
        nl.nets.push("tail".into());
    }
    facts.devices.insert(
        "M1".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "outn".into()),
                ("g".into(), "outp".into()),
                ("s".into(), "tail".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    let make_doc = |w_def: &str, wg_def: &str, outn_expr: &str, outp_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("outn", {outn_expr}),
            port("outp", {outp_expr}),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                a := column("outn", to = "top"),
                left_end(top, r, bottom),
                right_end(top, r, bottom),
                g_col := column("outp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track({w_def}),
                r := row("M1", sd = "up"),
                t2 := track({wg_def}),
                bottom := rail("vss"),
            ],
        ),
    ],
)
"#
        )
    };

    for (label, w_def, wg_def, outn_expr, outp_expr) in [
        (
            "repeated contact_set",
            r#"w := wire("outn", [contacts(r, "outn"), a])"#,
            r#"wire("outp", gate(r, "outp"), g_col)"#,
            r#"between_joins(w, contact_set(r, "outn"), contact_set(r, "outn"))"#,
            "g_col",
        ),
        (
            "join label and matching contact_set",
            r#"w := wire("outn", [j_c := contacts(r, "outn"), a])"#,
            r#"wire("outp", gate(r, "outp"), g_col)"#,
            r#"between_joins(w, j_c, contact_set(r, "outn"))"#,
            "g_col",
        ),
        (
            "repeated gate",
            r#"wire("outn", [contacts(r, "outn"), a])"#,
            r#"wg := wire("outp", gate(r, "outp"), g_col)"#,
            "a",
            r#"between_joins(wg, gate(r, "outp"), gate(r, "outp"))"#,
        ),
        (
            "join label and matching gate",
            r#"wire("outn", [contacts(r, "outn"), a])"#,
            r#"wg := wire("outp", j_g := gate(r, "outp"), g_col)"#,
            "a",
            r#"between_joins(wg, j_g, gate(r, "outp"))"#,
        ),
    ] {
        let errs = resolve_text(&make_doc(w_def, wg_def, outn_expr, outp_expr), &facts)
            .expect_err(&format!("{label}: repeated endpoint must fail"));
        assert!(
            errs.iter().any(|m| m.contains("two distinct endpoints")),
            "{label}: expected distinct-endpoints diagnostic, got: {errs:?}"
        );
    }
}
