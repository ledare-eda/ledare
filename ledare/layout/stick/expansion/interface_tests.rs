// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the authored interface (interface.rs): the pieces and pins that
//! a port exports, forwards through a private subcell, and the grounding of
//! the shields.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::{Rows, object::Role};
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{
    MESSAGE, expanded, expanded_with, expanded_with_circuit, runfile, set_mos_fingers,
};

#[test]
fn between_joins_station_membership_tracks_multi_piece_exports_vertical_strap_and_device_contact_set()
 {
    use expansion_rust_proto::ledare::stick::authored_access_leaf;
    use physical_interface_rust_proto::ledare::Axis;
    use stick_frontend::variant::{AccessExpr, JoinEndpoint, PortBody};

    // 1. Three-stop column `c_out`: authored `expose(port("outn"), between_joins(c_out, t_top, t_bot))`
    //    using Def::Track endpoints must emit individual per-piece Export entries
    //    (not combined via `export_parts`), while `authored_interface` groups both
    //    pieces into ONE public pin.
    let extra_port_cols = r#"
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
"#;
    let extra_port_decls = r#"
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
"#;

    let authored_three_stop = format!(
        r#"layout(
    interface = interface(
        exports = [
            expose(port("outn"), between_joins(c_out, t_top, t_bot)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r2, g2, r3, g3),
                c_out := column(net("outn"), layer = "m3"),
                right_end(g1, r1, r2, g2, r3, g3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row(
                    "M1",
                    below = [t_top := track(wire(net("outn"), c_out, contacts(r1)))],
                    sd = "up",
                ),
                r2 := row(
                    "MB",
                    below = [t_mid := track(wire(net("outn"), c_out, contacts(r2)))],
                    sd = "up",
                ),
                g2 := rail(net("vss")),
                r3 := row(
                    "M3",
                    below = [t_bot := track(wire(net("outn"), c_out, contacts(r3)))],
                    sd = "up",
                ),
                g3 := rail(net("vdd")),
            ],
        ),
    ],
)
"#
    );
    let exp_authored = expanded(&authored_three_stop).expect("authored three-stop expands");
    let authored_exports: Vec<_> = exp_authored
        .graph
        .as_option()
        .unwrap()
        .exports
        .iter()
        .filter(|e| e.net == "outn")
        .cloned()
        .collect();
    assert_eq!(authored_exports.len(), 2, "expected 2 per-piece exports");
    assert!(
        authored_exports
            .iter()
            .all(|e| !e.run && e.parts.is_empty()),
        "individual piece exports must not merge via parts: {authored_exports:?}"
    );
    let iface = exp_authored
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let outn_port = iface
        .ports
        .iter()
        .find(|p| p.name == "outn")
        .expect("outn port");
    assert_eq!(outn_port.sites.len(), 1);
    let Some(authored_access_leaf::Kind::Segments(segs)) = &outn_port.sites[0].leaves[0].kind
    else {
        panic!("expected Segments leaf");
    };
    assert_eq!(segs.segments.len(), 2);

    // 2. Defense-in-depth in expansion: mutating a valid `between_joins(c_out, vp, vb)`
    //    to reference `other := via(aux)` on a different same-net column sharing the track
    //    must be rejected by expansion, naming both `c_out` and `aux`.
    let two_cols_valid = format!(
        r#"layout(
    interface = interface(
        exports = [
            expose(port("outn"), between_joins(c_out, vp, vb)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r3),
                c_out := column(net("outn"), layer = "m3"),
                aux := column(net("outn"), layer = "m3", to = "bottom"),
                right_end(g1, r1, r3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            wire(net("outn"), vp := via(c_out), other := via(aux), contacts(r1)),
                        ),
                    ],
                    sd = "up",
                ),
                r3 := row(
                    "MB",
                    below = [
                        t_bot := track(
                            wire(net("outn"), vb := via(c_out), contacts(r3)),
                        ),
                    ],
                    sd = "up",
                ),
            ],
        ),
    ],
    statements = [
        left_to_right(vp, other),
    ],
)
"#
    );
    let errs_wrong_col = expanded_with(&two_cols_valid, |variant| {
        let other = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("other"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("other");
        let iface = variant.interface.as_mut().expect("interface");
        let PortBody::Single(AccessExpr::BetweenJoins { first, .. }) = &mut iface.ports[0].body
        else {
            panic!("expected BetweenJoins");
        };
        **first = JoinEndpoint::Thing(other, first.range());
    })
    .expect_err("expansion must reject via belonging to another column");
    let msg = errs_wrong_col.join("\n");
    assert!(
        msg.contains("`c_out`") && msg.contains("`aux`") && msg.contains("`other`"),
        "{msg}"
    );

    // 3. Defense-in-depth in expansion: horizontal wire `between_joins(w_top, j_top, vp)`
    //    mutated to reference `vb` (via on `w_bot`) is rejected naming both `w_top` and `w_bot`.
    let horiz_valid = format!(
        r#"layout(
    interface = interface(
        exports = [
            expose(port("outn"), between_joins(w_top, j_top, vp)),
            {extra_port_decls}
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r3),
                c_out := column(net("outn"), layer = "m3"),
                right_end(g1, r1, r3),
                {extra_port_cols}
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            w_top := wire(net("outn"), vp := via(c_out), j_top := contacts(r1)),
                        ),
                    ],
                    sd = "up",
                ),
                r3 := row(
                    "MB",
                    below = [
                        t_bot := track(
                            w_bot := wire(net("outn"), vb := via(c_out), contacts(r3)),
                        ),
                    ],
                    sd = "up",
                ),
            ],
        ),
    ],
    statements = [
        top_to_bottom(w_top, w_bot),
        top_to_bottom(vp, vb),
    ],
)
"#
    );
    let errs_wrong_wire_via = expanded_with(&horiz_valid, |variant| {
        let vb = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("vb"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("vb");
        let iface = variant.interface.as_mut().expect("interface");
        let PortBody::Single(AccessExpr::BetweenJoins { last, .. }) = &mut iface.ports[0].body
        else {
            panic!("expected BetweenJoins");
        };
        **last = JoinEndpoint::Thing(vb, last.range());
    })
    .expect_err("expansion must reject via from another wire on the same column");
    let msg = errs_wrong_wire_via.join("\n");
    assert!(
        msg.contains("`w_top`") && msg.contains("`w_bot`") && msg.contains("`vb`"),
        "{msg}"
    );

    // 4. Vertical gate-to-gate strap `bridge` expands `line_at(midline(bridge), x = 0)`
    //    and `midline(bridge, c_out)` cleanly as vertical `BoundLine`s, and rejects `y = 0`.
    let vert_strap = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), bridge),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), c_out),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1, r2),
                c_out := column(net("outn"), layer = "m3", to = "top"),
                right_end(g1, r1, r2),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row(
                    "M0",
                    below = [t_top := track(wire(net("outn"), c_out, contacts(r2)))],
                    sd = "up",
                ),
                r2 := row("MB", sd = "down"),
            ],
            straps = [
                bridge := strap(net("bias"), gate(r1), gate(r2)),
            ],
        ),
    ],
    statements = [
        line_at(midline(bridge), x = 0),
        line_at(midline(bridge, c_out), x = 0),
    ],
)
"#;
    let exp_strap = expanded(vert_strap).unwrap_or_else(|e| panic!("vertical strap failed: {e:?}"));
    assert_eq!(exp_strap.bound_lines.len(), 2);
    let strap_iface = exp_strap
        .authored_interface
        .as_option()
        .expect("authored_interface");
    assert_eq!(
        strap_iface.line_positions[0].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
    assert_eq!(
        strap_iface.line_positions[1].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
    let vert_strap_bad_y = vert_strap.replace(
        "line_at(midline(bridge), x = 0),",
        "line_at(midline(bridge), y = 0),",
    );
    let errs_y = expanded(&vert_strap_bad_y).expect_err("vertical strap with y=0 must fail");
    assert!(
        errs_y.join("\n").contains("vertical") && errs_y.join("\n").contains("`x`"),
        "{errs_y:?}"
    );

    // 5. Defense-in-depth in expansion: device-row `contact_set` in port access rejected.
    let errs_device_cs = expanded_with(&horiz_valid, |variant| {
        let r1 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("r1"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("r1");
        let iface = variant.interface.as_mut().expect("interface");
        iface.ports[0].body = PortBody::Single(AccessExpr::ContactSet(
            stick_frontend::variant::ContactSet {
                of: stick_frontend::variant::Of {
                    band: r1,
                    half: None,
                },
                net: "outn".into(),
                parts: Vec::new(),
                pins: None,
                range: iface.ports[0].range,
            },
        ));
    })
    .expect_err("expansion must reject device-row contact_set in port access");
    let msg = errs_device_cs.join("\n");
    assert!(
        msg.contains("`r1`") && msg.contains("placed block or private subcell pin"),
        "{msg}"
    );
}

#[test]
fn run_at_end_multi_piece_rail_matches_whole_run_export() {
    let diagram = r#"layout(
    interface = interface(
        exports = [
            expose(port("vss"), run_at_end(g1, "left")),
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
        ],
    ),
    frames = [
        frame(
            columns = [
                vss_col := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                left_end(g1, r1),
                right_end(g1, r1),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail(net("vss"), contacts(r1), vss_col, to = ["left", "right"]),
                r1 := row("M0", sd = "up"),
            ],
        ),
    ],
)
"#;
    let exp = expanded(diagram).unwrap_or_else(|e| panic!("multi-piece run_at_end failed: {e:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let vss_exp = graph
        .exports
        .iter()
        .find(|e| e.net == "vss")
        .expect("vss export");
    assert!(
        vss_exp.run,
        "multi-piece rail run_at_end must export the whole run (`run = true`)"
    );
    let iface = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let vss_port = iface
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss port");
    let leaf = &vss_port.sites[0].leaves[0];
    let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
        &leaf.kind
    else {
        panic!("expected AuthoredSegments for run_at_end(rail)");
    };
    assert!(
        segs.expand_whole_run,
        "AuthoredSegments must set expand_whole_run = true to match the whole-run export"
    );
    assert_eq!(segs.segments, vec![vss_exp.segment.clone()]);
}

#[test]
fn between_joins_resolves_both_joins_sharing_a_via() {
    let make_diagram = |endpoint: &str, label_bot: bool| {
        let bot_join = if label_bot {
            r#"g_bot := gate(r2)"#
        } else {
            r#"gate(r2)"#
        };
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), between_joins(w_bias, c_bias, {endpoint})),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                c_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                left_end(g1, r1, r2),
                right_end(g1, r1, r2),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row("M0", sd = "up"),
                t_b := track(
                    w_bias := wire(net("bias"), c_bias, gate(r1), {bot_join}),
                ),
                r2 := row("MB", sd = "down"),
            ],
        ),
    ],
)
"#
        )
    };
    let segments_for = |ep: &str, label_bot: bool| -> Vec<String> {
        let exp = expanded(&make_diagram(ep, label_bot))
            .unwrap_or_else(|e| panic!("between_joins with endpoint `{ep}` failed: {e:?}"));
        let iface = exp
            .authored_interface
            .as_option()
            .expect("authored_interface");
        let port = iface
            .ports
            .iter()
            .find(|p| p.name == "bias")
            .expect("bias port");
        let Some(expansion_rust_proto::ledare::stick::authored_access_leaf::Kind::Segments(segs)) =
            &port.sites[0].leaves[0].kind
        else {
            panic!("expected AuthoredSegments");
        };
        segs.segments.clone()
    };

    let via_top = segments_for(r#"gate(r1)"#, false);
    let via_bot = segments_for(r#"gate(r2)"#, false);
    let via_bot_label = segments_for("g_bot", true);
    assert!(!via_top.is_empty());
    assert_eq!(
        via_bot, via_top,
        "lower shared-via gate must match upper gate stop"
    );
    assert_eq!(
        via_bot_label, via_top,
        "lower shared-via join label must match upper gate stop"
    );
}

#[test]
fn stick_interface_rejects_duplicate_and_overlapping_union_operands() {
    let make_doc = |vdd_expr: &str, outn_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), {outn_expr}),
            expose(port("outp"), p_outp),
            expose(port("vdd"), {vdd_expr}),
            expose(port("vss"), vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                vdd_l := column(net("vdd")),
                left_end(vdd, loads, vss),
                outn_col := column(net("outn"), to = "top"),
                right_end(vdd, loads, vss),
                p_bias := column(net("bias"), to = ["top", "bottom"]),
                p_inn := column(net("inn"), to = ["top", "bottom"]),
                p_inp := column(net("inp"), to = ["top", "bottom"]),
                p_mid := column(net("mid"), to = ["top", "bottom"]),
                p_outp := column(net("outp"), to = ["top", "bottom"]),
            ],
            rows = [
                vdd := rail(net("vdd"), vdd_l, to = ["left", "right"]),
                t1 := track(wire(net("outn"), outn_col, contacts(loads))),
                loads := row("M3", sd = "up"),
                vss := rail(net("vss")),
            ],
        ),
    ],
)
"#
        )
    };

    for (label, vdd_expr, outn_expr) in [
        ("repeated column", "vdd", "union(outn_col, outn_col)"),
        (
            "column plus edge_part",
            "vdd",
            "union(outn_col, edge_part(outn_col, \"top\"))",
        ),
        (
            "rail plus run_at_end",
            "union(vdd, run_at_end(vdd, \"left\"))",
            "outn_col",
        ),
        (
            "run_at_end plus edge_part on rail",
            "union(run_at_end(vdd, \"left\"), edge_part(vdd, \"left\"))",
            "outn_col",
        ),
    ] {
        let errs = expanded(&make_doc(vdd_expr, outn_expr))
            .expect_err(&format!("{label}: overlapping union must be rejected"));
        let joined = errs.join("\n");
        assert!(
            joined.contains("more than once") || joined.contains("overlaps earlier"),
            "{label}: unexpected diagnostic:\n{joined}"
        );
    }
}

