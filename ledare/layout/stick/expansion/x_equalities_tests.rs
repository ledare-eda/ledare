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
                on_c := column(\"outn\", to = \"top\"),
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                op_c := column(\"outp\", to = \"bottom\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(\"outn\", on_c, contacts(upper, \"outn\"))),
                ground := rail(\"vss\"),
                t_dn := track(wire(\"outp\", contacts(lower, \"outp\"), op_c)),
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
                on_c := column(\"outn\", to = \"top\"),
                left_end(upper, ground, lower),
                op_c := column(\"outp\", to = \"bottom\"),
                right_end(upper, ground, lower),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(\"outn\", on_c, contacts(upper, \"outn\"))),
                ground := rail(\"vss\"),
                t_dn := track(wire(\"outp\", [contacts(lower, \"outp\"), op_c])),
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
                on_c := column(\"outn\", to = \"top\"),
                op_c := column(\"outp\", to = \"bottom\"),
                right_end(wide, ground),
            ],
            rows = [
                t_pin := track(wire(\"tail\", contacts(wide, \"tail\"))),
                wide := row(\"M1 M0\", sd = \"up\"),
                t_up := track(wire(\"outn\", on_c, to = \"right\")),
                t_dn := track(wire(\"outp\", op_c, to = \"right\")),
                narrow := row(\"M9\", sd = \"up\"),
                t_pin2 := track(wire(\"bias\", gate(narrow, \"bias\"))),
                ground := rail(\"vss\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {\"outn\": \"outp\"},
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
                op_c := column(\"outp\", to = \"bottom\"),
                left_end(lower, rail_l),
                right_end(lower, rail_l),
                on_c := column(\"outn\", to = \"top\"),
                vss_c := column(\"vss\"),
            ],
            rows = [
                rail_u := rail(\"vss\", vss_c),
                t_up := track(wire(\"outn\", contacts(upper, \"outn\"), on_c)),
                upper := row(\"M1\", sd = \"up\"),
                ground := rail(\"vss\", vss_c),
                lower := row(\"M2\", sd = \"down\"),
                t_dn := track(wire(\"outp\", op_c, contacts(lower, \"outp\"))),
                rail_l := rail(\"vss\", vss_c),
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
                c := column(\"vss\", to = \"top\"),
                left_end(upper, ground),
                right_end(upper, ground),
                left_end(lower),
                right_end(lower),
                a := column(\"vss\", to = \"bottom\"),
                mid := column(\"vss\"),
                vss_c := column(\"vss\"),
            ],
            rows = [
                t_pin := track(wire(\"inp\", gate(upper, \"inp\"))),
                upper := row(\"M1\", sd = \"down\"),
                tc := track(wire(\"vss\", c, vss_c)),
                tb_u := track(wire(\"vss\", mid, vss_c)),
                ground := rail(\"vss\", vss_c),
                tb_l := track(wire(\"vss\", mid, vss_c)),
                ta := track(wire(\"vss\", a, vss_c)),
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
fn mirror_y_columns_accepts_flush_cell_pin_left_of_direct_and_transitive_and_split_runs() {
    // Re-review Finding 2 (`no_metal_routed_direct.stk`): `a` and `b` stand
    // flush on `XV`'s m3 cell pins so `left_of(a, b, layers = ["m3"])` emits
    // no order in the graph and expansion accepts it.
    let direct = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"mid\", centred_on = contact_set(strips, \"mid\")),
                b := column(\"tail\", centred_on = contact_set(strips, \"tail\")),
                right_end(strips),
                ae := column(\"mid\", to = \"bottom\"),
                be := column(\"tail\", to = \"top\"),
            ],
            rows = [
                strips := cells(\"XV\"),
            ],
            straps = [
                strap(\"mid\", [contacts(strips, \"mid\"), a], ae, layer = \"m3\"),
                strap(\"tail\", [contacts(strips, \"tail\"), b], be, layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {a: b}),
            ],
        ),
    ],
    statements = [
        left_of(a, b, layers = [\"m3\"]),
    ],
)
";
    let ok = expanded(direct);
    assert!(ok.is_ok(), "{ok:?}");

    // Re-review Finding 2 (`no_metal_transitive.stk`): transitive `a == b == c`
    // over flush m3 cell pins with `left_of(a, c, layers = ["m3"])` emits no
    // order and expansion accepts it.
    let transitive = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                a := column(\"mid\", centred_on = contact_set(strips, \"mid\")),
                b := column(\"tail\", centred_on = contact_set(strips, \"tail\")),
                c := column(\"mid\", centred_on = contact_set(strips, \"mid\")),
                right_end(strips),
            ],
            rows = [
                strips := cells(\"XV\"),
            ],
            straps = [
                strap(\"mid\", [contacts(strips, \"mid\"), a], layer = \"m3\"),
                strap(\"mid\", [contacts(strips, \"mid\"), c], layer = \"m3\"),
                strap(\"tail\", [contacts(strips, \"tail\"), b], layer = \"m3\"),
            ],
            symmetry = [
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {a: b}),
                mirror_y(nets = {\"mid\": \"tail\"}, columns = {b: c}),
            ],
        ),
    ],
    statements = [
        left_of(a, c, layers = [\"m3\"]),
    ],
)
";
    let ok = expanded(transitive);
    assert!(ok.is_ok(), "{ok:?}");

    // Positive control: when `a` and `b` rise to `m4` over `m3` straps, they
    // get real m3-m4 vias, so `left_of(a, b, layers = ["m3"])` is emitted and
    // refused.
    let non_flush = direct
        .replace(
            "a := column(\"mid\", centred_on = contact_set(strips, \"mid\")),",
            "a := column(\"mid\", layer = \"m4\", centred_on = contact_set(strips, \"mid\")),",
        )
        .replace(
            "b := column(\"tail\", centred_on = contact_set(strips, \"tail\")),",
            "b := column(\"tail\", layer = \"m4\", centred_on = contact_set(strips, \"tail\")),",
        );
    let err = expanded(&non_flush).unwrap_err();
    assert!(
        err.iter().any(|m| m.contains("`left_of`")),
        "expected refusal when vias exist on m3: {err:?}"
    );

    // Continued upright cell rail pins split `up` into separate vertical runs
    // at X1's and X2's rails; pairing `up`'s top run with `a` and bottom run
    // with `c` alongside `left_of(a, c)` is accepted by both front end and
    // expansion.
    let split = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(\"vss\", layer = \"m1\"),
                right_end(upper, lower),
                a := column(\"vss\", layer = \"m1\", to = \"top\"),
                c := column(\"vss\", layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(\"vss\", a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(\"vss\", up, layer = \"m2\", to = \"right\")),
                upper := cells(\"X1\", turned = {\"X1\": 90}),
                lower := cells(\"X2\", turned = {\"X2\": 90}),
                t_dn := track(wire(\"vss\", up, layer = \"m2\", to = \"right\")),
                tc := track(wire(\"vss\", c, layer = \"m2\", to = \"right\")),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
                strap(\"vss\", [contacts(lower, \"vss\"), up], layer = \"m1\"),
            ],
            symmetry = [
                mirror_y(columns = {up: a}, within = [ta, t_up]),
                mirror_y(columns = {up: c}, within = [t_dn, tc]),
            ],
        ),
    ],
    statements = [
        left_of(a, c),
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
    // `a` and `c` at equal x; `left_of(a, c)` and `left_of(up, a)` are
    // refused in expansion while the diagram without `left_of` expands.
    let make = |stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                d := column(\"vss\"),
                left_end(upper),
                up := column(\"vss\", layer = \"m1\"),
                right_end(upper),
                a := column(\"vss\", layer = \"m1\", to = \"top\"),
                c := column(\"vss\", layer = \"m1\", to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(\"vss\", d, a, layer = \"m2\", to = \"right\")),
                t_up := track(wire(\"vss\", d, up, layer = \"m2\", to = \"right\")),
                upper := cells(\"X1\", turned = {{\"X1\": 90}}),
                t_dn := track(wire(\"vss\", d, up, layer = \"m2\", to = \"right\")),
                tc := track(wire(\"vss\", d, c, layer = \"m2\", to = \"right\")),
            ],
            straps = [
                strap(\"vss\", [contacts(upper, \"vss\"), up], layer = \"m1\"),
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
    assert!(ok.is_ok(), "control without left_of should expand: {ok:?}");

    let err_ac = expanded(&make("        left_of(a, c),\n")).unwrap_err();
    assert!(
        err_ac
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(a, c)")),
        "expected refusal for left_of(a, c), got {err_ac:?}"
    );

    let err_ua = expanded(&make("        left_of(up, a),\n")).unwrap_err();
    assert!(
        err_ua
            .iter()
            .any(|m| m.contains("held at equal x by `mirror_y`") && m.contains("left_of(up, a)")),
        "expected refusal for left_of(up, a), got {err_ua:?}"
    );
}
