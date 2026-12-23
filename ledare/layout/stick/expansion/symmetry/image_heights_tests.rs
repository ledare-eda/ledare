// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the refusal of image rows of unequal heights.

use crate::expand::fixtures::{closed, expanded_with_circuit, set_mos_finger_width};

#[test]
fn mirror_y_refuses_unequal_image_rows_between_paired_bands() {
    let text = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    // Unequal interior rows: ME (1000 nm) vs MF (2000 nm) refused at mirror_y.
    let diags = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("this mirror_y holds image gaps between its bands equal"),
        "{msg}"
    );
    assert!(
        msg.contains("`vdd_p`/`vdd_n`") || msg.contains("`outer_p`/`outer_n`"),
        "{msg}"
    );
    assert!(msg.contains("`ax`"), "{msg}");
    assert!(
        msg.contains("`mid_p` (") && msg.contains("and `mid_n` ("),
        "{msg}"
    );
    let span_text = &text[diags[0].range.start as usize..diags[0].range.end as usize];
    assert!(span_text.starts_with("mirror_y("), "{span_text:?}");

    // Matching their widths fixes the height mismatch and expands cleanly.
    let (ok, _) = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 2000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("equal-height image rows expand");
    closed(&ok);

    // Small height mismatch (280 nm < raw 320 nm rail height, > shrunk m1 pin
    // window slack) is still caught early thanks to native pin pad shrinking.
    let small = expanded_with_circuit(text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 1280);
    })
    .unwrap_err();
    assert_eq!(small.len(), 1, "{small:?}");
    assert!(small[0].message.contains("`mid_p` ("), "{small:?}");
    assert!(small[0].message.contains("`mid_n` ("), "{small:?}");
}