#[test]
fn between_joins_repeated_bracketed_endpoint_is_refused_and_distinct_bracketed_pair_succeeds() {
    let make_doc = |mid_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), {mid_expr}),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), ground),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(pair, tail, ground),
                right_end(pair, tail, ground),
                p_bias := column(net("bias"), to = ["top", "bottom"]),
                p_inn := column(net("inn"), to = ["top", "bottom"]),
                p_inp := column(net("inp"), to = ["top", "bottom"]),
                p_outn := column(net("outn"), to = ["top", "bottom"]),
                p_outp := column(net("outp"), to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), to = ["top", "bottom"]),
            ],
            rows = [
                pair := row(
                    "M1 M2",
                    above = [t := track(w := wire(net("mid"), [contacts(chain), a, b]))],
                    sd = "up",
                ),
                tail := row("M0", sd = "up"),
                ground := rail(net("vss")),
            ],
        ),
        frame(
            columns = [
                left_end(chain, body),
                a := column(net("mid"), to = "top"),
                b := column(net("mid"), to = "top"),
                right_end(chain, body),
            ],
            rows = [
                chain := resistors("R1 R2", body := rail(net("vss")), tap = "down", turned = [part("R1")]),
            ],
        ),
    ],
    align = "top",
)
"#
        )
    };
    let errs = expanded(&make_doc("between_joins(w, a, a)"))
        .expect_err("repeated bracketed endpoint `between_joins(w, a, a)` must fail");
    assert!(
        errs.iter().any(|m| m.contains("two distinct endpoints")),
        "expected distinct-endpoints diagnostic, got: {errs:?}"
    );
    for (label, expr) in [
        (
            "repeated contact_set",
            r#"between_joins(w, contact_set(chain, net("mid")), contact_set(chain, net("mid")))"#,
        ),
        (
            "contact_set and equivalent filtered contact_set",
            r#"between_joins(w, contact_set(chain, net("mid"), only = [term("R1.b"), term("R2.a")]), contact_set(chain, net("mid")))"#,
        ),
    ] {
        let cs_errs = expanded(&make_doc(expr))
            .expect_err(&format!("{label} must fail on bracketed contacts"));
        assert!(
            cs_errs.iter().any(|m| m.contains("two distinct endpoints")),
            "{label}: expected distinct-endpoints diagnostic, got: {cs_errs:?}"
        );
    }
    let ok = expanded(&make_doc("between_joins(w, a, b)"))
        .unwrap_or_else(|e| panic!("distinct bracketed columns must succeed: {e:?}"));
    let graph = ok.graph.as_option().expect("graph");
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "mid" && e.segment == "w/chain.R1.b-chain.R2.a"),
        "expected bracketed piece export, got: {:?}",
        graph.exports
    );
}

