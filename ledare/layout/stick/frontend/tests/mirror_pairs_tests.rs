// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the columns that a `mirror_y` pairs: which pairs it takes, those
//! that the order forbids, and the hint of a pair for points that no
//! statement gives an image.

use crate::tests::fixtures::{cells_facts, pair_facts, resolved_with};

#[test]
fn mirror_y_unpaired_hint_filters_invalid_candidates() {
    let mut facts = pair_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());
    facts.images = [
        ("outn", "outp"),
        ("outp", "outn"),
        ("inp", "inn"),
        ("inn", "inp"),
    ]
    .map(|(a, b)| (a.to_string(), b.to_string()))
    .into();
    let check_case = |columns: &str, extra_up: &str, extra_dn: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
{columns}            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), in_order(contacts(upper), {extra_up}))),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), in_order(contacts(lower), {extra_dn}))),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
)
"
        );
        resolved_with(&text, &facts).unwrap()
    };
    // Matching unpaired columns on partner nets get the hint.
    let ok = check_case(
        "                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
",
        "on_c",
        "op_c",
    );
    let hints: Vec<&str> = ok
        .unpaired
        .iter()
        .filter_map(|u| u.hint.as_deref())
        .collect();
    assert!(
        hints.contains(&"pair `on_c` and `op_c` in `mirror_y`'s `columns = {on_c: op_c}`"),
        "{:?}",
        ok.unpaired
    );
    // Overlapping columns (forced apart) get no hint.
    let overlap = check_case(
        "                on_c := column(net(\"outn\"), to = [\"top\", \"bottom\"]),
                op_c := column(net(\"outp\"), to = [\"top\", \"bottom\"]),
",
        "on_c",
        "op_c",
    );
    assert!(
        overlap.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        overlap.unpaired
    );
    // Mismatched layers get no hint.
    let diff_layer = check_case(
        "                on_c := column(net(\"outn\"), layer = \"m3\", to = \"top\"),
                op_c := column(net(\"outp\"), layer = \"m4\", to = \"bottom\"),
",
        "on_c",
        "op_c",
    );
    assert!(
        diff_layer.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        diff_layer.unpaired
    );
    // Unmirrored directions (both `to = "top"`) get no hint.
    let same_dir = check_case(
        "                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"top\"),
",
        "on_c",
        "op_c",
    );
    assert!(
        same_dir.unpaired.iter().all(|u| u.hint.is_none()),
        "{:?}",
        same_dir.unpaired
    );
}

#[test]
fn mirror_y_allows_two_single_station_columns_on_one_cells_row() {
    // Two single-station columns landing only on straps on one row of cells
    // may stand on pins one above the other at one x, so the bound-order
    // refusal excludes that pair (expansion/orders.rs, `columns_order`).
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"topn\"), layer = \"m3\"),
                b := column(net(\"topp\"), layer = \"m3\"),
                right_end(stage),
            ],
            rows = [
                stage := cell(part(\"XC\")),
            ],
            straps = [
                strap(net(\"topn\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"topp\"), among(contacts(stage), b), layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"topn\"): net(\"topp\")}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = resolved_with(text, &cells_facts());
    assert!(found.is_ok(), "{found:?}");
}

#[test]
fn mirror_y_columns_left_to_right_holds_nothing_on_an_absent_layer_and_is_refused_on_a_shared_one()
{
    let mut facts = pair_facts();
    for layer in ["m4", "m5"] {
        facts.pdk.layers.insert(layer.to_string());
        facts.pdk.metals.push(layer.to_string());
    }
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let diagram = |stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {{on_c: op_c}}),
            ],
        ),
    ],
    statements = [
        {stmt},
    ],
)
"
        )
    };
    // Neither `on_c` nor `op_c` has m5 metal: `left_to_right(..., layers = ["m5"])`
    // holds nothing, which alone refuses it, and blocks no symmetry.
    let absent = resolved_with(
        &diagram("left_to_right(on_c, op_c, layers = [\"m5\"])"),
        &facts,
    )
    .unwrap_err();
    assert!(
        absent.len() == 1 && absent[0].contains("nothing holds `on_c` and `op_c` in order"),
        "{absent:?}"
    );
    // Both have m3 metal: `left_to_right(..., layers = ["m3"])` must be refused.
    let shared = resolved_with(
        &diagram("left_to_right(on_c, op_c, layers = [\"m3\"])"),
        &facts,
    )
    .unwrap_err();
    assert!(
        shared
            .iter()
            .any(|d| d.contains("`left_to_right` statement orders `on_c` left of `op_c`")),
        "{shared:?}"
    );
}

#[test]
fn mirror_y_columns_allows_ineffective_pair_despite_bound_order() {
    // Reproduces the review probe: `within` excludes the cell edges and `t_dn`
    // reverses the horizontal join direction so `(on_c, op_c)` pairs no point,
    // while `vss_c` keeps the `mirror_y` active. The bound-order check must
    // not refuse an ineffective column pair.
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let text = "layout(
    frames = [
        frame(
            columns = [
                op_c := column(net(\"outp\"), to = \"bottom\"),
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
                on_c := column(net(\"outn\"), to = \"top\"),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(
                    nets = schematic(),
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let ok = resolved_with(text, &facts);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_refuses_transitive_and_multi_class_order_contradictions() {
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    // Transitive within one equality class: a == mid, mid == c, left_to_right(a, c).
    let transitive = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(net(\"vss\")),
                a := column(net(\"vss\")),
                mid := column(net(\"vss\")),
                c := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"vss\"), vss_c, a)),
                tb := track(wire(net(\"vss\"), vss_c, mid)),
                tc := track(wire(net(\"vss\"), vss_c, c)),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(columns = {a: mid}, within = [ta, tb]),
                mirror_y(columns = {mid: c}, within = [tb, tc]),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c),
    ],
)
";
    let err = resolved_with(transitive, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("`a` and `c`") && d.contains("held at one x")),
        "{err:?}"
    );
    // Multi-class cycle: a == b, c == d, left_to_right(a, c), left_to_right(d, b).
    let cycle = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(net(\"vss\")),
                a := column(net(\"vss\")),
                b := column(net(\"vss\")),
                c := column(net(\"vss\")),
                d := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"vss\"), vss_c, a)),
                tb := track(wire(net(\"vss\"), vss_c, b)),
                tc := track(wire(net(\"vss\"), vss_c, c)),
                td := track(wire(net(\"vss\"), vss_c, d)),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(columns = {a: b}, within = [ta, tb]),
                mirror_y(columns = {c: d}, within = [tc, td]),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c),
        left_to_right(d, b),
    ],
)
";
    let err = resolved_with(cycle, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("conflict with the strict left-to-right order")),
        "{err:?}"
    );
}

#[test]
fn mirror_y_hint_skips_width_unordered_cuts_and_no_end_pads_mismatches() {
    let mut facts = pair_facts();
    facts.images = [("outn", "outp"), ("outp", "outn")]
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .into();
    let check_no_hint = |columns: &str, up_join: &str, dn_join: &str, extra_stmts: &str| {
        let text = format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
{columns}            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), in_order(contacts(upper), {up_join}))),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), in_order(contacts(lower), {dn_join}))),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
    statements = [
{extra_stmts}    ],
)
"
        );
        let v = resolved_with(&text, &facts).unwrap();
        assert!(
            v.unpaired.iter().all(|u| u.hint.is_none()),
            "expected no hint, got {:?}",
            v.unpaired
        );
    };
    // Positive control: matching columns produce a hint.
    let baseline = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_c := column(net(\"vss\")),
                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic()),
            ],
        ),
    ],
)
";
    let base_v = resolved_with(baseline, &facts).unwrap();
    assert!(
        base_v.unpaired.iter().any(|u| {
            u.hint
                .as_deref()
                .is_some_and(|h| h.contains("columns = {on_c: op_c}"))
        }),
        "expected baseline hint, got {:?}",
        base_v.unpaired
    );
    // Unequal column widths.
    check_no_hint(
        "                on_c := column(net(\"outn\"), min_width = 900, to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
",
        "on_c",
        "op_c",
        "",
    );
    // Unequal `unordered` on reached bands.
    check_no_hint(
        "                on_c := column(net(\"outn\"), unordered = [rail_u], to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
",
        "on_c",
        "op_c",
        "",
    );
    // Unequal via `cuts`.
    check_no_hint(
        "                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
",
        "via(on_c, cuts = \"two_y\")",
        "op_c",
        "",
    );
    // Unequal `no_end_pads` on a self-partner net (satisfies the net-level
    // rule while failing the column-pair check).
    let no_end_pads_base = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(net(\"vss\")),
                a_c := column(net(\"vss\")),
                b_c := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                t_up := track(wire(net(\"vss\"), vss_c, a_c)),
                ground := rail(net(\"vss\"), vss_c),
                t_dn := track(wire(net(\"vss\"), vss_c, b_c)),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(within = [t_up, t_dn]),
            ],
        ),
    ],
)
";
    let base_vss = resolved_with(no_end_pads_base, &facts).unwrap();
    assert!(
        base_vss.unpaired.iter().any(|u| {
            u.hint
                .as_deref()
                .is_some_and(|h| h.contains("columns = {a_c: b_c}"))
        }),
        "expected baseline vss hint, got {:?}",
        base_vss.unpaired
    );
    let no_end_pads_mismatch = no_end_pads_base
        .replace(
            "t_up := track(wire(net(\"vss\"), vss_c, a_c)),",
            "t_up := track(wire(net(\"vss\"), vss_c, a_v := via(a_c))),",
        )
        .replace(
            "    ],\n)\n",
            "    ],\n    statements = [\n        no_end_pads(layers = [\"m2\"], at = [a_v], why = \"upper only\"),\n    ],\n)\n",
        );
    let nep_v = resolved_with(&no_end_pads_mismatch, &facts).unwrap();
    assert!(
        nep_v.unpaired.iter().all(|u| u.hint.is_none()),
        "expected no hint with mismatched no_end_pads, got {:?}",
        nep_v.unpaired
    );
}

#[test]
fn mirror_y_columns_left_to_right_flush_cell_pins_and_split_columns_left_to_expansion() {
    let facts = cells_facts();
    // Direct `left_to_right` between two single-station columns in an `among` on a
    // `Def::Cells` row on their own layer: expansion may make flush pin nodes
    // with no orderable metal, so the front end leaves the check to expansion.
    let direct_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(net(\"topn\"), centred_on = contact_set(strips, net(\"topn\"))),
                b := column(net(\"topp\"), centred_on = contact_set(strips, net(\"topp\"))),
                right_end(strips),
                ae := column(net(\"topn\"), to = \"bottom\"),
                be := column(net(\"topp\"), to = \"top\"),
            ],
            rows = [
                strips := cell(part(\"XC\")),
            ],
            straps = [
                strap(net(\"topn\"), among(contacts(strips), a), ae, layer = \"m3\"),
                strap(net(\"topp\"), among(contacts(strips), b), be, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"topn\"): net(\"topp\")}, columns = {a: b}),
            ],
        ),
    ],
    statements = [
        left_to_right(a, b, layers = [\"m3\"]),
    ],
)
";
    let ok = resolved_with(direct_flush, &facts);
    assert!(ok.is_ok(), "{ok:?}");

    // Transitive `a == b == c` with `left_to_right(a, c, layers = ["m3"])` over flush
    // cell-pin columns is also left to expansion.
    let transitive_flush = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(net(\"topn\"), centred_on = contact_set(strips, net(\"topn\"))),
                b := column(net(\"topp\"), centred_on = contact_set(strips, net(\"topp\"))),
                c := column(net(\"topn\"), centred_on = contact_set(strips, net(\"topn\"))),
                right_end(strips),
            ],
            rows = [
                strips := cell(part(\"XC\")),
            ],
            straps = [
                strap(net(\"topn\"), among(contacts(strips), a), layer = \"m3\"),
                strap(net(\"topn\"), among(contacts(strips), c), layer = \"m3\"),
                strap(net(\"topp\"), among(contacts(strips), b), layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"topn\"): net(\"topp\")}, columns = {a: b}),
                mirror_y(nets = {net(\"topn\"): net(\"topp\")}, columns = {b: c}),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c, layers = [\"m3\"]),
    ],
)
";
    let ok = resolved_with(transitive_flush, &facts);
    assert!(ok.is_ok(), "{ok:?}");

    // A column in an `among` on cells rows on its own layer (`m1`) with vertical
    // runs may continue upright rail pins and split into separate runs at
    // different x, so the front end does not contract `a == up == c`.
    let split_rail = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
                a := column(net(\"vss\"), layer = \"m3\"),
                c := column(net(\"vss\"), layer = \"m3\"),
            ],
            rows = [
                ta := track(wire(net(\"vss\"), a, to = \"right\")),
                t_up := track(wire(net(\"vss\"), up, to = \"right\")),
                upper := cell(part(\"XP\"), turned = 90),
                lower := cell(part(\"XN\"), turned = 90),
                t_dn := track(wire(net(\"vss\"), up, to = \"right\")),
                tc := track(wire(net(\"vss\"), c, to = \"right\")),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(upper), up), layer = \"m1\"),
                strap(net(\"vss\"), among(contacts(lower), up), layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {up: a}, within = [ta, t_up]),
                mirror_y(columns = {up: c}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c),
    ],
)
";
    let ok = resolved_with(split_rail, &facts);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_hint_skips_transitive_conflict_across_statements() {
    let facts = pair_facts();
    let make = |stmts: &str, left_of_stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(net(\"vss\")),
                a := column(net(\"vss\")),
                mid := column(net(\"vss\")),
                c := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"vss\"), vss_c, a)),
                tb := track(wire(net(\"vss\"), vss_c, mid)),
                tc := track(wire(net(\"vss\"), vss_c, c)),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
{stmts}            ],
        ),
    ],
    statements = [
{left_of_stmt}    ],
)
"
        )
    };
    let forward = "                mirror_y(columns = {a: mid}, within = [ta, tb]),\n                mirror_y(within = [tb, tc]),\n";
    let reversed = "                mirror_y(within = [tb, tc]),\n                mirror_y(columns = {a: mid}, within = [ta, tb]),\n";
    // Positive control: without `left_to_right(a, c)`, `columns = {c: mid}` is hinted.
    let base = resolved_with(&make(forward, ""), &facts).unwrap();
    assert!(
        base.unpaired.iter().any(|u| {
            u.hint.as_deref().is_some_and(|h| {
                h.contains("columns = {c: mid}") || h.contains("columns = {mid: c}")
            })
        }),
        "expected baseline transitive hint, got {:?}",
        base.unpaired
    );
    // With `left_to_right(a, c)`, pairing `mid` with `c` would contradict `a == mid`
    // transitively, so neither statement order suggests a hint.
    for stmts in [forward, reversed] {
        let v = resolved_with(&make(stmts, "        left_to_right(a, c),\n"), &facts).unwrap();
        assert!(
            v.unpaired.iter().all(|u| u.hint.is_none()),
            "expected no hint when transitive order conflicts, got {:?}",
            v.unpaired
        );
    }
}

#[test]
fn mirror_y_hint_skips_pair_that_breaks_free_end_image_and_checks_multi_pair() {
    let facts = pair_facts();
    // Third-review Finding 3 (`new_hint_breaks_end.stk` and
    // `new_hint_breaks_end_paired.stk`): `t_outn`'s free end relies on `op_c`
    // being unlisted under `mirror_y(nets = schematic())`; suggesting
    // `columns = {op_c: on_c}` would leave that free end with no image.
    let make_end = |sym: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower, rail_l),
                right_end(rail_u, upper, ground, lower, rail_l),
                vss_col := column(net(\"vss\")),
                on_c := column(net(\"outn\"), to = \"top\"),
                bridge := column(net(\"outp\")),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_col),
                extra_top := track(),
                t_outn := track(wire(net(\"outn\"), contacts(upper), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                t_inp := track(w_inp := wire(net(\"inp\"), gate(upper), to = \"left\")),
                ground := rail(net(\"vss\"), vss_col),
                t_inn := track(w_inn := wire(net(\"inn\"), gate(lower), to = \"left\")),
                lower := row(\"M2\", sd = \"down\"),
                t_outp := track(wire(net(\"outp\"), contacts(lower), bridge, free_end(\"right\"))),
                extra_bottom := track(wire(net(\"outp\"), bridge, op_c, to = \"right\")),
                rail_l := rail(net(\"vss\"), vss_col),
            ],
            symmetry = [
                {sym},
            ],
        ),
    ],
    statements = [
        spacing([net(\"outn\")], [net(\"vss\")], times = 30),
    ],
    interface = interface(
        exports = [
            expose(port(\"outn\"), edge_part(on_c, \"top\")),
            expose(port(\"outp\"), edge_part(op_c, \"bottom\")),
            expose(port(\"inp\"), w_inp),
            expose(port(\"inn\"), w_inn),
            expose(port(\"vss\"), ground),
        ],
    ),
)
"
        )
    };
    let v = resolved_with(
        &make_end("mirror_y(nets = {net(\"outn\"): net(\"outp\"), net(\"inp\"): net(\"inn\")})"),
        &facts,
    )
    .unwrap();
    assert!(
        v.unpaired.iter().all(|u| u.hint.is_none()),
        "expected no hint when pairing on_c+op_c breaks t_outp's free end, got {:?}",
        v.unpaired
    );
    let err = resolved_with(
        &make_end(
            "mirror_y(nets = {net(\"outn\"): net(\"outp\"), net(\"inp\"): net(\"inn\")}, columns = {on_c: op_c})",
        ),
        &facts,
    )
    .unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("has no image under a symmetry statement")),
        "expected free-end refusal when op_c+on_c are paired, got {err:?}"
    );

    // Multi-pair joint validation: pairing `(a, b)` alone or `(c, d)` alone is
    // legal, but pairing both together violates `left_to_right(a, c)` + `left_to_right(d, b)`.
    // Neither `pairs_none` nor unpaired hints may suggest both pairs together.
    let multi_pairs_none = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                a := column(net(\"outn\")),
                x_u := column(net(\"outn\"), min_width = 900),
                c := column(net(\"tail\")),
                z_u := column(net(\"tail\"), min_width = 900),
                d := column(net(\"vss\")),
                z_l := column(net(\"vss\")),
                b := column(net(\"outp\")),
                y_l := column(net(\"outp\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"outn\"), a, x_u), wire(net(\"tail\"), c, z_u)),
                tb := track(wire(net(\"vss\"), d, z_l), wire(net(\"outp\"), b, y_l)),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"outn\"): net(\"outp\"), net(\"tail\"): net(\"vss\")}, within = [ta, tb]),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c),
        left_to_right(d, b),
    ],
)
";
    let err = resolved_with(multi_pairs_none, &facts).unwrap_err();
    let pn = err
        .iter()
        .find(|m| m.contains("pairs none"))
        .unwrap_or_else(|| panic!("expected pairs_none diagnostic, got {err:?}"));
    assert!(
        pn.contains("columns = {a: b}") && !pn.contains("c: d"),
        "expected multi-pair pairs_none hint to exclude conflicting second pair, got: {pn}"
    );

    let multi_unpaired = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
                vss_c := column(net(\"inp\")),
                a := column(net(\"outn\")),
                x_u := column(net(\"outn\"), min_width = 900),
                c := column(net(\"tail\")),
                z_u := column(net(\"tail\"), min_width = 900),
                d := column(net(\"vss\")),
                z_l := column(net(\"vss\")),
                b := column(net(\"outp\")),
                y_l := column(net(\"outp\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(
                    wire(net(\"inp\"), vss_c, to = \"left\"),
                    wire(net(\"outn\"), a, x_u),
                    wire(net(\"tail\"), c, z_u),
                ),
                tb := track(
                    wire(net(\"inp\"), vss_c, to = \"left\"),
                    wire(net(\"vss\"), d, z_l),
                    wire(net(\"outp\"), b, y_l),
                ),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"outn\"): net(\"outp\"), net(\"tail\"): net(\"vss\")}, within = [ta, tb]),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c),
        left_to_right(d, b),
    ],
)
";
    let v = resolved_with(multi_unpaired, &facts).unwrap();
    let hints: Vec<&str> = v
        .unpaired
        .iter()
        .filter_map(|u| u.hint.as_deref())
        .collect();
    assert!(
        hints
            .iter()
            .any(|h| h.contains("{a: b}") || h.contains("{b: a}")),
        "expected first compatible pair hinted, got {hints:?}"
    );
    assert!(
        !hints
            .iter()
            .any(|h| h.contains("{c: d}") || h.contains("{d: c}")),
        "expected jointly conflicting second pair excluded from hints, got {hints:?}"
    );
}

#[test]
fn mirror_y_columns_and_left_to_right_defer_cells_pin_only_overlap_to_expansion() {
    let mut facts = cells_facts();
    facts.pdk.layers.insert("m4".to_string());
    facts.pdk.metals.push("m4".to_string());

    // 1. Two m4 columns landing by a via of an `among` over m3 straps on opposite
    //    sides of a `Def::Cells` row: overlap only at the `Def::Cells` row, so
    //    frontend defers height-overlap checking to expansion, while still
    //    keeping `Bound::Columns` for expansion to verify.
    let opposite_via = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"top\"),
                b := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"XC\")),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"outp\"): net(\"outn\")}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let ok = resolved_with(opposite_via, &facts).expect("opposite-side m4-over-m3 should resolve");
    assert!(
        ok.bound
            .iter()
            .any(|b| matches!(b, crate::variant::Bound::Columns { .. })),
        "Bound::Columns must remain so expansion checks placed pin y-ranges"
    );

    // 2. Reversed `left_to_right(b, a)` is also deferred to expansion when `a` and `b`
    //    meet only at `Def::Cells` pin landings.
    let reversed_left_to_right = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"top\"),
                b := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"XC\")),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
        ),
    ],
    statements = [
        left_to_right(b, a),
    ],
)
";
    assert!(
        resolved_with(reversed_left_to_right, &facts).is_ok(),
        "left_to_right(b, a) across cells-pin-only overlap should defer to expansion"
    );

    // 3. Passing strictly through the `Def::Cells` row is still refused in frontend.
    let passing_through = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"top\"),
                b := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
                right_end(stage),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"XC\")),
                t_dn := track(wire(net(\"outp\"), a, to = \"left\"), wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), among(contacts(stage), a), layer = \"m3\"),
                strap(net(\"outn\"), among(contacts(stage), b), layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"outp\"): net(\"outn\")}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = resolved_with(passing_through, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("holds them at one x") && m.contains("overlaps in height")),
        "passing strictly through cells row must be refused in frontend, got {err:?}"
    );

    // 4. Straps with their columns beside the cell, in no `among` with its pins
    //    are still refused in frontend.
    let beside = "layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                right_end(stage),
                a := column(net(\"outp\"), layer = \"m4\", to = \"top\"),
                b := column(net(\"outn\"), layer = \"m4\", to = \"bottom\"),
            ],
            rows = [
                t_up := track(wire(net(\"outp\"), a, to = \"right\")),
                stage := cell(part(\"XC\")),
                t_dn := track(wire(net(\"outn\"), b, to = \"right\")),
            ],
            straps = [
                strap(net(\"outp\"), contacts(stage), a, layer = \"m3\"),
                strap(net(\"outn\"), contacts(stage), b, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"outp\"): net(\"outn\")}, columns = {a: b}),
            ],
        ),
    ],
)
";
    let err = resolved_with(beside, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("holds them at one x") && m.contains("overlaps in height")),
        "straps beside the cells row must still be refused in frontend, got {err:?}"
    );
}
