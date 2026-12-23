// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the axis height that a `mirror_y` takes from its `about` track.

use crate::expand::fixtures::expanded;

#[test]
fn free_mirror_y_about_track_anchors_single_run_and_refuses_ambiguous() {
    // Finding 2 (passing): `about = t_mid` has one straight wire whose net is
    // unpaired (`inp` with `nets = {net("inp"): net("inn")}`), so expansion anchors the
    // free centre to a node of `t_mid` via `(anchor, anchor)`.
    let anchored = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, ground, lower),
                right_end(upper, ground, lower),
                vss_c := column(net(\"vss\")),
                a := column(net(\"vss\")),
                c := column(net(\"vss\")),
            ],
            rows = [
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"vss\"), vss_c, a)),
                t_mid := track(wire(net(\"inp\"), gate(upper), to = \"left\")),
                tc := track(wire(net(\"vss\"), vss_c, c)),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"inp\"): net(\"inn\")},
                    columns = {a: c},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found = expanded(anchored).expect("expanded");
    let graph = found.graph.as_option().expect("graph");
    let corr = &graph.correspondences[0];
    assert!(
        corr.pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring free centre to `t_mid`: {:?}",
        corr.pairs
    );
    // Finding 3 (`legacy_about_one`): a plain `mirror_y` (without `columns`)
    // naming `about = t_mid` with one unpaired straight wire also anchors the
    // free centre to `t_mid`.
    let plain_about = "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower),
                right_end(rail_u, upper, ground, lower),
                vss_c := column(net(\"vss\")),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_c),
                upper := row(\"M1\", sd = \"up\"),
                ta := track(wire(net(\"vss\"), vss_c, layer = \"m4\", to = \"right\")),
                t_mid := track(wire(net(\"inp\"), gate(upper), to = \"left\")),
                tc := track(wire(net(\"vss\"), vss_c, layer = \"m4\", to = \"right\")),
                ground := rail(net(\"vss\"), vss_c),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"inp\"): net(\"inn\")},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found_plain = expanded(plain_about).expect("plain about expanded");
    let plain_corr = &found_plain
        .graph
        .as_option()
        .expect("graph")
        .correspondences[0];
    assert!(
        plain_corr
            .pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring free centre to `t_mid` in plain mirror_y: {:?}",
        plain_corr.pairs
    );
    // Finding 3 (`legacy_about_two`): `about = t_mid` holds two separate wires
    // (which Stick does not hold at one height), so its drawn height is
    // ambiguous and refused.
    let multi_wire = plain_about.replace(
        "t_mid := track(wire(net(\"inp\"), gate(upper), to = \"left\")),",
        "t_mid := track(wire(net(\"inp\"), gate(upper), to = \"left\"), wire(net(\"outn\"), contacts(upper), layer = \"m3\", to = \"right\")),",
    );
    let err = expanded(&multi_wire).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("separate horizontal runs") && m.contains("ambiguous")),
        "{err:?}"
    );
    // Finding 2 (empty): `about = t_mid` draws no wire at all -> refused.
    let empty_about = anchored.replace(
        "t_mid := track(wire(net(\"inp\"), gate(upper), to = \"left\")),",
        "t_mid := track(),",
    );
    let err = expanded(&empty_about).unwrap_err();
    assert!(err.iter().any(|m| m.contains("draws no wire")), "{err:?}");
    // Single continued horizontal rail pin split into two `made.runs`
    // (`.left_end` and `.right_end` on the same rail `source`): both runs share
    // one height in the graph, so `about` collapses them to one component and
    // anchors cleanly.
    let continued_rail = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
                a := column(net(\"outn\"), to = \"top\"),
                c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                ta := track(wire(net(\"outn\"), a, layer = \"m2\", to = \"right\")),
                t_mid := track(
                    wire(net(\"vss\"), contacts(stages), layer = \"m1\", to = [\"left\", \"right\"]),
                ),
                tc := track(wire(net(\"outp\"), c, layer = \"m2\", to = \"right\")),
                stages := cell(part(\"X1\")),
            ],
            symmetry = [
                mirror_y(
                    nets = {net(\"outn\"): net(\"outp\"), net(\"vss\"): net(\"tail\")},
                    columns = {a: c},
                    within = [ta, tc],
                    about = t_mid,
                ),
            ],
        ),
    ],
)
";
    let found_rail = expanded(continued_rail).expect("continued rail about expanded");
    let rail_corr = &found_rail.graph.as_option().expect("graph").correspondences[0];
    assert!(
        rail_corr
            .pairs
            .iter()
            .any(|p| p.first == p.second && p.first.starts_with("t_mid.")),
        "expected self-pair anchoring continued horizontal rail `t_mid`: {:?}",
        rail_corr.pairs
    );
}

#[test]
fn free_mirror_y_about_track_honors_zero_gap_y_constraint() {
    // Third-review Finding 1 (`new_about_zero_gap.stk`): two unmatched wires
    // on `about = t_inp` held at one height by `max_centre_distance(av, bv, 0)` collapse
    // into one height component and anchor cleanly; a non-zero gap or missing
    // gap is still refused.
    let make = |gap_stmt: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(rail_u, upper, ground, lower),
                right_end(rail_u, upper, ground, lower),
                vss_col := column(net(\"vss\")),
                inp_c := column(net(\"inp\"), layer = \"m3\"),
                op_c := column(net(\"outp\")),
                on_c := column(net(\"outn\")),
            ],
            rows = [
                rail_u := rail(net(\"vss\"), vss_col),
                upper := row(\"M1\", sd = \"up\"),
                ta := track(
                    wire(net(\"outp\"), op_c, to = \"right\"),
                    wire(net(\"vss\"), vss_col, layer = \"m4\", to = \"right\"),
                ),
                t_inp := track(
                    wire(net(\"inp\"), gate(upper), av := via(inp_c), to = \"left\"),
                    wire(net(\"outp\"), bv := via(op_c), layer = \"m3\", to = \"right\"),
                ),
                tc := track(
                    wire(net(\"outn\"), on_c, to = \"right\"),
                    wire(net(\"vss\"), vss_col, layer = \"m4\", to = \"right\"),
                ),
                ground := rail(net(\"vss\"), vss_col),
                lower := row(\"M2\", sd = \"down\"),
            ],
            symmetry = [
                mirror_y(
                    nets = {{net(\"outp\"): net(\"outn\"), net(\"inp\"): net(\"inn\")}},
                    within = [ta, tc],
                    about = t_inp,
                ),
            ],
        ),
    ],
    statements = [
{gap_stmt}        spacing([net(\"outp\")], [net(\"vss\")], times = 30),
    ],
)
"
        )
    };
    let found = expanded(&make("        max_centre_distance(av, bv, 0),\n"))
        .expect("zero-gap about track should expand");
    let corr = &found.graph.as_option().expect("graph").correspondences[0];
    assert!(
        corr.pairs.iter().any(|p| p.first == p.second
            && (p.first.starts_with("t_inp.") || p.first == "av" || p.first == "bv")),
        "expected self-pair anchoring free centre to `t_inp`: {:?}",
        corr.pairs
    );
    for (gap_stmt, strip_labels) in [
        ("        max_centre_distance(av, bv, 10),\n", false),
        ("", true),
    ] {
        let mut src = make(gap_stmt);
        if strip_labels {
            src = src
                .replace("av := via(inp_c)", "inp_c")
                .replace("bv := via(op_c)", "op_c");
        }
        let err = expanded(&src).unwrap_err();
        assert!(
            err.iter()
                .any(|m| m.contains("separate horizontal runs") && m.contains("ambiguous")),
            "expected ambiguity refusal for gap_stmt={gap_stmt:?}, got {err:?}"
        );
    }
}