#[test]
fn shield_grounding_respects_inner_outer_part_selection_after_placement() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let make_doc = |vss_export: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(supply),
                sh_l := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                sh_r := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                right_end(supply),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                t_gnd := track(
                    wire(
                        net("vss"),
                        sh_l,
                        contacts(left(supply), key = "left"),
                        sh_r,
                        layer = "m4",
                    ),
                ),
                supply := cells("XS | XU", mirrored = [part("XU")]),
            ],
        ),
    ],
    statements = [
        shield(net("bias"), by = net("vss")),
    ],
)
"#
        )
    };
    let run_case =
        |vss_export: &str| -> Result<expansion_rust_proto::ledare::stick::Expanded, Vec<String>> {
            let doc = make_doc(vss_export);
            let pool =
                Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
            let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
            let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
            let circuit = runfile("FIXTURE_CIRCUIT");
            let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
                .unwrap()
                .without_port_pin_check();
            let pdk = Pdk::new("gf180mcuD");
            let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
            let document = read(&doc, &schema).unwrap();
            let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
            let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
            let switches = switches(&document, &parameters, pdk);
            let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
            let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
            let mut rows = stick_expansion_testing::placed(
                declarations,
                &Package::decode_from_slice(&circuit).unwrap(),
                &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
                &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
            )
            .unwrap();

            // Give XS (in left half, axis at x = 0) two vss pins:
            // "left" at x = -2200..-2000 (outer) and "right" at x = -400..-200 (inner).
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == "supply")
                .expect("supply row");
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == "XS" && c.terminal == "s")
                .expect("XS.s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == "XS" && c.terminal == "s"));
            for (site_key, x0, x1) in [("left", -2200i64, -2000i64), ("right", -400i64, -200i64)] {
                let mut c = base.clone();
                c.name = format!("supply.XS.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.site_region =
                    MessageField::some(physical_interface_rust_proto::ledare::CanonicalRegion {
                        slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                            x0,
                            x1,
                            y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                                y0: 100,
                                y1: 500,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                if let Some(s) = c.shape.as_option_mut() {
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0: 100,
                        x1,
                        y1: 500,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
            crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
        };

    // `inner(contact_set(left(supply), net("vss")))` selects `XS.s.right`, while shields wire
    // exclusively to `key = "left"` (`XS.s.left`) -> must fail with ungrounded shields.
    let errs = run_case(r#"inner(contact_set(left(supply), net("vss")))"#)
        .expect_err("inner() selecting right pin must not ground shields wired only to left pin");
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_l")),
        "expected sh_l ungrounded diagnostic, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_r")),
        "expected sh_r ungrounded diagnostic, got: {errs:?}"
    );

    // `outer(contact_set(left(supply), net("vss")))` selects `XS.s.left`, matching the shield wire -> succeeds.
    run_case(r#"outer(contact_set(left(supply), net("vss")))"#)
        .unwrap_or_else(|e| panic!("outer() selecting left pin must ground shields: {e:?}"));
}

#[test]
fn shield_grounding_keeps_independent_vertical_strap_arms_separate() {
    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |vss_export: &str| {
        let doc = format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(supply, lower),
                sh_l := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                sh_r := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                right_end(supply, lower),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                t_gnd := track(
                    wire(net("vss"), sh_l, contacts(left(supply)), sh_r, layer = "m4"),
                ),
                supply := cells("XS | XU", mirrored = [part("XU")]),
                lower := cells("XV | XW", mirrored = [part("XW")]),
            ],
            straps = [
                bridge := strap(
                    net("vss"),
                    contacts(supply),
                    contacts(lower),
                    layer = "m3",
                ),
            ],
        ),
    ],
    statements = [
        shield(net("bias"), by = net("vss")),
    ],
)
"#
        );
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(&doc, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // Exporting only the right vertical arm (`XU`–`XW`) does not ground shields wired
    // exclusively to the disconnected left arm (`XS`).
    let errs = run_case(
        r#"between_joins(bridge, contact_set(right(supply), net("vss")), contact_set(right(lower), net("vss")))"#,
    )
    .expect_err("exporting only the right vertical arm must not ground left-wired shields");
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_l")),
        "expected sh_l ungrounded diagnostic, got: {errs:?}"
    );
    assert!(
        errs.iter()
            .any(|m| m.contains("joins no rail") && m.contains("sh_r")),
        "expected sh_r ungrounded diagnostic, got: {errs:?}"
    );

    // Exporting the left arm (`XS`–`XV`) grounds both shields cleanly.
    run_case(
        r#"between_joins(bridge, contact_set(left(supply), net("vss")), contact_set(left(lower), net("vss")))"#,
    )
    .unwrap_or_else(|e| panic!("exporting the left vertical arm must ground shields: {e:?}"));
}

