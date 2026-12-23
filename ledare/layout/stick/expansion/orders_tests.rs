// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the orders that the text binds (orders.rs): between tracks, freed
//! ones among them, between a track and the bands beside it, and between
//! columns and bands of the same frame and of different ones.

use expansion_rust_proto::ledare::stick::Expanded;

use crate::expand::fixtures::{closed, expanded, expanded_freeing, layout, order_labels, stages};

/// A channel of three tracks, each with a wire on m2, between two rows.
fn three_tracks() -> String {
    layout(
        "pair, tail, ground",
        "                pair := row(\"M1 M2\", sd = \"down\"),
                t1 := track(wire(net(\"outn\"), contacts(pair))),
                t2 := track(wire(net(\"outp\"), contacts(pair))),
                t3 := track(wire(net(\"tail\"), contacts(pair), contacts(tail))),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
",
    )
}

#[test]
fn freeing_leaves_out_the_orders_between_freed_tracks_alone() {
    use crate::Free;
    let strict = expanded(&three_tracks()).unwrap();
    closed(&strict);
    let labels = order_labels(&strict);
    for pair in [
        "top_to_bottom(t1, t2)",
        "top_to_bottom(t1, t3)",
        "top_to_bottom(t2, t3)",
    ] {
        assert!(labels.contains(&pair.to_string()), "{pair} in {labels:?}");
    }
    assert!(strict.freed.as_option().is_none());
    let freed = expanded_freeing(
        &three_tracks(),
        |_| {},
        &Free::Tracks(["t1".to_string(), "t2".to_string()].into()),
    )
    .unwrap();
    closed(&freed);
    let kept = order_labels(&freed);
    assert!(
        !kept.contains(&"top_to_bottom(t1, t2)".to_string()),
        "{kept:?}"
    );
    assert!(
        kept.contains(&"top_to_bottom(t1, t3)".to_string()),
        "{kept:?}"
    );
    assert!(
        kept.contains(&"top_to_bottom(t2, t3)".to_string()),
        "{kept:?}"
    );
    // The tracks' orders against the bands stay.
    let bands: Vec<&String> = labels
        .iter()
        .filter(|l| l.contains("pair") || l.contains("tail,"))
        .collect();
    assert!(!bands.is_empty(), "{labels:?}");
    for band in &bands {
        assert!(kept.contains(band), "{band} in {kept:?}");
    }
    let record = freed.freed.as_option().unwrap();
    assert!(!record.all);
    assert_eq!(record.tracks, ["t1", "t2"]);
    let all = expanded_freeing(&three_tracks(), |_| {}, &Free::All).unwrap();
    let left = order_labels(&all);
    for pair in [
        "top_to_bottom(t1, t2)",
        "top_to_bottom(t1, t3)",
        "top_to_bottom(t2, t3)",
    ] {
        assert!(!left.contains(&pair.to_string()), "{pair} in {left:?}");
    }
    for band in &bands {
        assert!(left.contains(band), "{band} in {left:?}");
    }
    assert!(all.freed.as_option().unwrap().all);
    // A label of no track of the variant is refused.
    let unknown = expanded_freeing(
        &three_tracks(),
        |_| {},
        &Free::Tracks(["t9".to_string()].into()),
    )
    .unwrap_err();
    assert_eq!(
        unknown,
        ["`t9`, which the search frees, labels no track of this variant"]
    );
}

#[test]
fn a_track_of_a_row_of_cells_is_ordered_against_the_bands_beyond_it_alone() {
    // Its track lies over the row on m4, which every cell of it leaves
    // open: no order against the row's own bound there, but one against
    // the row above it and the rail below.
    let text = layout(
        "pair, stages, ground",
        "                pair := row(\"M1 M2\", sd = \"down\"),
                stages := cells(
                    \"X1 X2\",
                    above = [t := track(wire(net(\"mid\"), contacts(stages), layer = \"m4\"))],
                ),
                ground := rail(net(\"vss\")),
",
    );
    let found = expanded(&text).unwrap();
    closed(&found);
    let labels = order_labels(&found);
    assert_eq!(
        labels,
        ["top_to_bottom(pair, t)", "top_to_bottom(t, ground)"]
    );
    let graph = found.graph.as_option().unwrap();
    for order in &graph.orders {
        assert!(
            !order.items.contains(&"row.stages".to_string()),
            "{order:?}"
        );
    }
    // The track is the frame's, in its index, among the row's lines.
    assert_eq!(
        found.frames[0]
            .tracks
            .iter()
            .map(|t| t.label.as_str())
            .collect::<Vec<_>>(),
        ["t"]
    );
}

#[test]
fn a_track_of_a_row_of_cells_takes_no_order_against_its_own_row() {
    // A track of `vdd` on m2, which the stages fill, landed on their m1
    // rails by vias up, and one on m1 that continues their vss rails: none
    // ordered against the row's own bound, as a row's own track may
    // complete over its row, whose cells' fill gives way to it
    // (proposals/done/fill_under_parents.md, step 2).
    let found = expanded(&stages(
        "                    above = [t_vdd := track(wire(net(\"vdd\"), contacts(stages), layer = \"m2\", to = [\"left\"]))],
                    below = [t_vss := track(wire(net(\"vss\"), contacts(stages), layer = \"m1\", to = [\"right\"]))],
",
    ))
    .unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let own: Vec<(&str, &[String], &[String])> = graph
        .orders
        .iter()
        .filter(|o| o.items.contains(&"row.stages".to_string()))
        .map(|o| (o.label.as_str(), &o.items[..], &o.layers[..]))
        .collect();
    assert_eq!(own, []);
}

/// A frame of the row of cells `top`, X4 (its vss rail on m2), above the
/// row of cells `stages`, X1, with `track` in `stages`' `above`.
fn two_rows(track: &str) -> String {
    format!(
        "layout(
    frames = [
        frame(
            columns = [
                left_end(top, stages),
                right_end(top, stages),
            ],
            rows = [
                top := cell(part(\"X4\")),
                stages := cell(part(\"X1\"), above = [{track}]),
            ],
        ),
    ],
)
"
    )
}

#[test]
fn a_track_that_lands_on_the_row_above_on_its_layer_isnt_ordered_below_it() {
    // A track of `stages`' `above` on m2 that continues X4's m2 rail, in
    // the row above: held at that row's height by the rail, it takes no
    // order below that row, which fills m2, as on its own row.
    let held = expanded(&two_rows(
        "t := track(wire(net(\"vss\"), contacts(top), layer = \"m2\", to = [\"right\"]))",
    ))
    .unwrap();
    closed(&held);
    let orders = |found: &Expanded| -> Vec<String> {
        found
            .graph
            .as_option()
            .unwrap()
            .orders
            .iter()
            .filter(|o| o.items.contains(&"row.top".to_string()))
            .map(|o| o.label.clone())
            .collect()
    };
    assert_eq!(orders(&held), Vec::<String>::new());
    // On m3, landed on its rail by a via up, the track takes its order below the row above, as before.
    let over = expanded(&two_rows(
        "t := track(wire(net(\"vss\"), contacts(top), layer = \"m3\", to = [\"right\"]))",
    ))
    .unwrap();
    closed(&over);
    assert_eq!(orders(&over), ["top_to_bottom(top, t)"]);
}

/// The labels of `found`'s orders that name `item`.
fn orders_naming(found: &Expanded, item: &str) -> Vec<String> {
    found
        .graph
        .as_option()
        .unwrap()
        .orders
        .iter()
        .filter(|o| o.items.iter().any(|i| i == item))
        .map(|o| o.label.clone())
        .collect()
}

#[test]
fn a_track_spared_the_row_above_keeps_its_order_against_the_straps_on_its_line() {
    // A strap on m2 from X4's rail to a column left of the row above, on
    // that row's line: the track below, which continues the rail rightward,
    // is spared the row's bound and keeps its order against the strap.
    let text = "layout(
    frames = [
        frame(
            columns = [
                lift := column(net(\"vss\"), to = \"top\"),
                left_end(top, stages),
                right_end(top, stages),
            ],
            rows = [
                top := cell(part(\"X4\")),
                stages := cell(
                    part(\"X1\"),
                    above = [t := track(wire(net(\"vss\"), contacts(top), layer = \"m2\", to = [\"right\"]))],
                ),
            ],
            straps = [strap(net(\"vss\"), contacts(top), lift, layer = \"m2\")],
        ),
    ],
)
";
    let found = expanded(text).unwrap();
    closed(&found);
    // The column's order against the row's end stays; the track's goes.
    assert_eq!(
        orders_naming(&found, "row.top"),
        ["left_to_right(lift, top)"]
    );
    let strap = found
        .graph
        .as_option()
        .unwrap()
        .segments
        .iter()
        .find(|s| s.name.starts_with("strap.vss."))
        .map(|s| s.name.clone())
        .expect("the strap's piece");
    assert_eq!(orders_naming(&found, &strap), ["top_to_bottom(top, t)"]);
}

#[test]
fn a_transistor_rows_track_or_a_channel_track_keeps_its_order_against_the_cells_above() {
    // The same continuation of X4's rail on m2, on a row of transistors'
    // own track and on a track in `rows`: they keep their order below the
    // row of cells above, as the exemption is a row of cells' own track's.
    for (rows, track) in [
        (
            "                pair := row(
                    \"M1 M2\",
                    above = [t := track(wire(net(\"vss\"), contacts(top), layer = \"m2\", to = [\"right\"]))],
                    sd = \"down\",
                ),
",
            "a transistor row's own track",
        ),
        (
            "                t := track(wire(net(\"vss\"), contacts(top), layer = \"m2\", to = [\"right\"])),
                pair := row(\"M1 M2\", sd = \"up\"),
",
            "a channel track",
        ),
    ] {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(top, pair, ground),
                right_end(top, pair, ground),
            ],
            rows = [
                top := cell(part(\"X4\")),
{rows}                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
"
        );
        let found = expanded(&text).unwrap();
        closed(&found);
        assert_eq!(orders_naming(&found, "row.top"), ["top_to_bottom(top, t)"], "{track}");
    }
}

#[test]
fn a_column_whose_landings_are_all_in_other_frames_emits_column_and_end_orders() {
    // A multi-frame drop column (`drop`), a single-`to` foreign-only column
    // (`pin_m4`), and a single-station foreign-only column (`lone`) declared
    // in frame 1 all emit their `Bound::Columns` and `Bound::End` orders in
    // expansion. Two foreign-only columns landing only in frame 2 at disjoint
    // heights (`f_top`, `f_bot`) emit no order against each other, while
    // overlapping ones (`f_top`, `f_span`) do.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_left := track(
                    wire(net(\"tail\"), contacts(tail), drop_l := via(drop)),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\"), pin_m4),
            ],
        ),
        frame(
            columns = [
                pin_m4 := column(net(\"vss\"), layer = \"m4\", to = \"bottom\"),
                drop := column(net(\"tail\")),
                nbr := column(net(\"outn\")),
                left_end(pair, mid_vss),
                own_m4 := column(net(\"vss\"), layer = \"m4\"),
                right_end(pair, mid_vss),
                lone := column(net(\"outp\")),
                f_top := column(net(\"inp\")),
                f_bot := column(net(\"inn\")),
                f_span := column(net(\"bias\")),
            ],
            rows = [
                t_mid := track(
                    wire(net(\"outn\"), contacts(pair), nbr),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\"), own_m4),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                t_top := track(
                    wire(net(\"inp\"), f_top, to = \"right\"),
                    wire(net(\"bias\"), f_span, to = \"right\"),
                ),
                roof := rail(net(\"vdd\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(
                    wire(net(\"outp\"), lone, to = \"right\"),
                    wire(net(\"inn\"), f_bot, to = \"right\"),
                    wire(net(\"bias\"), f_span, to = \"right\"),
                    wire(net(\"tail\"), drop_r := via(drop), to = \"right\"),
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
    let exp = expanded(text).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    assert!(has_order("left_to_right(drop, nbr)", Some("m3")));
    assert!(has_order("left_to_right(drop, pair)", None));
    assert!(has_order("left_to_right(drop, mid_vss)", None));
    assert!(has_order("left_to_right(pin_m4, own_m4)", Some("m4")));
    assert!(has_order("left_to_right(pin_m4, pair)", None));
    assert!(has_order("left_to_right(pin_m4, mid_vss)", None));
    assert!(has_order("left_to_right(nbr, lone)", Some("m3")));
    assert!(has_order("left_to_right(pair, lone)", None));
    assert!(has_order("left_to_right(mid_vss, lone)", None));
    assert!(!has_order("left_to_right(f_top, f_bot)", None));
    assert!(has_order("left_to_right(f_top, f_span)", Some("m3")));
    assert!(has_order("left_to_right(f_bot, f_span)", Some("m3")));
}

#[test]
fn foreign_column_vertical_separation_reversed_vias_and_shared_shield() {
    // Review P1, P2:
    // 1. Disjoint foreign/local single-station m3 columns separated by `top_to_bottom`
    //    accept reversed `left_to_right`, omit `Bound::Columns` and `Bound::End`
    //    for bands above the separator, and still emit `Bound::End` for bands
    //    whose height remains unresolved.
    let disjoint_reverse = "layout(
    frames = [
        frame(
            columns = [
                foreign_probe := column(net(\"tail\")),
                local_probe := column(net(\"outn\")),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_local := track(wire(net(\"outn\"), contacts(pair), local_v := via(local_probe))),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                tail := row(\"M0\", sd = \"up\"),
                t_foreign := track(wire(net(\"tail\"), contacts(tail), foreign_v := via(foreign_probe))),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(local_v, foreign_v, layers = [\"m3\"]),
        left_to_right(local_probe, foreign_probe, layers = [\"m3\"]),
    ],
)
";
    let exp = expanded(disjoint_reverse)
        .unwrap_or_else(|errs| panic!("disjoint reversed left_to_right should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str| graph.orders.iter().any(|o| o.label == label);
    assert!(has_order(
        "left_to_right(local_probe, foreign_probe, layers = [\"m3\"])"
    ));
    assert!(!has_order("left_to_right(foreign_probe, local_probe)"));
    // `pair` is above `t_local` -> proven above `foreign_v` -> no `Bound::End`.
    assert!(!has_order("left_to_right(foreign_probe, pair)"));
    // `mid_vss` is below `t_local` -> height vs `foreign_v` unresolved -> bound.
    assert!(has_order("left_to_right(foreign_probe, mid_vss)"));

    // 2. Reversing foreign vias against `Bound::Columns` is refused cleanly
    //    instead of emitting contradictory opposite-x orders.
    let reversed_foreign_vias = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, ground),
                right_end(tail, ground),
            ],
            rows = [
                t_top := track(
                    wire(net(\"tail\"), contacts(tail), cm_ccr_t := via(cm_ccr)),
                    wire(net(\"outn\"), nb_cl_t := via(nb_cl), to = \"left\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                cm_ccr := column(net(\"tail\")),
                nb_cl := column(net(\"outn\")),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(net(\"outn\"), contacts(pair), nb_cl)),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(net(\"vdd\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_bot := track(wire(net(\"tail\"), cm_ccr_b := via(cm_ccr), to = \"right\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(cm_ccr_t, cm_ccr_b),
        left_to_right(nb_cl_t, cm_ccr_t, layers = [\"m3\"]),
    ],
)
";
    let errs = expanded(reversed_foreign_vias).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("`nb_cl`")
            && m.contains("`cm_ccr`")
            && m.contains("written order")),
        "expected reversed foreign via refusal, got {errs:?}"
    );

    // 3. Reversing two foreign vias of different-layer columns ordered by one
    //    shared foreign horizontal wire is caught by expansion's run check.
    let reversed_foreign_wire = "layout(
    frames = [
        frame(
            columns = [
                c4 := column(net(\"outn\"), layer = \"m4\"),
                c3 := column(net(\"outn\"), layer = \"m3\"),
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
            ],
            rows = [
                t_mid := track(wire(net(\"outn\"), contacts(pair), c4)),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(load, roof),
                right_end(load, roof),
            ],
            rows = [
                t_f := track(wire(net(\"outn\"), v4 := via(c4), v3 := via(c3), to = \"right\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                roof := rail(net(\"vdd\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_to_right(v3, v4, layers = [\"m2\"]),
    ],
)
";
    let errs = expanded(reversed_foreign_wire).unwrap_err();
    assert!(
        errs.iter().any(|m| m.contains("against the written order")),
        "expected expansion refusal for reversed foreign wire vias, got {errs:?}"
    );

    // 4. Shared foreign-frame shielding passes and emits both flanking orders.
    let shared_shield = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
                sh_l := column(net(\"vss\"), to = \"top\"),
                sig := column(net(\"outp\")),
                sh_r := column(net(\"vss\"), to = \"top\"),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load, ground),
                right_end(roof, load, ground),
            ],
            rows = [
                roof := rail(net(\"vdd\")),
                t_sig1 := track(wire(net(\"outp\"), contacts(load), sig)),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_sig2 := track(wire(net(\"outp\"), sig, to = \"right\")),
                ground := rail(net(\"vss\"), sh_l, sh_r),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        shield(net(\"outp\"), by = net(\"vss\")),
    ],
)
";
    let exp = expanded(shared_shield)
        .unwrap_or_else(|errs| panic!("shared foreign shield should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(sh_l, sig)" && o.layers.iter().any(|l| l == "m3"))
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(sig, sh_r)" && o.layers.iter().any(|l| l == "m3"))
    );
}

#[test]
fn interframe_outer_column_orders_and_exclusions() {
    // Adjacent frames order outer columns against the neighbouring frame's
    // bands and outer columns on shared run metal, while:
    // - skipping a rail (or passive body rail for an m1 item) taken on to the
    //   column beyond its end;
    // - skipping different-layer outer columns (m3 vs m4);
    // - leaving same-frame outer columns to `Bound::Columns` (disjoint heights
    //   stay unordered);
    // - emitting no redundant direct orders across non-adjacent frames;
    // - catching reversed explicit `left_to_right` on inter-frame outer columns.
    let diagram = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_m3 := column(net(\"outn\"), to = \"top\"),
                r_m4 := column(net(\"outp\"), layer = \"m4\", to = \"top\"),
                r_vss := column(net(\"vss\"), to = \"bottom\"),
                r_body := column(net(\"vss\"), layer = \"m1\"),
            ],
            rows = [
                t_l0 := track(wire(net(\"outn\"), r_m3, to = \"left\")),
                t_l1 := track(wire(net(\"outp\"), r_m4, layer = \"m4\", to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(net(\"vss\"), v_g0 := via(r_vss)),
            ],
        ),
        frame(
            columns = [
                l_m3 := column(net(\"tail\"), to = \"top\"),
                l_m4 := column(net(\"bias\"), layer = \"m4\", to = \"top\"),
                left_end(pair, r1, body, g1),
                right_end(pair, r1, body, g1),
                m_top := column(net(\"outn\")),
                m_bot := column(net(\"outp\")),
            ],
            rows = [
                t_m_top := track(wire(net(\"outn\"), m_top, to = \"right\")),
                t_m0 := track(wire(net(\"tail\"), contacts(pair), l_m3)),
                t_m1 := track(wire(net(\"bias\"), l_m4, to = \"right\", layer = \"m4\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                r1 := resistors(\"R1\", body := rail(net(\"vss\"), r_body), tap = \"down\"),
                g1 := rail(net(\"vss\"), v_g1 := via(r_vss)),
                t_m_bot := track(wire(net(\"outp\"), m_bot, to = \"right\")),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(net(\"vdd\")),
                load := row(\"M3 | M4\", sd = \"down\"),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(v_g0, v_g1),
    ],
)
";
    let exp = expanded(diagram).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    // Link A1: right-outer columns of `left` stand left of `mid`'s bands.
    assert!(has("left_to_right(r_m3, pair)", None));
    assert!(has("left_to_right(r_m3, r1)", None));
    assert!(has("left_to_right(r_m3, g1)", None));
    assert!(has("left_to_right(r_vss, pair)", None));
    // `g1` takes `r_vss` on beyond its end -> skipped.
    assert!(!has("left_to_right(r_vss, g1)", None));
    // `r1`'s `body` takes `r_body` (m1) on beyond its end -> skipped against `r1`,
    // while `r_body` still orders against `mid`'s other bands (`pair`, `g1`).
    assert!(!has("left_to_right(r_body, r1)", None));
    assert!(has("left_to_right(r_body, pair)", None));
    // Link A2: left-outer columns of `mid` stand right of `left`'s bands.
    assert!(has("left_to_right(tail, l_m3)", None));
    assert!(has("left_to_right(g0, l_m3)", None));
    assert!(has("left_to_right(tail, l_m4)", None));
    // Link B: shared run metal (m3 vs m3, m4 vs m4) ordered; different run layers skipped.
    assert!(has("left_to_right(r_m3, l_m3)", Some("m3")));
    assert!(has("left_to_right(r_m4, l_m4)", Some("m4")));
    assert!(!has("left_to_right(r_m3, l_m4)", None));
    assert!(!has("left_to_right(r_m4, l_m3)", None));
    // Same-frame outer columns with disjoint heights (`m_top` above, `m_bot` below) stay unordered.
    assert!(!has("left_to_right(m_top, m_bot)", None));
    // Adjacent pair `(mid, right)` orders `m_top` and `m_bot` left of `right`'s bands.
    assert!(has("left_to_right(m_top, load)", None));
    assert!(has("left_to_right(m_bot, roof)", None));
    // Non-adjacent frames (`left` vs `right`) emit no direct inter-frame order.
    assert!(!has("left_to_right(r_m3, load)", None));

    // Reversing an inter-frame Link B order with explicit `left_to_right` is refused.
    let reversed = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_m3 := column(net(\"outn\"), to = \"top\"),
            ],
            rows = [
                t_l0 := track(wire(net(\"outn\"), r_m3, to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                l_m3 := column(net(\"tail\"), to = \"top\"),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                t_m0 := track(wire(net(\"tail\"), contacts(pair), l_m3)),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_to_right(l_m3, r_m3),
    ],
)
";
    let errs = expanded(reversed).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("left_to_right(l_m3, r_m3)")
                && m.contains("left_to_right(r_m3, l_m3)")),
        "reversed inter-frame left_to_right must be refused, got {errs:?}"
    );

    // Link B skips a run-vs-single-station-node pair joined on their shared run
    // layer (`m3`), while still ordering a pair joined only on another layer
    // (`m2`).
    let joined_run_and_node = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                r_same := column(net(\"outn\"), to = \"top\"),
                r_diff := column(net(\"outp\"), to = \"top\"),
            ],
            rows = [
                t_l0 := track(
                    wire(net(\"outn\"), r_same, l_same, layer = \"m3\"),
                ),
                t_l1 := track(
                    wire(net(\"outp\"), r_diff, l_diff, layer = \"m2\"),
                ),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                l_same := column(net(\"outn\")),
                l_diff := column(net(\"outp\")),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
)
";
    let exp =
        expanded(joined_run_and_node).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let has = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    // Joined directly on `m3`: horizontal `m3` wire already orders them.
    assert!(!has("left_to_right(r_same, l_same)", Some("m3")));
    // Joined only on `m2`: `m3` run and `m2->m3` via pad are not joined on `m3`.
    assert!(has("left_to_right(r_diff, l_diff)", Some("m3")));
}

#[test]
fn interframe_over_and_among_of_two_frames_skip_contradictory_orders() {
    // Link A1 + Link B: a right-outer column anchored over a band of the next
    // frame via `centred_on` and an `among` of two frames stands inside that
    // band and must not receive `left_to_right(a, r)`, `left_to_right(a, g1)`,
    // or `left_to_right(a, b)`.
    let link_a1_over = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(net(\"outp\"), layer = \"m4\", centred_on = contact_set(r, net(\"outp\"))),
            ],
            rows = [
                t_up := track(
                    wire(net(\"outp\"), among(contacts(pair), contacts(r), a), layer = \"m3\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                b := column(net(\"outn\"), layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(net(\"outn\"), b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(net(\"vss\")), tap = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(link_a1_over)
        .unwrap_or_else(|errs| panic!("mixed-frame over (Link A1) should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| matches!(
            o.label.as_str(),
            "left_to_right(a, r)" | "left_to_right(a, g1)" | "left_to_right(a, b)"
        )),
        "Link A1/B must skip column anchored into next frame, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    // `b` is still an ordinary left-outer column of frame 1, so Link A2 keeps
    // ordering frame 0's bands left of `b`.
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(pair, b)")
    );

    // Link A2 + Link B mirror: a left-outer column of frame 1 anchored over a
    // band of frame 0 via `centred_on` and an `among` of two frames must not
    // receive `left_to_right(pair, b)`, `left_to_right(g0, b)`, or
    // `left_to_right(a, b)`.
    let link_a2_over = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(net(\"outn\"), layer = \"m4\", to = \"top\"),
            ],
            rows = [
                t_a := track(wire(net(\"outn\"), a, to = \"left\", layer = \"m4\")),
                t_up := track(
                    wire(net(\"outp\"), among(contacts(pair), contacts(r), b), layer = \"m3\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                b := column(net(\"outp\"), layer = \"m4\", centred_on = contact_set(pair, net(\"outp\"))),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                r := resistors(\"R1\", r_body := rail(net(\"vss\")), tap = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(link_a2_over)
        .unwrap_or_else(|errs| panic!("mixed-frame over (Link A2) should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        !graph.orders.iter().any(|o| matches!(
            o.label.as_str(),
            "left_to_right(pair, b)" | "left_to_right(g0, b)" | "left_to_right(a, b)"
        )),
        "Link A2/B must skip column anchored into previous frame, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    // `a` is still an ordinary right-outer column of frame 0, so Link A1 keeps
    // ordering `a` left of frame 1's bands.
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(a, r)")
    );

    // Scoped `mirror_y` carrying a cross-frame anchor to a same-x mirror
    // partner (`c`) must also exclude `c` from Links A1 and B (and keep `b`'s
    // Link A2 order against frame 0's bands).
    let mirror_y_carried_anchor = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(net(\"outp\"), layer = \"m4\", centred_on = contact_set(r, net(\"outp\"))),
                c := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_over := track(
                    wire(net(\"outp\"), among(contacts(pair), contacts(r), a), layer = \"m3\"),
                ),
                t_up := track(
                    wire(net(\"outp\"), a, to = \"left\", layer = \"m2\"),
                ),
                t_dn := track(
                    wire(net(\"outn\"), c, to = \"left\", layer = \"m2\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"outp\"): net(\"outn\")},
                    columns = {a: c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
        frame(
            columns = [
                b := column(net(\"bias\"), layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(net(\"bias\"), b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(net(\"vss\")), tap = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(mirror_y_carried_anchor).unwrap_or_else(|errs| {
        panic!("mirror_y carried cross-frame anchor should expand: {errs:?}")
    });
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph.correspondences.iter().any(|corr| {
            corr.pairs
                .iter()
                .any(|p| p.first.starts_with("a@") && p.second.starts_with("c@"))
        }),
        "expected mirror_y correspondence pairing `a` and `c`, got {:?}",
        graph.correspondences
    );
    assert!(
        !graph.orders.iter().any(|o| {
            matches!(
                o.label.as_str(),
                "left_to_right(a, r)"
                    | "left_to_right(a, g1)"
                    | "left_to_right(a, b)"
                    | "left_to_right(c, r)"
                    | "left_to_right(c, g1)"
                    | "left_to_right(c, b)"
            )
        }),
        "mirror_y partner `c` of cross-frame anchored `a` must skip Links A1/B, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(pair, b)")
    );

    // Off-axis `half_turn` with `about` inside the neighbouring frame (`r`)
    // reflects `a` into `c` inside `r`, so `c` must also be excluded from
    // Links A1 and B (never receiving `left_to_right(c, r)`, `left_to_right(c, g1)`, or
    // `left_to_right(c, b)`).
    let half_turn_off_axis = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, g0),
                right_end(pair, g0),
                a := column(net(\"outp\"), layer = \"m4\", centred_on = contact_set(r, net(\"outp\"))),
                c := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_over := track(
                    wire(net(\"outp\"), among(contacts(pair), contacts(r), a), layer = \"m3\"),
                ),
                t_up := track(
                    wire(net(\"outp\"), a, to = \"left\", layer = \"m2\"),
                ),
                t_dn := track(
                    wire(net(\"outn\"), c, to = \"right\", layer = \"m2\"),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g0 := rail(net(\"vss\")),
            ],
            symmetry = [
                half_turn(
                    nets = {net(\"outp\"): net(\"outn\")},
                    columns = {a: c},
                    within = [t_up, t_dn],
                    about = [contact_set(r, net(\"outp\")), contact_set(r, net(\"outp\"))],
                ),
            ],
        ),
        frame(
            columns = [
                b := column(net(\"bias\"), layer = \"m4\", to = \"top\"),
                left_end(r, r_body, g1),
                right_end(r, r_body, g1),
            ],
            rows = [
                t_b := track(wire(net(\"bias\"), b, to = \"right\", layer = \"m4\")),
                r := resistors(\"R1\", r_body := rail(net(\"vss\")), tap = \"down\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"bottom\",
)
";
    let exp = expanded(half_turn_off_axis)
        .unwrap_or_else(|errs| panic!("off-axis half_turn anchor should expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph.correspondences.iter().any(|corr| {
            corr.pairs
                .iter()
                .any(|p| p.first.starts_with("a@") && p.second.starts_with("c@"))
        }),
        "expected half_turn correspondence pairing `a` and `c`, got {:?}",
        graph.correspondences
    );
    assert!(
        !graph.orders.iter().any(|o| {
            matches!(
                o.label.as_str(),
                "left_to_right(a, r)"
                    | "left_to_right(a, g1)"
                    | "left_to_right(a, b)"
                    | "left_to_right(c, r)"
                    | "left_to_right(c, g1)"
                    | "left_to_right(c, b)"
            )
        }),
        "off-axis half_turn partner `c` must skip Links A1/B, got {:?}",
        graph.orders.iter().map(|o| &o.label).collect::<Vec<_>>()
    );
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label == "left_to_right(pair, b)")
    );
}

#[test]
fn interframe_explicit_left_to_right_replaces_or_coexists_with_bound_order() {
    // Explicit `left_to_right(a, b)` agreeing with the frame order on two single-
    // station `m3` columns (each a via `m2 -> m3`) must replace Link B's weaker
    // `m3`-only `own` order without a duplicate-name failure, while explicit
    // `left_to_right(c, d, layers = ["m2"])` coexists with Link B's `m3`-only order.
    let diagram = "layout(
    frames = [
        frame(
            columns = [
                left_end(tail, g0),
                right_end(tail, g0),
                a := column(net(\"outn\")),
                c := column(net(\"vss\")),
            ],
            rows = [
                t0 := track(wire(net(\"outn\"), a, to = \"left\")),
                tail := row(\"M0\", sd = \"up\"),
                g0 := rail(net(\"vss\"), c),
            ],
        ),
        frame(
            columns = [
                b := column(net(\"outp\")),
                d := column(net(\"vdd\")),
                left_end(pair, g1),
                right_end(pair, g1),
            ],
            rows = [
                t1 := track(wire(net(\"outp\"), b, to = \"right\")),
                t2 := track(wire(net(\"vdd\"), d, to = \"right\")),
                pair := row(\"M1 | M2\", sd = \"up\"),
                g1 := rail(net(\"vss\")),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        left_to_right(a, b),
        left_to_right(c, d, layers = [\"m2\"]),
    ],
)
";
    let exp = expanded(diagram)
        .unwrap_or_else(|errs| panic!("agreeing explicit left_to_right must expand: {errs:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    let ab_orders: Vec<_> = graph
        .orders
        .iter()
        .filter(|o| o.label == "left_to_right(a, b)")
        .collect();
    assert_eq!(
        ab_orders.len(),
        1,
        "expected 1 left_to_right(a, b), got {ab_orders:?}"
    );
    assert!(!ab_orders[0].own);
    assert_eq!(
        ab_orders[0].layers,
        vec!["m2".to_string(), "m3".to_string()]
    );
    assert!(
        graph.orders.iter().any(|o| {
            o.label == "left_to_right(c, d)" && o.layers == vec!["m3".to_string()] && o.own
        }),
        "Link B m3-only order for (c, d) must stay alongside explicit m2-only left_to_right"
    );
    assert!(
        graph.orders.iter().any(|o| {
            o.label == "left_to_right(c, d, layers = [\"m2\"])"
                && o.layers == vec!["m2".to_string()]
                && !o.own
        }),
        "explicit m2-only left_to_right(c, d) must coexist with Link B"
    );
}

#[test]
fn mixed_frame_column_run_emits_end_and_column_orders_for_foreign_leg() {
    // A mixed column (`mix_a`, declared in frame 0 on m3, landing at top track
    // `t_top` in frame 0 AND on `t_other` in frame 1) must emit both its
    // `Bound::End` order against lower band `mid_vss` and its `Bound::Columns`
    // order against lower own-frame column `local_bot` without hitting an
    // internal facing failure.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, mid_vss),
                right_end(pair, mid_vss),
                mix_a := column(net(\"outp\"), layer = \"m3\"),
                local_bot := column(net(\"outn\"), layer = \"m3\", to = \"bottom\"),
            ],
            rows = [
                t_top := track(
                    wire(net(\"outp\"), contacts(pair), va_0 := via(mix_a)),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                mid_vss := rail(net(\"vss\")),
                t_bot := track(
                    wire(net(\"outn\"), local_bot, to = \"left\"),
                ),
            ],
        ),
        frame(
            columns = [
                left_end(roof, load),
                right_end(roof, load),
            ],
            rows = [
                roof := rail(net(\"vdd\")),
                load := row(\"M3 | M4\", sd = \"down\"),
                t_other := track(
                    wire(net(\"outp\"), va_f := via(mix_a), to = \"right\"),
                ),
            ],
        ),
    ],
    align = \"top\",
    statements = [
        top_to_bottom(va_0, va_f),
    ],
)
";
    let exp = expanded(text).unwrap_or_else(|errs| panic!("unexpected refusal: {errs:?}"));
    let graph = exp.graph.as_option().expect("graph");
    let has_order = |label: &str, layer: Option<&str>| {
        graph.orders.iter().any(|o| {
            o.label == label
                && match layer {
                    Some(l) => o.layers.iter().any(|x| x == l),
                    None => true,
                }
        })
    };
    assert!(has_order("left_to_right(pair, mix_a)", None));
    assert!(has_order("left_to_right(mid_vss, mix_a)", None));
    assert!(has_order("left_to_right(mix_a, local_bot)", Some("m3")));
}

#[test]
fn two_landings_that_nothing_else_orders_take_an_order_on_their_wires_layer() {
    let orders = |text: &str| -> Vec<(String, Vec<String>)> {
        let found = expanded(text).unwrap_or_else(|said| panic!("{text}: {said:?}"));
        closed(&found);
        (found.graph.orders.iter())
            .filter(|o| o.label == "left_to_right(x, y)")
            .map(|o| (o.items.join(" "), o.layers.clone()))
            .collect()
    };
    let of = |items: &str, layer: &str| (items.to_string(), vec![layer.to_string()]);
    let one = |joins: &str, x: &str, y: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground),
                x := column(net(\"tail\"), layer = \"{x}\", to = \"top\"),
                y := column(net(\"tail\"), layer = \"{y}\", to = \"top\"),
                left_end(lower),
                right_end(upper, lower, ground),
            ],
            rows = [
                upper := row(\"M1 M2\", sd = \"down\"),
                t := track(wire(net(\"tail\"), {joins}, layer = \"m3\")),
                lower := row(\"M0\", sd = \"up\"),
                ground := rail(net(\"vss\")),
            ],
        ),
    ],
)
"
        )
    };
    for joins in [
        "among(contacts(upper), contacts(lower), x), y",
        "contacts(upper), contacts(lower), x, y",
    ] {
        // One lands from above the wire and the other from below it, so that they
        // share its layer alone, whichever does.
        let landings = [of("x@t y@t", "m3")];
        assert_eq!(orders(&one(joins, "m4", "m2")), landings, "{joins}");
        // Two that share a layer of their own are ordered there.
        let runs = [of("x/t-top y/t-top", "m4")];
        assert_eq!(orders(&one(joins, "m4", "m4")), runs, "{joins}");
    }
    let below = "contacts(upper), contacts(lower), x, y";
    assert_eq!(orders(&one(below, "m2", "m4")), [of("x@t y@t", "m3")]);
    // Of two frames, `x` within the left one's row and `y` within the right one's,
    // but where an `among` stands `y` on the left one's contacts.
    let two = |tracks: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground),
                x := column(net(\"outp\"), to = \"top\"),
                right_end(upper, ground),
            ],
            rows = [
                upper := row(\"M1 M2\", sd = \"down\"),
                {tracks}
                ground := rail(net(\"vss\")),
            ],
        ),
        frame(
            columns = [
                left_end(chain, body),
                y := column(net(\"outp\"), to = \"top\"),
                right_end(chain, body),
            ],
            rows = [chain := resistors(\"R1\", body := rail(net(\"vss\")), tap = \"down\")],
        ),
    ],
    align = \"top\",
)
"
        )
    };
    let both = "t := track(wire(net(\"outp\"), contacts(upper), contacts(chain), x, y)),";
    assert_eq!(orders(&two(both)), [of("x@t y@t", "m2")]);
    let anchored =
        "t := track(wire(net(\"outp\"), among(contacts(upper), contacts(chain), y), x)),";
    assert_eq!(orders(&two(anchored)), []);
}
