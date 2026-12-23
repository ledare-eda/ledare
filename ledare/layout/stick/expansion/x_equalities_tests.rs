// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of columns that a `mirror_y` holds at one x against the placed ends
//! of the bands and the written left-to-right orders.

use crate::expand::fixtures::expanded;

#[test]
fn mirror_y_columns_ends_as_placed_checks_paired_band_sides() {
    // Opposite sides of separate equal-width bands (`Left(upper)` and
    // `Right(lower)`) are refused by `ends_as_placed`.
    let opposite = "layout(
    frames = [
        frame(
            columns = [
                on_c := column(net(\"outn\"), to = \"top\"),
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                ground := rail(net(\"vss\")),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let err = expanded(opposite).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
    // `Left(upper)` with `Within(lower)` on equal-width bands is also refused.
    let left_within = "layout(
    frames = [
        frame(
            columns = [
                on_c := column(net(\"outn\"), to = \"top\"),
                left_end(upper, ground, lower),
                op_c := column(net(\"outp\"), to = \"bottom\"),
                right_end(upper, ground, lower),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                ground := rail(net(\"vss\")),
                t_dn := track(wire(net(\"outp\"), among(contacts(lower), op_c))),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let err = expanded(left_within).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
    // On unequal-width bands (`M1 M0` wide vs `M9` narrow), `Within(wide)`
    // with `Right(narrow)` has a valid x range and succeeds.
    let unequal = "layout(
    frames = [
        frame(
            columns = [
                left_end(wide, narrow, ground),
                right_end(narrow),
                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
                right_end(wide, ground),
            ],
            rows = [
                t_pin := track(wire(net(\"tail\"), contacts(wide))),
                wide := row(\"M1 M0\", sd = \"up\"),
                t_up := track(wire(net(\"outn\"), on_c, to = \"right\")),
                t_dn := track(wire(net(\"outp\"), op_c, to = \"right\")),
                narrow := row(\"M9\", sd = \"up\"),
                t_pin2 := track(wire(net(\"bias\"), gate(narrow))),
                ground := rail(net(\"vss\")),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"outn\"): net(\"outp\")},
                    columns = {on_c: op_c},
                    within = [t_up, t_dn],
                ),
            ],
        ),
    ],
)
";
    let ok = expanded(unequal);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_allows_ineffective_pair_despite_placed_band_ends() {
    // Reproduces Finding 4 in expansion (`unmatched_placed.stk`): separate
    // equal-width bands place `op_c` left of `lower` and `on_c` right of
    // `upper`, which would conflict if `on_c` and `op_c` shared x, but `within`
    // excludes edges and `t_dn` reverses the join order so no pair equates
    // them. Expansion must accept it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground),
                right_end(rail_u, upper, ground),
                op_c := column(net(\"outp\"), to = \"bottom\"),
                left_end(lower, rail_l),
                right_end(lower, rail_l),
                on_c := column(net(\"outn\"), to = \"top\"),
                vss_c := column(net(\"vss\")),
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
    let ok = expanded(text);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_refuses_transitive_placed_band_end_conflict() {
    // Finding 5 in expansion: `c == mid` (statement 1) and `mid == a`
    // (statement 2) put `c`, `mid`, and `a` in one x-equality class (bridged
    // along `mid`'s vertical run between `tb_u` and `tb_l`). `c` stands left
    // of `upper` and `a` right of `lower` (separate equal-width bands, so the
    // front end accepts it, and expansion's `check_x_equalities` refuses it).
    let text = "layout(
    frames = [
        frame(
            columns = [
                c := column(net(\"vss\"), to = \"top\"),
                left_end(upper, ground),
                right_end(upper, ground),
                left_end(lower),
                right_end(lower),
                a := column(net(\"vss\"), to = \"bottom\"),
                mid := column(net(\"vss\")),
                vss_c := column(net(\"vss\")),
            ],
            rows = [
                t_pin := track(wire(net(\"inp\"), gate(upper))),
                upper := row(\"M1\", sd = \"down\"),
                tc := track(wire(net(\"vss\"), c, vss_c)),
                tb_u := track(wire(net(\"vss\"), mid, vss_c)),
                ground := rail(net(\"vss\"), vss_c),
                tb_l := track(wire(net(\"vss\"), mid, vss_c)),
                ta := track(wire(net(\"vss\"), a, vss_c)),
                lower := row(\"M2\", sd = \"up\"),
            ],
            symmetry = [
                mirror_y(columns = {c: mid}, within = [tc, tb_u]),
                mirror_y(columns = {mid: a}, within = [tb_l, ta]),
            ],
        ),
    ],
)
";
    let err = expanded(text).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("held at one x by `mirror_y`")
            && m.contains("no place lies between them")),
        "{err:?}"
    );
}

#[test]
fn mirror_y_columns_on_flush_cell_pins_take_no_left_to_right_and_split_runs_do() {
    // Re-review Finding 2 (`no_metal_routed_direct.stk`): `a` and `b` stand
    // flush on `XV`'s m3 cell pins so `left_to_right(a, b, layers = ["m3"])` holds
    // nothing, which the expansion alone knows and refuses it for.
    let direct = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(net(\"mid\"), centred_on = contact_set(strips, net(\"mid\"))),
                b := column(net(\"tail\"), centred_on = contact_set(strips, net(\"tail\"))),
                right_end(strips),
                ae := column(net(\"mid\"), to = \"bottom\"),
                be := column(net(\"tail\"), to = \"top\"),
            ],
            rows = [
                strips := cell(part(\"XV\")),
            ],
            straps = [
                strap(net(\"mid\"), among(contacts(strips), a), ae, layer = \"m3\"),
                strap(net(\"tail\"), among(contacts(strips), b), be, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"mid\"): net(\"tail\")}, columns = {a: b}),
            ],
        ),
    ],
    statements = [
        left_to_right(a, b, layers = [\"m3\"]),
    ],
)
";
    let nothing = |text: &str, two: &str| {
        let err = expanded(text).unwrap_err();
        assert!(
            err.len() == 1
                && err[0].contains(&format!("nothing holds {two} in order"))
                && err[0].contains("no metal of its own"),
            "{err:?}"
        );
    };
    nothing(direct, "`a` and `b`");
    let unordered = direct.replace("        left_to_right(a, b, layers = [\"m3\"]),\n", "");
    let ok = expanded(&unordered);
    assert!(ok.is_ok(), "{ok:?}");

    // Re-review Finding 2 (`no_metal_transitive.stk`): transitive `a == b == c`
    // over flush m3 cell pins with `left_to_right(a, c, layers = ["m3"])` holds
    // nothing either.
    let transitive = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(net(\"mid\"), centred_on = contact_set(strips, net(\"mid\"))),
                b := column(net(\"tail\"), centred_on = contact_set(strips, net(\"tail\"))),
                c := column(net(\"mid\"), centred_on = contact_set(strips, net(\"mid\"))),
                right_end(strips),
            ],
            rows = [
                strips := cell(part(\"XV\")),
            ],
            straps = [
                strap(net(\"mid\"), among(contacts(strips), a), layer = \"m3\"),
                strap(net(\"mid\"), among(contacts(strips), c), layer = \"m3\"),
                strap(net(\"tail\"), among(contacts(strips), b), layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {net(\"mid\"): net(\"tail\")}, columns = {a: b}),
                mirror_y(nets = {net(\"mid\"): net(\"tail\")}, columns = {b: c}),
            ],
        ),
    ],
    statements = [
        left_to_right(a, c, layers = [\"m3\"]),
    ],
)
";
    nothing(transitive, "`a` and `c`");

    // Positive control: when `a` and `b` rise to `m4` over `m3` straps, they
    // get real m3-m4 vias, so `left_to_right(a, b, layers = ["m3"])` is emitted and
    // refused.
    let non_flush = direct
        .replace(
            "a := column(net(\"mid\"), centred_on = contact_set(strips, net(\"mid\"))),",
            "a := column(net(\"mid\"), layer = \"m4\", centred_on = contact_set(strips, net(\"mid\"))),",
        )
        .replace(
            "b := column(net(\"tail\"), centred_on = contact_set(strips, net(\"tail\"))),",
            "b := column(net(\"tail\"), layer = \"m4\", centred_on = contact_set(strips, net(\"tail\"))),",
        );
    let err = expanded(&non_flush).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("`left_to_right`")),
        "expected refusal when vias exist on m3: {err:?}"
    );

    // Continued upright cell rail pins split `up` into separate vertical runs
    // at X1's and X2's rails; pairing `up`'s top run with `a` and bottom run
    // with `c` alongside `left_to_right(a, c)` is accepted by both front end and
    // expansion.
    let split = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(net(\"vss\"), layer = \"m1\"),
                right_end(upper, lower),
                a := column(net(\"vss\"), layer = \"m1\", to = \"top\"),
                c := column(net(\"vss\"), layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(net(\"vss\"), a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(net(\"vss\"), up, layer = \"m2\", to = \"right\")),
                upper := cell(part(\"X1\"), turned = 90),
                lower := cell(part(\"X2\"), turned = 90),
                t_dn := track(wire(net(\"vss\"), up, layer = \"m2\", to = \"right\")),
                tc := track(wire(net(\"vss\"), c, layer = \"m2\", to = \"right\")),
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
    let ok = expanded(split);
    assert!(ok.is_ok(), "{ok:?}");
}

#[test]
fn mirror_y_columns_refuses_contradiction_across_same_rail_vertical_continuations() {
    // Third-review Finding 2 (`new_split_contradiction_connected.stk`,
    // `new_split_control_connected.stk`, `new_split_direct_order.stk`):
    // opposite vertical continuations of one upright cell rail share that
    // rail's centre x, so pairing `up` with `a` above and `c` below holds
    // `a` and `c` at equal x; `left_to_right(a, c)` and `left_to_right(up, a)` are
    // refused in expansion while the diagram without `left_to_right` expands.
    let make = |stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                d := column(net(\"vss\")),
                left_end(upper),
                up := column(net(\"vss\"), layer = \"m1\"),
                right_end(upper),
                a := column(net(\"vss\"), layer = \"m1\", to = \"top\"),
                c := column(net(\"vss\"), layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(net(\"vss\"), d, a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(net(\"vss\"), d, up, layer = \"m2\", to = \"right\")),
                upper := cell(part(\"X1\"), turned = 90),
                t_dn := track(wire(net(\"vss\"), d, up, layer = \"m2\", to = \"right\")),
                tc := track(wire(net(\"vss\"), d, c, layer = \"m2\", to = \"right\")),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(upper), up), layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {{up: a}}, within = [ta, t_up]),
                mirror_y(columns = {{up: c}}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
{stmt}    ],
)
"
        )
    };
    let ok = expanded(&make(""));
    assert!(
        ok.is_ok(),
        "control without left_to_right should expand: {ok:?}"
    );

    let err_ac = expanded(&make("        left_to_right(a, c),\n")).unwrap_err();
    assert!(
        err_ac
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`")
                && m.contains("left_to_right(a, c)")),
        "expected refusal for left_to_right(a, c), got {err_ac:?}"
    );

    let err_ua = expanded(&make("        left_to_right(up, a),\n")).unwrap_err();
    assert!(
        err_ua
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`")
                && m.contains("left_to_right(up, a)")),
        "expected refusal for left_to_right(up, a), got {err_ua:?}"
    );
}