#[test]
fn stick_expansion_whole_forwards_through_private_subcell_and_rejects_broken_chain() {
    use buffa::{EnumValue, MessageField};
    use expansion_rust_proto::ledare::stick::authored_access_leaf;
    use physical_interface_rust_proto::ledare::{Axis, WholeForwardRequirement};
    use placed_rust_proto::ledare::rows::{
        Anchor, Contact, Object, PlacedInstance, PlacedLandmark, PlacedPort, Row,
        contact::Kind as ContactKind,
    };

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist.devices.clear();
            netlist
                .instances
                .retain(|i| matches!(i.name.as_str(), "X1" | "X2"));
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();

    // Parent layout places private subcell `wrap_sub()` (which owns schematic instance `X1`)
    // alongside direct instance `X2`, forwarding `X1.a` across `wrap_sub` and wiring `vdd`
    // locally without breaking the whole-forward chain, plus using `landmark_of(w_row, "sig")`
    // in `align_lines` and `contact_set(w_row, net("vss"), key = "main")` in `port(...)`.
    let diagram = r#"def wrap_sub():
    return layout(
        interface = interface(
            exports = [
                forward(port("X1.a")),
                forward(port("X1.vdd")),
                expose(net("mid"), pin(port("X1.y"))),
                expose(net("vss"), pins = {"main": pin(port("X1.vss")), "aux": vss_aux}, optional_pins = ["aux"]),
            ],
            landmarks = {"sig": landmark_of(part("X1"), "sig")},
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    vss_aux := column(net("vss"), layer = "m3", to = "bottom"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cell(
                        part("X1"),
                        above = [
                            t_vss := track(wire(net("vss"), contacts(s1), vss_aux, layer = "m3")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        exports = [
            forward(port("X1.a")),
            forward(port("X1.vdd")),
            expose(port("mid"), contact_set(w_row, net("mid"))),
            expose(port("vss"), contact_set(w_row, net("vss"), key = "main")),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
        ],
        landmarks = {"outer_sig": landmark_of(w_row, "sig")},
    ),
    frames = [
        frame(
            columns = [
                left_end(w_row),
                right_end(w_row),
            ],
            rows = [
                w_row := cell(
                    wrap_sub(),
                    above = [
                        t_vdd := track(wire(net("vdd"), contacts(w_row), layer = "m4", to = "left")),
                    ],
                ),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r2 := cell(part("X2")),
            ],
        ),
    ],
    statements = [
        align_lines(landmark_of(w_row, "sig"), landmark_of(part("X2"), "sig")),
    ],
)
"#;

    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let doc = read(diagram, &schema).expect("diagram parses");
    let params = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&doc, &params, pdk.clone()).expect("evaluates");
    let sw = switches(&doc, &params, pdk);
    let variant = resolve(&doc, &sw, &values, &facts).expect("resolves");

    // 1. Verify declarations resolve `landmark_of(w_row, "sig")` to instance `wrap_sub`.
    let decls =
        crate::declarations::declarations(&variant, "test.stk", diagram).expect("declarations");
    assert_eq!(decls.align_links.len(), 1);
    let a = decls.align_links[0].anchor.as_option().unwrap();
    let b = decls.align_links[0].ref_anchor.as_option().unwrap();
    assert!(
        (a.instance == "wrap_sub" && b.instance == "X2")
            || (a.instance == "X2" && b.instance == "wrap_sub"),
        "expected align_lines between wrap_sub and X2: a={a:?}, b={b:?}"
    );

    // 2. Synthesize placed rows for `w_row` (checked private subcell `wrap_sub`) and `r2` (`X2`),
    //    and verify expansion emits `AuthoredWholeForward` for `bias` (`X1.a`) and `vdd` (`X1.vdd`)
    //    targeting placed contact on `wrap_sub`, plus exact-1-site `contact_set` for `vss`.
    let mk_shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
        MessageField::some(cell_rust_proto::ledare::Shape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(cell_rust_proto::ledare::Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        })
    };
    let build_rows = |vdd_whole_forward: bool| -> Rows {
        let mut rows = Rows::default();
        rows.rows.push(Row {
            name: "w_row".into(),
            frame: "frame_0".into(),
            offset: 0,
            placed_instances: vec![PlacedInstance {
                instance: "wrap_sub".into(),
                checked: true,
                is_subcell: true,
                landmarks: vec![PlacedLandmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: 4000,
                    ..Default::default()
                }],
                ports: vec![
                    PlacedPort {
                        name: "bias".into(),
                        parent_net: "bias".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.bias".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "X1".into(),
                            child_port: "a".into(),
                            site_keys: vec![String::new()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.vdd".into()],
                        whole_forward: if vdd_whole_forward {
                            MessageField::some(WholeForwardRequirement {
                                instance: "X1".into(),
                                child_port: "vdd".into(),
                                site_keys: vec![String::new()],
                                ..Default::default()
                            })
                        } else {
                            MessageField::none()
                        },
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "mid".into(),
                        parent_net: "mid".into(),
                        single_unnamed_site: true,
                        contacts: vec!["w_row.wrap_sub.mid".into()],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "w_row.wrap_sub.vss.main".into(),
                            "w_row.wrap_sub.vss.aux".into(),
                        ],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                Contact {
                    name: "w_row.wrap_sub.bias".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "bias".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 0,
                                x1: 200,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "bias", 0, 100, 200, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vdd".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vdd".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 300,
                                x1: 500,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vdd", 300, 100, 500, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.mid".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "mid".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 600,
                                x1: 800,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "mid", 600, 100, 800, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vss.main".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vss".into(),
                    site_key: "main".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 900,
                                x1: 1100,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vss", 900, 100, 1100, 300),
                    ..Default::default()
                },
                Contact {
                    name: "w_row.wrap_sub.vss.aux".into(),
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: "wrap_sub".into(),
                    terminal: "vss".into(),
                    site_key: "aux".into(),
                    optional_site: true,
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: 1200,
                                x1: 1400,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: 100,
                                        y1: 300,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: mk_shape("m3", "vss", 1200, 100, 1400, 300),
                    ..Default::default()
                },
            ],
            ..Default::default()
        });
        rows.rows.push(Row {
            name: "r2".into(),
            frame: "frame_1".into(),
            offset: 0,
            placed_instances: vec![PlacedInstance {
                instance: "X2".into(),
                checked: true,
                is_subcell: false,
                landmarks: vec![PlacedLandmark {
                    name: "sig".into(),
                    axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    coordinate_quarter_nm: 4000,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        });
        for row_name in ["w_row", "r2"] {
            rows.objects.push(Object {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                role: EnumValue::from(Role::BOUND),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: 0,
                    y0: 0,
                    x1: 2000,
                    y1: 2000,
                    ..Default::default()
                }),
                ..Default::default()
            });
            rows.anchors.push(Anchor {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                ..Default::default()
            });
        }
        rows
    };

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
    };
    let ok_rows = build_rows(true);
    let exp = crate::expand_freeing(&variant, &ok_rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("whole-forward through private subcell must expand cleanly");
    let authored = exp
        .authored_interface
        .as_option()
        .expect("authored_interface");
    let bias_port = authored
        .ports
        .iter()
        .find(|p| p.name == "bias")
        .expect("bias");
    let wf = bias_port.whole_forward.as_option().expect("whole_forward");
    assert_eq!((wf.instance.as_str(), wf.child_port.as_str()), ("X1", "a"));
    let Some(authored_access_leaf::Kind::ChildSite(cs)) = &bias_port.sites[0].leaves[0].kind else {
        panic!("expected ChildSite leaf");
    };
    assert_eq!(cs.instance, "wrap_sub");
    assert_eq!(cs.child_port, "bias");
    assert_eq!(cs.contact, "w_row.wrap_sub.bias");

    let vss_port = authored
        .ports
        .iter()
        .find(|p| p.name == "vss")
        .expect("vss");
    assert_eq!(vss_port.sites.len(), 1);
    let Some(authored_access_leaf::Kind::ChildSite(vss_cs)) = &vss_port.sites[0].leaves[0].kind
    else {
        panic!("expected ChildSite leaf for vss");
    };
    assert_eq!(vss_cs.contact, "w_row.wrap_sub.vss.main");

    // 3. If the placed private subcell drops `whole_forward` on `vdd`, expansion rejects it
    //    naming `wrap_sub` and `w_row`.
    let broken_rows = build_rows(false);
    let errs = crate::expand_freeing(&variant, &broken_rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect_err("missing whole_forward on placed private subcell must fail expansion");
    let joined = errs.join("\n");
    assert!(
        joined.contains("wrap_sub") && joined.contains("breaks the whole-forward chain"),
        "{joined}"
    );
}

#[test]
fn between_joins_on_a_diode_strap_takes_the_path_from_a_contact_to_a_gate_strap() {
    use expansion_rust_proto::ledare::stick::authored_access_leaf;
    use physical_interface_rust_proto::ledare::Axis;

    let diagram = |pattern: &str, access: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("outn"), {access}),
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(vdd_r, load),
                right_end(vdd_r, load),
                p_bias := column(net("bias"), layer = "m3", to = ["top", "bottom"]),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_mid := column(net("mid"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), layer = "m3", to = ["top", "bottom"]),
                p_vss := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                vdd_r := rail(net("vdd"), contacts(load)),
                load := row("{pattern}", sd = "up"),
            ],
            straps = [
                diode := strap(net("outn"), contacts(load), gate(load)),
            ],
        ),
    ],
)
"#
        )
    };
    // The port's pieces and their axis, with the rest of what is drawn.
    let drawn = |fingers: i32, pattern: &str, access: &str| {
        expanded_with_circuit(&diagram(pattern, access), |package| {
            set_mos_fingers(package, "M3", fingers);
        })
        .map(|(mut expanded, _)| {
            let authored = expanded.authored_interface.as_option().expect("authored");
            let port = authored.ports.iter().find(|p| p.name == "outn").unwrap();
            let Some(authored_access_leaf::Kind::Segments(segments)) =
                &port.sites[0].leaves[0].kind
            else {
                panic!("expected segments: {port:?}");
            };
            let (pieces, axis) = (
                segments.segments.clone(),
                segments.straight_orientation.as_known().unwrap(),
            );
            let graph = expanded.graph.as_option_mut().expect("graph");
            graph.exports.retain(|e| e.net != "outn");
            (pieces, axis, graph.clone())
        })
        .map_err(|found| {
            let said: Vec<String> = found.into_iter().map(|d| d.message).collect();
            said.join("\n")
        })
    };

    // A contact that faces the gate strap drops straight to it.
    let (whole, _, graph) = drawn(2, "M3", "diode").unwrap();
    let (pieces, axis, selected) =
        drawn(2, "M3", "between_joins(diode, gate(load), contacts(load))").unwrap();
    assert_eq!(pieces, whole);
    assert_eq!(axis, Axis::AXIS_VERTICAL);
    assert_eq!(selected, graph, "a selection changes nothing drawn");

    // One that faces none drops to its joint, and the bus runs on from there.
    let (whole, _, graph) = drawn(2, "M3 M4", "diode").unwrap();
    let (mut pieces, axis, selected) = drawn(
        2,
        "M3 M4",
        "between_joins(diode, contacts(load), gate(load))",
    )
    .unwrap();
    assert_eq!(pieces.len(), 2, "{pieces:?}");
    assert_eq!(axis, Axis::AXIS_UNSPECIFIED);
    let mut whole_sorted = whole;
    whole_sorted.sort();
    pieces.sort();
    assert_eq!(pieces, whole_sorted);
    assert_eq!(selected, graph, "a selection changes nothing drawn");

    // A mirrored row's half names its own contact and gate strap.
    let (whole, _, graph) = drawn(4, "M3 | M3", "diode").unwrap();
    for half in ["left", "right"] {
        let access = format!("between_joins(diode, contacts({half}(load)), gate({half}(load)))");
        let (pieces, axis, selected) = drawn(4, "M3 | M3", &access).unwrap();
        assert_eq!(pieces.len(), 2, "{half}: {pieces:?}");
        assert!(
            pieces.iter().all(|p| whole.contains(p)),
            "{half}: {pieces:?} of {whole:?}"
        );
        assert_eq!(axis, Axis::AXIS_UNSPECIFIED, "{half}");
        assert_eq!(selected, graph, "{half}: a selection changes nothing drawn");
    }

    // A contact that the strap doesn't join has no path on it.
    let half = diagram(
        "M3 | M3",
        "between_joins(diode, contacts(right(load)), gate(left(load)))",
    )
    .replace(
        "contacts(load), gate(load)),",
        "contacts(left(load)), gate(left(load))),",
    );
    let errs: Vec<String> =
        expanded_with_circuit(&half, |package| set_mos_fingers(package, "M3", 4))
            .expect_err("the right half's contact is not on the strap")
            .into_iter()
            .map(|d| d.message)
            .collect();
    assert!(
        errs.iter()
            .any(|e| e.contains("`between_joins` on `diode` matched no path between")),
        "{errs:?}"
    );

    // Two contacts of a row without halves leave two paths.
    let errs = drawn(4, "M3", "between_joins(diode, contacts(load), gate(load))").unwrap_err();
    assert!(
        errs.contains("`between_joins` on `diode` is ambiguous across 2 competing subruns"),
        "{errs}"
    );
}