#[test]
fn mirror_y_reports_multiple_unequal_image_rows_and_even_bands_and_half_turn() {
    // 1. Two unequal image row pairs in the same conflicting span (a transistor
    //    row pair and a rail pair of different widths) are both named together.
    let two_unequal = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                bar_p := rail(net("vss"), width = 500),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                bar_n := rail(net("vss"), width = 1100),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(two_unequal, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    assert!(
        msg.contains("`bar_p` (") && msg.contains("`bar_n` ("),
        "{msg}"
    );
    assert!(
        msg.find("`mid_p`").unwrap() < msg.find("`bar_p`").unwrap(),
        "outer unequal pair should appear before inner: {msg}"
    );

    // 2. Even number of bands (no middle rail, axis track between xv_p and xv_n).
    let even_bands = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, xv_p, xv_n, inner_n, mid_n, outer_n, vdd_n),
                tail_c := column(net("tail")),
                right_end(vdd_p, outer_p, mid_p, inner_p, xv_p, xv_n, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                xv_p := rail(net("vss"), contacts(inner_p)),
                t_axis := track(wire(net("tail"), tail_c, to = "right")),
                xv_n := rail(net("vss"), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}, about = t_axis),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(even_bands, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(msg.contains("`xv_p`/`xv_n`"), "{msg}");
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );

    // 3. `half_turn` derives the same equal gaps and reports at `half_turn`.
    let half_turn_text = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, inner_p, ax, inner_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0 | M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0 | M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                half_turn(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(half_turn_text, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
        let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
            pkg.modules[0].body.as_mut()
        else {
            panic!("netlist");
        };
        let m0 = netlist.devices.iter_mut().find(|d| d.name == "M0").unwrap();
        let Some(circuit_rust_proto::ledare::device::Kind::Mosfet(mos)) = m0.kind.as_mut() else {
            panic!("mosfet");
        };
        mos.fingers = 4;
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("this half_turn holds image gaps between its bands equal"),
        "{msg}"
    );
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    let span_text = &half_turn_text[diags[0].range.start as usize..diags[0].range.end as usize];
    assert!(span_text.starts_with("half_turn("), "{span_text:?}");

    // 4. Minimal conflicting span: when `bar_p`/`bar_n` differs slightly
    //    between `outer` and `mid_rail` (within pin-window slack, so `outer`
    //    and `mid_rail` agree) while `mid_p`/`mid_n` differs by 1000 nm
    //    between `mid_rail` and `ax`, only the minimal conflicting span
    //    (`mid_rail_p`/`mid_rail_n` vs `ax`) is reported and only
    //    `mid_p`/`mid_n` is blamed.
    let minimal_span = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, bar_p, mrail_p, mid_p, inner_p, ax, inner_n, mid_n, mrail_n, bar_n, outer_n, vdd_n),
                vss_c := column(net("vss")),
                right_end(vdd_p, outer_p, bar_p, mrail_p, mid_p, inner_p, ax, inner_n, mid_n, mrail_n, bar_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                bar_p := rail(net("vss"), width = 400),
                mrail_p := rail(net("vss"), vss_c),
                mid_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                mid_n := row("MF", sd = "down"),
                mrail_n := rail(net("vss"), vss_c),
                bar_n := rail(net("vss"), width = 420),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(minimal_span, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`mrail_p`/`mrail_n`") && msg.contains("`ax`"),
        "{msg}"
    );
    assert!(
        msg.contains("`mid_p` (") && msg.contains("`mid_n` ("),
        "{msg}"
    );
    assert!(
        !msg.contains("`bar_p`"),
        "subsumed outer mismatch must not be blamed: {msg}"
    );
}

#[test]
fn mirror_y_image_height_check_has_no_false_positives() {
    // 1. Two-band `within` has only one gap (no `Alike`), so unequal heights
    //    are not refused by the equal-gap height check.
    let two_bands = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(gnd, mid_p, mid_n),
                b_c := column(net("bias")),
                right_end(gnd, mid_p, mid_n),
            ],
            rows = [
                gnd := rail(net("vss")),
                mid_p := row("ME", sd = "up"),
                t_up := track(wire(net("bias"), in_order(gate(mid_p), b_c))),
                t_dn := track(wire(net("bias"), in_order(gate(mid_n), b_c))),
                mid_n := row("MF", sd = "down"),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}, within = [mid_p, mid_n]),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(two_bands, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("two-band mirror_y has no Alike gaps");
    closed(&ok);

    // 2. Unequal interior rows with only one constrained band pair (outer
    //    vdd rails paired, no inner native-pin pair) leave the axis height
    //    uncontradicted and expand cleanly.
    let single_constrained = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, ax, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, ax, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("ME", sd = "up"),
                ax := rail(net("vss")),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(single_constrained, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("single constrained band pair has no height contradiction");
    closed(&ok);

    // 3. Outermost image rows whose outer heights differ while their facing
    //    inner edges (gates) and the middle axis rail mirror cleanly.
    let outermost_unequal = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                b_c := column(net("bias")),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                outer_p := row("ME", sd = "up"),
                t_up := track(wire(net("bias"), in_order(gate(outer_p), b_c))),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                t_dn := track(wire(net("bias"), in_order(gate(outer_n), b_c))),
                outer_n := row("MF", sd = "down"),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(outermost_unequal, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .expect("outermost rows with differing outer heights still mirror on facing edges");
    closed(&ok);

    // 3b. When outermost unequal rows DO fix `about` through their outer S/D
    //     straps (which stretch to each row's full height), directional
    //     endpoint attribution catches the mismatch and blames `outer_p`/`outer_n`.
    let outermost_sd_about = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                o_c := column(net("outp")),
                n_c := column(net("outn")),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                t_up := track(wire(net("outp"), in_order(contacts(outer_p), o_c))),
                outer_p := row("ME", sd = "up"),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                outer_n := row("MF", sd = "down"),
                t_dn := track(wire(net("outn"), in_order(contacts(outer_n), n_c))),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}, columns = {o_c: n_c}),
            ],
        ),
    ],
)
"#;
    let diags = expanded_with_circuit(outermost_sd_about, |pkg| {
        set_mos_finger_width(pkg, "ME", 1000);
        set_mos_finger_width(pkg, "MF", 2000);
    })
    .unwrap_err();
    assert_eq!(diags.len(), 1, "{diags:?}");
    let msg = &diags[0].message;
    assert!(
        msg.contains("`outer_p`/`outer_n`") && msg.contains("`ax`"),
        "{msg}"
    );
    assert!(
        msg.contains("`outer_p` (") && msg.contains("`outer_n` ("),
        "{msg}"
    );

    // 4. Equal-height rows with mismatched `sd` orientation are not falsely
    //    blamed on unequal image row heights.
    let equal_heights_same_sd = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(outer_p, inner_p, ax, inner_n, outer_n),
                b_c := column(net("bias")),
                right_end(outer_p, inner_p, ax, inner_n, outer_n),
            ],
            rows = [
                outer_p := row("ME", sd = "up"),
                t_up := track(wire(net("bias"), in_order(gate(outer_p), b_c))),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                t_dn := track(wire(net("bias"), in_order(gate(outer_n), b_c))),
                outer_n := row("MF", sd = "up"),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let res = expanded_with_circuit(equal_heights_same_sd, |pkg| {
        set_mos_finger_width(pkg, "ME", 2000);
        set_mos_finger_width(pkg, "MF", 2000);
    });
    if let Err(diags) = res {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "equal-height rows must not be blamed for differing heights: {}",
                d.message
            );
        }
    }

    // 5. `head_cuts = "one"` on a row inside the span re-places that row in
    //    `draw/lowering.rs`, where its shrunk gate head can cancel an initial
    //    imbalance (M9 with `head_cuts = "one"` drops by 470 nm, canceling
    //    bar_p=710 vs bar_n=500 and M9 vs MF); expansion must not refuse it.
    let head_cuts_cancels = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "up"),
                mid_p := row("M9", sd = "up"),
                take_bias := track(wire(net("bias"), gate(mid_p, head_cuts = "one"))),
                bar_p := rail(net("vss"), width = 710),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                bar_n := rail(net("vss"), width = 500),
                mid_n := row("MF", sd = "down"),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {net("outp"): net("outn")}),
            ],
        ),
    ],
)
"#;
    let (ok, _) = expanded_with_circuit(head_cuts_cancels, |_| {})
        .expect("head_cuts re-places mid_p in draw/lowering so span must be skipped");
    closed(&ok);

    // 6. Canceling interior height differences (mid: +600 nm, bar: -600 nm)
    //    expand cleanly when orientations match, and are not falsely blamed
    //    when an orientation mismatch (`outer_p` `sd = "down"`) breaks
    //    symmetry.
    let canceling_rails = |outer_p_sd: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
                right_end(vdd_p, outer_p, mid_p, bar_p, inner_p, ax, inner_n, bar_n, mid_n, outer_n, vdd_n),
            ],
            rows = [
                vdd_p := rail(net("vdd"), contacts(outer_p)),
                outer_p := row("M4", sd = "{outer_p_sd}"),
                mid_p := rail(net("vss"), width = 1100),
                bar_p := rail(net("vss"), width = 500),
                inner_p := row("M0", sd = "down"),
                ax := rail(net("vss"), contacts(inner_p), contacts(inner_n)),
                inner_n := row("M0", sd = "up"),
                bar_n := rail(net("vss"), width = 1100),
                mid_n := rail(net("vss"), width = 500),
                outer_n := row("M3", sd = "down"),
                vdd_n := rail(net("vdd"), contacts(outer_n)),
            ],
            symmetry = [
                mirror_y(nets = {{net("outp"): net("outn")}}),
            ],
        ),
    ],
)
"#
        )
    };
    let (ok, _) = expanded_with_circuit(&canceling_rails("up"), |_| {})
        .expect("canceling interior heights expand cleanly");
    closed(&ok);
    let flipped = expanded_with_circuit(&canceling_rails("down"), |_| {});
    if let Err(diags) = flipped {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "canceling interior heights must not be blamed for an orientation mismatch: {}",
                d.message
            );
        }
    }
    // Same flipped orientation with M4 wider than M3 (1100 vs 1000 nm): making
    // outer_p taller moves its fixed mirror centre closer to ax rather than
    // causing the mismatch, so directional endpoint attribution must not blame
    // outer_p/outer_n either.
    let flipped_wider = expanded_with_circuit(&canceling_rails("down"), |pkg| {
        set_mos_finger_width(pkg, "M4", 1100);
    });
    if let Err(diags) = flipped_wider {
        for d in &diags {
            assert!(
                !d.message.contains("differ in height"),
                "an endpoint height difference that reduces an orientation mismatch must not be \
                 blamed: {}",
                d.message
            );
        }
    }
}
