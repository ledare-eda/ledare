// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of columns that land in another frame than their own: the orders,
//! gaps, shields and clears that they keep, and the authored vertical
//! relations that release them.

use crate::tests::fixtures::{schema, schematic, unset};
use crate::*;

#[test]
fn a_column_whose_landings_are_all_in_other_frames_keeps_its_orders() {
    // A drop column in the middle frame whose landings are all in the
    // left and right frames, and a single-`to` column whose only landing is
    // in another frame, both get full-frame spans in their own frame so
    // `Bound::Columns` and `Bound::End` are emitted (and `unordered` still
    // releases named bands alone). Two foreign-only columns landing only in
    // the same single foreign frame compare by their spans in that frame:
    // disjoint heights emit no `Bound::Columns` between them, while
    // overlapping heights do.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t0 := track(wire(net(\"x\"), drop_l := via(drop), to = \"left\")),
                r0 := rail(net(\"vss\"), pin_m4),
            ],
        ),
        frame(
            columns = [
                pin_m4 := column(net(\"vss\"), layer = \"m4\", to = \"bottom\"),
                drop := column(net(\"x\")),
                nbr := column(net(\"y\")),
                left_end(r1, r2),
                own_m4 := column(net(\"vss\"), layer = \"m4\"),
                right_end(r1, r2),
                f_top := column(net(\"a\")),
                f_bot := column(net(\"b\"), unordered = [r2]),
                f_span := column(net(\"c\")),
            ],
            rows = [
                t1 := track(wire(net(\"y\"), nbr, to = \"right\")),
                r1 := rail(net(\"vss\"), own_m4),
                r2 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(r3),
                right_end(r3),
            ],
            rows = [
                t_a := track(wire(net(\"a\"), f_top, to = \"right\"), wire(net(\"c\"), f_span, to = \"right\")),
                r3 := rail(net(\"vss\")),
                t_b := track(
                    wire(net(\"b\"), f_bot, to = \"right\"),
                    wire(net(\"c\"), f_span, to = \"right\"),
                    wire(net(\"x\"), drop_r := via(drop), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(drop_l, drop_r),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let id = |label: &str| {
        let at = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some(label))
            .unwrap_or_else(|| panic!("{label}"));
        variant::Id(at as u32)
    };
    use variant::{Against, Bound};
    let has_cols = |l: &str, r: &str, layer: &str| {
        variant.bound.iter().any(|b| {
            matches!(
                b,
                Bound::Columns { left, right, layers }
                    if *left == id(l) && *right == id(r) && layers.iter().any(|x| x == layer)
            )
        })
    };
    let has_end = |c: &str, band: &str, want: Against| {
        variant.bound.iter().any(|b| {
            matches!(
                b,
                Bound::End { column, band: bb, against }
                    if *column == id(c) && *bb == id(band) && *against == want
            )
        })
    };
    // Foreign-only multi-frame `drop` binds against `nbr` on m3 and against
    // its frame's bands `r1`, `r2` on the left.
    assert!(has_cols("drop", "nbr", "m3"));
    assert!(has_end("drop", "r1", Against::Left));
    assert!(has_end("drop", "r2", Against::Left));
    // Single-`to` foreign-only `pin_m4` binds against `own_m4` on m4 and
    // against `r1`, `r2` on the left.
    assert!(has_cols("pin_m4", "own_m4", "m4"));
    assert!(has_end("pin_m4", "r1", Against::Left));
    assert!(has_end("pin_m4", "r2", Against::Left));
    // `f_top` and `f_bot` land only in frame 2 at disjoint heights (`t_a`
    // vs `t_b`), so no `Bound::Columns` forces them apart, while both bind
    // against `f_span` (which spans `t_a..t_b` in frame 2) and against
    // `nbr` (own-frame). `f_bot`'s `unordered = [r2]` releases `r2` alone.
    assert!(!has_cols("f_top", "f_bot", "m3"));
    assert!(has_cols("f_top", "f_span", "m3"));
    assert!(has_cols("f_bot", "f_span", "m3"));
    assert!(has_cols("nbr", "f_top", "m3"));
    assert!(has_end("f_top", "r1", Against::Right));
    assert!(has_end("f_top", "r2", Against::Right));
    assert!(has_end("f_bot", "r1", Against::Right));
    assert!(!has_end("f_bot", "r2", Against::Right));
}

#[test]
fn foreign_only_column_keeps_max_centre_distance_and_shield_sound() {
    // A foreign-only column's synthetic full-frame span must not cause false
    // `max_centre_distance` refusals against an own-frame column (their runs are in
    // unrelated frames and may not overlap in y) and must not falsely credit
    // a foreign-only `vss` column as shielding an own-frame signal column,
    // while two overlapping columns in one shared foreign frame still fail an
    // impossible `max_centre_distance`.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(r0),
                right_end(r0),
            ],
            rows = [
                t0 := track(wire(net(\"x\"), drop_l := via(drop), to = \"left\")),
                r0 := rail(net(\"vss\"), sh_l),
            ],
        ),
        frame(
            columns = [
                drop := column(net(\"x\")),
                sh_l := column(net(\"vss\")),
                sig := column(net(\"y\")),
                sh_r := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
                left_end(r1),
                right_end(r1),
                f_a := column(net(\"a\")),
                f_b := column(net(\"b\")),
            ],
            rows = [
                t1_top := track(wire(net(\"y\"), sig, to = \"right\")),
                r1 := rail(net(\"vss\"), sh_r),
                t1_bot := track(wire(net(\"y\"), sig, to = \"right\")),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                t_a := track(
                    wire(net(\"a\"), f_a, to = \"right\"),
                    wire(net(\"b\"), f_b, to = \"right\"),
                ),
                r2 := rail(net(\"vss\")),
                t_b := track(
                    wire(net(\"a\"), f_a, to = \"right\"),
                    wire(net(\"b\"), f_b, to = \"right\"),
                    wire(net(\"x\"), drop_r := via(drop), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(drop_l, drop_r),
        max_centre_distance(drop, sig, 0),
        max_centre_distance(f_a, f_b, 0),
        shield(net(\"y\"), by = net(\"vss\")),
    ],
)
";
    let document = read(text, &schema()).unwrap();
    let facts = Facts {
        module: schematic(&["a", "b", "x", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            min_widths: [("m3".to_string(), 280)].into(),
            min_spaces: [("m3".to_string(), 280)].into(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let pdk = Pdk::new("gf180mcuD");
    let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
    let switches = switches(&document, &unset(), pdk);
    let err = resolve(&document, &switches, &values, &facts).unwrap_err();
    let messages: Vec<&str> = err.iter().map(|d| d.message.as_str()).collect();
    // `max_centre_distance(drop, sig, 0)` must NOT be falsely refused.
    assert!(
        !messages.iter().any(|m| m.contains("max_centre_distance")
            && m.contains("`drop`")
            && m.contains("`sig`")),
        "unexpected false max_centre_distance refusal for drop vs sig: {messages:?}"
    );
    // `max_centre_distance(f_a, f_b, 0)` MUST be refused (overlapping runs in shared foreign frame 2).
    assert!(
        messages.iter().any(|m| m.contains("`f_a`")
            && m.contains("`f_b`")
            && m.contains("max_centre_distance")),
        "expected max_centre_distance refusal for f_a vs f_b, got {messages:?}"
    );
    // Foreign-only `sh_l` must NOT falsely satisfy `shield(net("y"), by = net("vss"))`
    // on `sig`'s left (leaving foreign-only aggressor `drop` caught on the
    // left), while own-frame `sh_r` satisfies `sig`'s right.
    assert!(
        messages.iter().any(|m| m.contains("doesn't shield `sig`")
            && m.contains("left")
            && m.contains("`drop`")),
        "expected shield refusal on sig's left catching drop past foreign-only sh_l, got {messages:?}"
    );
    assert!(
        !messages
            .iter()
            .any(|m| m.contains("doesn't shield `sig`") && m.contains("right")),
        "unexpected shield refusal on sig's right (sh_r spans frame 1): {messages:?}"
    );
}

#[test]
fn foreign_column_respects_authored_vertical_separation() {
    // Review P1 (`disjoint-probe`, `disjoint-reverse`): when authored `top_to_bottom`
    // statements and horizontal wire run membership prove a foreign-only
    // column vertically disjoint from an own-frame column or band, the
    // conservative full-frame fallback yields so no false `Bound::Columns`,
    // `Bound::End`, or `keep_clear` refusal is emitted and an explicit reversed
    // `left_to_right` is accepted. Unresolved heights and ineffective `top_to_bottom`
    // layers keep the conservative fallback.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "vss"]),
        devices: [(
            "M1".to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: [("d", "x"), ("g", "c"), ("s", "vss"), ("b", "vss")]
                    .map(|(t, n)| (t.to_string(), n.to_string()))
                    .into(),
            },
        )]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |extra_stmts: &str, foreign_inside: bool, label_vias: (bool, bool, bool)| {
        let cols = if foreign_inside {
            "                left_end(band_above, band_below),\n\
             \x20               foreign_probe := column(net(\"b\")),\n\
             \x20               local_probe := column(net(\"a\")),\n\
             \x20               aux_col := column(net(\"a\")),\n\
             \x20               right_end(band_above, band_below),"
        } else {
            "                foreign_probe := column(net(\"b\")),\n\
             \x20               local_probe := column(net(\"a\")),\n\
             \x20               aux_col := column(net(\"a\")),\n\
             \x20               left_end(band_above, band_below),\n\
             \x20               right_end(band_above, band_below),"
        };
        let local_j = if label_vias.0 {
            "local_v := via(local_probe)"
        } else {
            "local_probe"
        };
        let aux_j = if label_vias.1 {
            "aux_v := via(aux_col)"
        } else {
            "aux_col"
        };
        let foreign_j = if label_vias.2 {
            "foreign_v := via(foreign_probe)"
        } else {
            "foreign_probe"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
{cols}
            ],
            rows = [
                band_above := row(\"M1\", sd = \"up\"),
                t_local := track(wire(net(\"a\"), {local_j}, {aux_j}, to = \"right\")),
                band_below := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                r2 := rail(net(\"vss\")),
                t_foreign := track(wire(net(\"b\"), {foreign_j}, to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
{extra_stmts}    ],
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };
    let check_bounds = |variant: &Variant| {
        let id = |label: &str| {
            let at = variant
                .things
                .iter()
                .position(|t| t.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label}"));
            variant::Id(at as u32)
        };
        let has_col = |l: &str, r: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    variant::Bound::Columns { left, right, .. }
                        if *left == id(l) && *right == id(r)
                )
            })
        };
        let has_end = |c: &str, band: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    variant::Bound::End { column, band: bb, .. }
                        if *column == id(c) && *bb == id(band)
                )
            })
        };
        (
            has_col("foreign_probe", "local_probe"),
            has_end("foreign_probe", "band_above"),
            has_end("foreign_probe", "band_below"),
        )
    };

    // 1. Direct `top_to_bottom(local_v, foreign_v, layers = ["m3"])`:
    //    - separates `foreign_probe` from `local_probe` and from `band_above`
    //      (which is strictly above `t_local` in frame 0),
    //    - leaves `band_below` unresolved (still bound),
    //    - accepts reversed `left_to_right(local_probe, foreign_probe, layers = ["m3"])`.
    let v = run(&build(
        "        top_to_bottom(local_v, foreign_v, layers = [\"m3\"]),\n\
         \x20       left_to_right(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (true, false, true),
    ))
    .expect("disjoint reversed left_to_right should pass");
    assert_eq!(check_bounds(&v), (false, false, true));

    // 2. `keep_clear(band_above)` does NOT refuse `foreign_probe` written between
    //    its ends when `top_to_bottom(local_v, foreign_v, layers = ["m3"])` proves
    //    `foreign_probe` strictly below `band_above`, and DOES refuse it when
    //    the `top_to_bottom` is omitted.
    assert!(
        run(&build(
            "        top_to_bottom(local_v, foreign_v, layers = [\"m3\"]),\n\
             \x20       keep_clear(band_above),\n",
            true,
            (true, false, true),
        ))
        .is_ok()
    );
    let errs = run(&build(
        "        keep_clear(band_above),\n",
        true,
        (false, false, false),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`foreign_probe`") && d.message.contains("clear")),
        "{errs:?}"
    );

    // 3. Horizontal wire run membership: `top_to_bottom(aux_v, foreign_v, layers = ["m3"])`
    //    separates `local_probe` (on the same wire run as `aux_v`) and
    //    `band_above` from `foreign_probe`.
    let v = run(&build(
        "        top_to_bottom(aux_v, foreign_v, layers = [\"m3\"]),\n\
         \x20       left_to_right(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (false, true, true),
    ))
    .expect("wire-run propagated disjoint reversed left_to_right should pass");
    assert_eq!(check_bounds(&v), (false, false, true));

    // 4. Unresolved control (no `top_to_bottom`): falls back conservatively — emits
    //    `Bound::Columns` and both `Bound::End`s, and refuses reversed `left_to_right`.
    let v = run(&build("", false, (false, false, false))).unwrap();
    assert_eq!(check_bounds(&v), (true, true, true));
    let errs = run(&build(
        "        left_to_right(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (false, false, false),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("against the written order")),
        "{errs:?}"
    );

    // 5. A `top_to_bottom` on `layers = ["m5"]` (neither m2-m3 via has m5)
    //    holds nothing, which refuses it, and leaves heights unresolved, so
    //    the conservative fallback holds and reversed `left_to_right` is
    //    refused too.
    let errs = run(&build(
        "        top_to_bottom(local_v, foreign_v, layers = [\"m5\"]),\n\
         \x20       left_to_right(local_probe, foreign_probe, layers = [\"m3\"]),\n",
        false,
        (true, false, true),
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("against the written order")),
        "{errs:?}"
    );
    assert!(
        errs.iter().any(|d| d
            .message
            .contains("nothing holds `local_v` and `foreign_v` in order")),
        "{errs:?}"
    );
}

#[test]
fn shield_evaluates_shared_foreign_frame_and_catches_in_between_metal() {
    // Review P2 (`shared-foreign-shield`): a foreign-only signal column whose
    // landings all lie in one neighbouring frame evaluates shield coverage in
    // that frame, accepting shields proven to span it there while still
    // catching any in-between aggressor whose height cannot be ruled out.
    let facts = Facts {
        module: schematic(&["a", "y", "vss"]),
        devices: Default::default(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |sh_l_decl: &str,
                 between_col: &str,
                 extra_f1_row: &str,
                 extra_f2_row: &str,
                 extra_stmt: &str,
                 label_sig1: bool| {
        let sig1_j = if label_sig1 {
            "sig_v1 := via(sig)"
        } else {
            "sig"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                {sh_l_decl}
{between_col}                sig := column(net(\"y\")),
                sh_r := column(net(\"vss\"), to = \"top\"),
            ],
            rows = [
{extra_f1_row}                r1 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
            ],
            rows = [
                t_sig1 := track(wire(net(\"y\"), {sig1_j}, to = \"right\")),
                t_sig2 := track(wire(net(\"y\"), sig, to = \"right\")),
                r2 := rail(net(\"vss\"), sh_l, sh_r),
{extra_f2_row}            ],
        ),
    ],
    align = \"top\",
    statements = [
{extra_stmt}        shield(net(\"y\"), by = net(\"vss\")),
    ],
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // 1. Clean shared-foreign-frame shielding passes.
    assert!(
        run(&build(
            "sh_l := column(net(\"vss\"), to = \"top\"),",
            "",
            "",
            "",
            "",
            false,
        ))
        .is_ok()
    );

    // 2. Left shield stopping short of `t_sig1` (no `to = "top"`) fails at
    //    `t_sig1` in frame 1 (not in frame 0).
    let errs = run(&build(
        "sh_l := column(net(\"vss\")),",
        "",
        "",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`t_sig1`")),
        "{errs:?}"
    );

    // 3. Unresolved own-frame same-layer aggressor written between `sh_l` and
    //    `sig` is caught on the left.
    let errs = run(&build(
        "sh_l := column(net(\"vss\"), to = \"top\"),",
        "                agg := column(net(\"a\")),\n",
        "                t_agg := track(wire(net(\"a\"), agg, to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`agg`")),
        "{errs:?}"
    );

    // 4. Same own-frame aggressor ruled out by `top_to_bottom(agg_v, sig_v1)` passes.
    assert!(
        run(&build(
            "sh_l := column(net(\"vss\"), to = \"top\"),",
            "                agg := column(net(\"a\")),\n",
            "                t_agg := track(wire(net(\"a\"), agg_v := via(agg), to = \"right\")),\n",
            "",
            "        top_to_bottom(agg_v, sig_v1),\n",
            true,
        ))
        .is_ok()
    );

    // 5. Unresolved own-frame neighbouring-metal (m4) aggressor (on an m4 wire
    //    so it has no m3 via) written between `sh_l` and `sig` is caught by
    //    `between`.
    let errs = run(&build(
        "sh_l := column(net(\"vss\"), to = \"top\"),",
        "                agg_m4 := column(net(\"a\"), layer = \"m4\"),\n",
        "                t_agg := track(wire(net(\"a\"), agg_m4, layer = \"m4\", to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`agg_m4`") && d.message.contains("neighbouring metal")),
        "{errs:?}"
    );

    // 6. Unresolved own-frame m5 via spanning m3 written between `sh_l` and
    //    `sig` is caught by `beside`'s via check.
    let errs = run(&build(
        "sh_l := column(net(\"vss\"), to = \"top\"),",
        "                agg_m5 := column(net(\"a\"), layer = \"m5\"),\n",
        "                t_agg := track(wire(net(\"a\"), agg_m5, to = \"right\")),\n",
        "",
        "",
        false,
    ))
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("`agg_m5`")),
        "{errs:?}"
    );

    // 7. Aggressor landing only in the shared foreign frame at a track strictly
    //    below `sig`'s span does not break shielding.
    assert!(
        run(&build(
            "sh_l := column(net(\"vss\"), to = \"top\"),",
            "                agg_low := column(net(\"a\")),\n",
            "",
            "                t_low := track(wire(net(\"a\"), agg_low, to = \"right\")),\n",
            "",
            false,
        ))
        .is_ok()
    );
}

#[test]
fn clear_refuses_foreign_column_between_tracks_in_cleared_interval() {
    // Re-review P2 (`clear-crossing-forced-x`, `clear-crossing-gap`,
    // `clear-upper-only`, `clear-lower-only`): `keep_clear` skips the horizontal
    // proof for a foreign-only column only when it is proven entirely above or
    // entirely below the whole cleared interval — never when two `top_to_bottom`
    // statements place it between two tracks inside the cleared region.
    let make_mos = |d: &str, g: &str| Device {
        kind: DeviceKind::Mosfet,
        terminals: [("d", d), ("g", g), ("s", "vss"), ("b", "vss")]
            .map(|(t, n)| (t.to_string(), n.to_string()))
            .into(),
    };
    let facts = Facts {
        module: schematic(&["d1", "g1", "d2", "g2", "agg", "vss"]),
        devices: [
            ("M1".to_string(), make_mos("d1", "g1")),
            ("M2".to_string(), make_mos("d2", "g2")),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4"].map(String::from).to_vec(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };

    // 1. Forced inside `upper..ground_l` between `t_high` and `t_low` by two
    //    `top_to_bottom` statements and flanking full-height ground columns -> refused.
    let forced_x = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                left_ground := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
                aggressor := column(net(\"agg\")),
                right_ground := column(net(\"vss\"), to = [\"top\", \"bottom\"]),
                right_end(upper, lower, ground_l),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_high := track(wire(net(\"vss\"), v_high := via(left_ground), right_ground)),
                t_low := track(wire(net(\"vss\"), v_low := via(left_ground), right_ground)),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                ground_r := rail(net(\"vss\")),
                t_aggressor := track(wire(net(\"agg\"), v_aggressor := via(aggressor), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(v_high, v_aggressor, v_low, layers = [\"m3\"]),
        left_to_right(left_ground, aggressor, right_ground, layers = [\"m3\"]),
        keep_clear(upper, through = ground_l),
    ],
)
";
    let errs = run(forced_x).unwrap_err();
    assert!(
        errs.iter()
            .any(|d| d.message.contains("`aggressor`") && d.message.contains("stands within")),
        "{errs:?}"
    );

    // 2. Unflanked `aggressor` sitting in the gap between `t_high` and `t_low`
    //    within `keep_clear(upper, through = ground_l)` -> refused as unproven outside ends.
    let crossing_gap = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                aggressor := column(net(\"agg\")),
                right_end(upper, lower, ground_l),
                marker := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_high := track(wire(net(\"vss\"), v_high := via(marker), to = \"right\")),
                t_low := track(wire(net(\"vss\"), v_low := via(marker), to = \"right\")),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                ground_r := rail(net(\"vss\")),
                t_aggressor := track(wire(net(\"agg\"), v_aggressor := via(aggressor), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(v_high, v_aggressor, v_low, layers = [\"m3\"]),
        keep_clear(upper, through = ground_l),
    ],
)
";
    let errs = run(crossing_gap).unwrap_err();
    assert!(
        errs.iter().any(
            |d| d.message.contains("`aggressor`") && d.message.contains("isn't proven outside")
        ),
        "{errs:?}"
    );

    // 3. Same `aggressor` proven strictly below `upper` passes `keep_clear(upper)`.
    let below_upper = crossing_gap.replace(
        "keep_clear(upper, through = ground_l),",
        "keep_clear(upper),",
    );
    assert!(run(&below_upper).is_ok());

    // 4. `aggressor` proven entirely above `upper` passes `keep_clear(upper, through = ground_l)`.
    let above_all = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground_l),
                aggressor := column(net(\"agg\")),
                right_end(upper, lower, ground_l),
                marker := column(net(\"vss\")),
            ],
            rows = [
                t_above := track(wire(net(\"vss\"), v_above := via(marker), to = \"right\")),
                upper := row(\"M1\", sd = \"up\"),
                lower := row(\"M2\", sd = \"up\"),
                ground_l := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [left_end(ground_r), right_end(ground_r)],
            rows = [
                t_aggressor := track(wire(net(\"agg\"), v_aggressor := via(aggressor), to = \"right\")),
                ground_r := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(v_aggressor, v_above, layers = [\"m3\"]),
        keep_clear(upper, through = ground_l),
    ],
)
";
    assert!(run(above_all).is_ok());
}

#[test]
fn mixed_frame_column_binds_ends_columns_clear_and_respects_vertical_separation() {
    // A mixed column declared in frame 0 (`mix_a` on m3, landing at top track
    // `t1` in frame 0 AND on `t_f` in frame 1) must NOT collapse its vertical
    // span to its own-frame landing alone:
    // 1. Without authored vertical separation, its foreign leg binds
    //    `Bound::End` against lower band `r2`, binds `Bound::Columns` against
    //    `mix_b` and `local_bot`, and is caught by `keep_clear` over `r2`.
    // 2. Adding `top_to_bottom(va_f, r2)` proves every station of `mix_a` strictly
    //    above `r2` and `t2`, releasing `Bound::End(mix_a, r2)`,
    //    `Bound::Columns(mix_a, local_bot)`, and `keep_clear` over `r2`, while
    //    keeping `Bound::End(mix_a, r1)` and `Bound::Columns(mix_a, mix_b)`.
    // 3. `shield` on a mixed signal column checks lines of its declaring frame
    //    that `reaches_line` cannot rule out.
    let facts = Facts {
        module: schematic(&["a", "b", "c", "x", "y", "vss"]),
        devices: [
            (
                "M1".to_string(),
                Device {
                    kind: DeviceKind::Mosfet,
                    terminals: [("d", "x"), ("g", "y"), ("s", "vss"), ("b", "vss")]
                        .map(|(t, n)| (t.to_string(), n.to_string()))
                        .into(),
                },
            ),
            (
                "M2".to_string(),
                Device {
                    kind: DeviceKind::Mosfet,
                    terminals: [("d", "x"), ("g", "y"), ("s", "vss"), ("b", "vss")]
                        .map(|(t, n)| (t.to_string(), n.to_string()))
                        .into(),
                },
            ),
        ]
        .into(),
        ports: [("vss".to_string(), Port { role: Role::Ground })].into(),
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers {
            layers: ["m1", "m2", "m3", "m4", "m5"].map(String::from).into(),
            metals: ["m1", "m2", "m3", "m4", "m5"].map(String::from).to_vec(),
            min_widths: [("m3".to_string(), 280)].into(),
            min_spaces: [("m3".to_string(), 280)].into(),
            ..Default::default()
        },
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: false,
    };
    let build = |under: &str, extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1, r2),
                right_end(r1, r2),
                sh_l := column(net(\"vss\"), layer = \"m3\", to = [\"top\", \"bottom\"]),
                mix_a := column(net(\"a\"), layer = \"m3\"),
                sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
                mix_b := column(net(\"b\"), layer = \"m3\"),
                local_bot := column(net(\"c\"), layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                t1 := track(wire(net(\"a\"), va_0 := via(mix_a), to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_sep := track(wire(net(\"vss\"), sh_l, sh_r, to = \"left\")),
                r2 := row(\"M2\", sd = \"down\"),
                t2 := track(
                    wire(net(\"b\"), vb_0 := via(mix_b), to = \"left\"),
                    wire(net(\"c\"), local_bot, to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(net(\"vss\")),
                t_f := track(
                    wire(net(\"a\"), va_f := via(mix_a), to = \"right\"),
                    wire(net(\"b\"), vb_f := via(mix_b), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(va_0, va_f{under}),
        top_to_bottom(vb_0, vb_f),
{extra_stmts}    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), pins = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
"
        )
    };
    let run = |src: &str| {
        let document = read(src, &schema()).unwrap();
        let pdk = Pdk::new("gf180mcuD");
        let values = evaluate(&document, &unset(), pdk.clone()).unwrap();
        let switches = switches(&document, &unset(), pdk);
        resolve(&document, &switches, &values, &facts)
    };
    use variant::{Against, Bound};
    let check_bounds = |variant: &Variant| {
        let id = |label: &str| {
            let at = variant
                .things
                .iter()
                .position(|t| t.label.as_deref() == Some(label))
                .unwrap_or_else(|| panic!("{label}"));
            variant::Id(at as u32)
        };
        let has_cols = |l: &str, r: &str, layer: &str| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    Bound::Columns { left, right, layers }
                        if *left == id(l) && *right == id(r) && layers.iter().any(|x| x == layer)
                )
            })
        };
        let has_end = |c: &str, band: &str, want: Against| {
            variant.bound.iter().any(|b| {
                matches!(
                    b,
                    Bound::End { column, band: bb, against }
                        if *column == id(c) && *bb == id(band) && *against == want
                )
            })
        };
        (
            has_end("mix_a", "r1", Against::Right),
            has_end("mix_a", "r2", Against::Right),
            has_cols("mix_a", "mix_b", "m3"),
            has_cols("mix_a", "local_bot", "m3"),
        )
    };

    // 1. Unresolved foreign leg: `mix_a` binds against both `r1` and `r2` and
    //    against both `mix_b` and `local_bot`.
    let unresolved = run(&build("", "")).unwrap();
    assert_eq!(check_bounds(&unresolved), (true, true, true, true));

    // 2. Separating `va_f` above `t_sep` proves `va_0, va_f < t_sep < r2 <
    //    vb_0 < vb_f`, releasing `r2`, `mix_b`, and `local_bot` while keeping
    //    `r1` (since `va_0 < r1` and `va_f` is only bounded above `t_sep`).
    let separated = run(&build(", t_sep", "")).unwrap();
    assert_eq!(check_bounds(&separated), (true, false, false, false));

    // 3. `keep_clear(r2)` when `mix_a` sits between `left_end(r2)` and `right_end(r2)`
    //    fails while `va_f` is unresolved (because `mix_a` may reach `r2`) and
    //    passes once `va_f` is proven above `t_sep`.
    let inside_r2 = |under: &str| {
        build(under, "        keep_clear(r2),\n")
            .replace(
                "left_end(r1, r2),\n                right_end(r1, r2),",
                "left_end(r1, r2),\n                right_end(r1),",
            )
            .replace(
                "sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),",
                "right_end(r2),\n                sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),",
            )
    };
    let clear_err = run(&inside_r2("")).unwrap_err();
    assert!(
        clear_err
            .iter()
            .any(|d| d.message.contains("`mix_a`") && d.message.contains("`keep_clear`")),
        "expected clear refusal on mixed column mix_a inside r2, got {clear_err:?}"
    );
    run(&inside_r2(", t_sep")).expect("mixed column proven above t_sep should clear r2");

    // 4. `shield(net("a"), by = net("vss"))`: `sh_r` covers only `t1..t_sep`, so `mix_a`
    //    is unshielded at `r2` when unresolved and shielded on all reachable
    //    lines once `va_f` is proven above `t_sep`.
    let shield_err = run(&build(
        "",
        "        shield(net(\"a\"), by = net(\"vss\")),\n",
    ))
    .unwrap_err();
    assert!(
        shield_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix_a`") && d.message.contains("`r2`")),
        "expected shield refusal on mix_a at lower line r2, got {shield_err:?}"
    );
    let shield_sep = run(&build(
        ", t_sep",
        "        shield(net(\"a\"), by = net(\"vss\")),\n",
    ));
    let sep_errs = shield_sep.err().unwrap_or_default();
    assert!(
        !sep_errs.iter().any(|d| d.message.contains("`mix_a`")),
        "expected mix_a to be shielded once above t_sep, got {sep_errs:?}"
    );

    // 5. `shield` must not credit shield candidates proven vertically disjoint
    //    from the signal column: mixed M3 signal `mix` extends downward from
    //    `t_mid` while grounded M3 shields `sh_l`/`sh_r` extend upward from
    //    `t_mid`. Without an order, both shields bind horizontally and pass;
    //    with `top_to_bottom(sh_l, mix)` and `top_to_bottom(sh_r, mix)` on M3, neither is
    //    bound against `mix` and `shield` must refuse both sides. Likewise a
    //    grounded M4 column's via at `t_mid` spanning M3 must not be credited
    //    when proven disjoint from `mix` by an order.
    let disjoint_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
                mix := column(net(\"a\"), layer = \"m3\"),
                sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(net(\"vss\"), sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(net(\"vss\"), sh_l, sh_r, to = \"left\"),
                    wire(net(\"a\"), vm_0 := via(mix), to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(net(\"vss\")),
                t_f := track(wire(net(\"a\"), vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(vm_0, vm_f),
        shield(net(\"a\"), by = net(\"vss\")),
{extra_stmts}    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), pins = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_shield("")).expect("bound shields at t_mid should shield mix");
    let disjoint_err = run(&disjoint_shield(
        "        top_to_bottom(sh_l, mix, layers = [\"m3\"]),\n        top_to_bottom(sh_r, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left"))
            && disjoint_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("right")),
        "shields proven vertically disjoint by `top_to_bottom` must not be credited, got {disjoint_err:?}"
    );
    let disjoint_via_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(net(\"vss\"), layer = \"m4\", to = \"top\"),
                mix := column(net(\"a\"), layer = \"m3\"),
                sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(net(\"vss\"), sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(net(\"vss\"), v_shl := via(sh_l), sh_r, to = \"left\"),
                    wire(net(\"a\"), vm_0 := via(mix), to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(net(\"vss\")),
                t_f := track(wire(net(\"a\"), vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(vm_0, vm_f),
        shield(net(\"a\"), by = net(\"vss\")),
{extra_stmts}    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), pins = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_via_shield("").replace("v_shl := via(sh_l)", "sh_l"))
        .expect("bound shield via spanning M3 at t_mid should shield mix");
    let disjoint_via_err = run(&disjoint_via_shield(
        "        top_to_bottom(v_shl, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_via_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left")),
        "shield via proven vertically disjoint by `top_to_bottom` must not be credited, \
         got {disjoint_via_err:?}"
    );

    // 6. A shield wire on the signal's layer (`layer = "m3"`) whose endpoint
    //    column is proven vertically disjoint from `mix` must not bypass the
    //    horizontal binding check.
    let disjoint_wire_shield = |extra_stmts: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
                mix := column(net(\"a\"), layer = \"m3\"),
                sh_r := column(net(\"vss\"), layer = \"m3\", to = \"top\"),
            ],
            rows = [
                t_top := track(wire(net(\"vss\"), sh_l, sh_r, to = \"left\")),
                r1 := row(\"M1\", sd = \"up\"),
                t_mid := track(
                    wire(net(\"vss\"), sh_l, to = \"left\", layer = \"m3\"),
                    wire(net(\"a\"), vm_0 := via(mix), to = \"left\"),
                    wire(net(\"vss\"), sh_r, to = \"right\", layer = \"m3\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(net(\"vss\")),
                t_f := track(wire(net(\"a\"), vm_f := via(mix), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(vm_0, vm_f),
        shield(net(\"a\"), by = net(\"vss\")),
{extra_stmts}    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), pins = {{\"l\": sh_l, \"r\": sh_r}}),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
"
        )
    };
    run(&disjoint_wire_shield("")).expect("bound M3 shield wires at t_mid should shield mix");
    let disjoint_wire_err = run(&disjoint_wire_shield(
        "        top_to_bottom(sh_l, mix, layers = [\"m3\"]),\n        top_to_bottom(sh_r, mix, layers = [\"m3\"]),\n",
    ))
    .unwrap_err();
    assert!(
        disjoint_wire_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("left"))
            && disjoint_wire_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `mix`") && d.message.contains("right")),
        "shield wires whose endpoint columns are proven vertically disjoint must not be credited, \
         got {disjoint_wire_err:?}"
    );

    // 7. A foreign-only M3 signal (`sig`) next to a mixed M4 ground column
    //    (`sh_l`) that lands on an own-frame M4 track and on both foreign M2
    //    signal tracks has no M3 `Bound::Columns` edge (since foreign via pads
    //    are not projected in `foreign_metal_extents`), so `shield` must not
    //    credit `sh_l`'s unbound foreign M3 vias.
    let unbound_foreign_via_shield = "layout(
    frames = [
        frame(
            columns = [
                left_end(r1),
                right_end(r1),
                sh_l := column(net(\"vss\"), layer = \"m4\"),
                sig := column(net(\"a\"), layer = \"m3\"),
                sh_r := column(net(\"vss\"), layer = \"m3\"),
            ],
            rows = [
                t_own := track(wire(net(\"vss\"), sh_l, to = \"left\", layer = \"m4\")),
                r1 := row(\"M1\", sd = \"up\"),
            ],
        ),
        frame(
            columns = [
                left_end(rf),
                right_end(rf),
            ],
            rows = [
                rf := rail(net(\"vss\")),
                t_f1 := track(
                    wire(net(\"vss\"), sh_l, to = \"left\"),
                    wire(net(\"a\"), sig, to = \"right\"),
                    wire(net(\"vss\"), sh_r, to = \"right\"),
                ),
                t_f2 := track(
                    wire(net(\"vss\"), sh_l, to = \"left\"),
                    wire(net(\"a\"), sig, to = \"right\"),
                    wire(net(\"vss\"), sh_r, to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        shield(net(\"a\"), by = net(\"vss\")),
    ],
    interface = interface(
        exports = [
            expose(port(\"vss\"), pins = {\"l\": sh_l, \"r\": sh_r}),
        ],
        requires_from_parent = [
            connect(port(\"vss\"), all_pins = True),
        ],
    ),
)
";
    let unbound_via_err = run(unbound_foreign_via_shield).unwrap_err();
    assert!(
        unbound_via_err
            .iter()
            .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("left"))
            && !unbound_via_err
                .iter()
                .any(|d| d.message.contains("doesn't shield `sig`") && d.message.contains("right")),
        "unbound foreign M3 via of mixed M4 column must not receive shield credit while bound \
         foreign-only M3 right shield passes, got {unbound_via_err:?}"
    );
}
