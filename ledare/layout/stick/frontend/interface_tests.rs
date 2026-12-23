// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for Stick `interface(...)`, `expose(...)`, `site(...)`,
//! `only_sites`/`without_sites`, line expressions and `line_at` that run
//! several pieces: round-trip formatting, live-label preservation through
//! track edits, and what an authored access is to the symmetry statements
//! and to `shield`. Those of the interface's own checks are beside them, in
//! checks/.

use crate::tests::fixtures::{resolve_text, schema, simple_facts};
use crate::*;

#[test]
fn format_round_trips_full_interface_lines_filters_and_labels() {
    let text = r#"layout(
    frames = [
        f_left := frame(
            columns = [
                left_end(vdd_rail),
                c_out := column(net("out"), to = ["top", "bottom"]),
                right_end(vdd_rail),
            ],
            rows = [
                vdd_rail := rail(net("vdd"), c_out),
                r_cells := cells("X1 X2"),
                t_out := track(
                    w_out := wire(
                        net("out"),
                        [
                            contacts(r_cells, only_sites = ["b", "a"]),
                            c_out,
                        ],
                        layer = "m2",
                    ),
                ),
                t_alt := track(
                    w_alt := wire(
                        net("out"),
                        [
                            contacts(
                                r_cells,
                                only = [site(pin("X2.out"), key = "r"), pin("X1.out"), site(pin("X1.out"), key = "p")],
                            ),
                            c_out,
                        ],
                        layer = "m2",
                    ),
                ),
            ],
            symmetry = [
                sym_x := mirror_x(columns = {c_out: c_out}),
            ],
        ),
        f_right := frame(
            columns = [
                left_end(r_vss),
                c_vss := column(net("vss")),
                right_end(r_vss),
            ],
            rows = [
                r_vss := rail(net("vss"), c_vss),
                r_other := cell(part("X3")),
            ],
        ),
    ],
    statements = [
        align_lines(landmark_of(part("X1"), "sig"), landmark_of(r_other, "sig")),
        line_at(midline(c_out), x = 0),
    ],
    interface = interface(
        ports = [
            expose(port("vdd"), union(vdd_rail, site(pin("X1.vdd"), key = "top"))),
            expose(
                port("out"),
                sites = {
                    "left": edge_part(w_out, "left"),
                    "right": run_at_end(w_alt, "right"),
                    "probe": site(pin("X2.out"), key = "probe"),
                },
                optional_sites = ["probe"],
            ),
            expose(port("vss"), r_vss),
        ],
        landmarks = {
            "mid_x": axis(sym_x),
            "rail_mid": midline(vdd_rail, r_vss),
            "child_sig": landmark_of(part("X1"), "sig"),
        },
        guarantees = [
            abut("left", "right"),
            line_at(landmark("mid_x"), x = 0),
        ],
        requires_from_parent = [
            connect(port("out"), any_of = ["left", "right"]),
        ],
    ),
)
"#;
    let formatted1 = format(text).expect("formats cleanly");
    let formatted2 = format(&formatted1).expect("idempotent format");
    assert_eq!(formatted1, formatted2);
    // Verify canonical sorting of `only` (by pin then site name) and `only_sites`.
    assert!(
        formatted1.contains("only_sites = [\"a\", \"b\"]"),
        "expected sorted only_sites:\n{formatted1}"
    );
    assert!(
        formatted1.contains("pin(\"X1.out\"),"),
        "expected canonical only list:\n{formatted1}"
    );
    assert!(formatted1.contains("sym_x := mirror_x("), "{formatted1}");
    assert!(formatted1.contains("align_lines("), "{formatted1}");
    assert!(
        formatted1.contains("interface = interface("),
        "{formatted1}"
    );
}

#[test]
fn track_edit_keeps_interface_and_line_labels_live() {
    let text = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(top_rail),
                c_a := column(net("a")),
                c_b := column(net("b")),
                right_end(top_rail),
            ],
            rows = [
                top_rail := rail(net("vdd"), c_a),
                t_a := track(w_a := wire(net("a"), [c_a], layer = "m2")),
                t_b := track(w_b := wire(net("b"), [c_b], layer = "m2")),
            ],
        ),
    ],
    statements = [
        line_at(midline(w_a), y = 100),
    ],
    interface = interface(
        ports = [
            expose(port("vdd"), top_rail),
            expose(port("a"), w_a),
            expose(port("b"), w_b),
        ],
        landmarks = {
            "a_mid": midline(w_a),
            "ab_mid": midline(w_a, w_b),
        },
        guarantees = [
            line_at(landmark("a_mid"), y = 100),
        ],
    ),
)
"#;
    let doc = read(text, &schema()).expect("reads");
    let edited = apply(
        &doc,
        &Edit::Move {
            track: "t_b".into(),
            to: Place::Above("t_a".into()),
        },
    )
    .expect("track move succeeds");
    let printed = print(&edited);
    assert!(printed.contains("w_a := wire"), "{printed}");
    assert!(printed.contains("w_b := wire"), "{printed}");
    assert!(printed.contains("expose(port(\"a\"), w_a)"), "{printed}");
    assert!(printed.contains("midline(w_a, w_b)"), "{printed}");
    let pos_b = printed.find("t_b := track").unwrap();
    let pos_a = printed.find("t_a := track").unwrap();
    assert!(pos_b < pos_a, "t_b moved above t_a:\n{printed}");
}

#[test]
fn landmark_line_at_and_legacy_mixing_static_checks() {
    let facts = simple_facts(&["vdd"], &[]);

    // 1. Unknown landmark rejected.
    let unknown_lm = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    interface = interface(
        ports = [expose(port("vdd"), r)],
        guarantees = [line_at(landmark("nope"), y = 0)],
    ),
)
"#;
    let errs = resolve_text(unknown_lm, &facts).expect_err("unknown landmark must fail");
    assert!(errs.join("\n").contains("nope"), "{errs:?}");

    // 2. Cyclic landmark rejected.
    let cyclic_lm = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    interface = interface(
        ports = [expose(port("vdd"), r)],
        landmarks = {
            "a": landmark("b"),
            "b": landmark("a"),
        },
    ),
)
"#;
    let errs = resolve_text(cyclic_lm, &facts).expect_err("cyclic landmark must fail");
    assert!(errs.join("\n").to_lowercase().contains("cycl"), "{errs:?}");

    // 3. Anonymous `line_at(midline(r), y = 0)` in `guarantees` rejected suggesting `landmarks`,
    //    while local `line_at(midline(r), y = 0)` in `statements` succeeds!
    let anon_guarantee = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    interface = interface(
        ports = [expose(port("vdd"), r)],
        guarantees = [line_at(midline(r), y = 0)],
    ),
)
"#;
    let errs =
        resolve_text(anon_guarantee, &facts).expect_err("anonymous guarantee line_at must fail");
    assert!(errs.join("\n").contains("landmark"), "{errs:?}");

    let local_ok = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    statements = [line_at(midline(r), y = 0)],
    interface = interface(
        ports = [expose(port("vdd"), r)],
    ),
)
"#;
    resolve_text(local_ok, &facts).expect("local anonymous line_at succeeds");

    // 4. Bare string in line position rejected.
    let bare_str = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    statements = [line_at("r", y = 0)],
    interface = interface(
        ports = [expose(port("vdd"), r)],
    ),
)
"#;
    let errs = resolve_text(bare_str, &facts).expect_err("bare string in line position must fail");
    assert!(!errs.is_empty());

    // 5. Supplying both `x` and `y` in `line_at` rejected.
    let both_xy = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    statements = [line_at(midline(r), x = 0, y = 0)],
    interface = interface(
        ports = [expose(port("vdd"), r)],
    ),
)
"#;
    let errs = resolve_text(both_xy, &facts).expect_err("both x and y must fail");
    assert!(!errs.is_empty());

    // 6. Retired legacy syntax (`pin =`, `pass_through(...)`, `align_axes(...)`,
    //    and standalone `abut(...)` in `statements`) is rejected cleanly.
    let retired_pin = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd"), pin = "vdd"), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    interface = interface(
        ports = [expose(port("vdd"), r)],
    ),
)
"#;
    let errs = resolve_text(retired_pin, &facts).expect_err("retired pin= must fail");
    assert!(errs.join("\n").contains("pin"), "{errs:?}");

    let retired_pass_through = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), right_end(r)],
            rows = [r := cell(part("X1"))],
        ),
    ],
    statements = [pass_through(r)],
)
"#;
    let errs = read(retired_pass_through, &schema())
        .expect_err("retired pass_through must fail")
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(errs.join("\n").contains("pass_through"), "{errs:?}");

    let retired_align_axes = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    statements = [align_axes(r, r)],
)
"#;
    let errs = read(retired_align_axes, &schema())
        .expect_err("retired align_axes must fail")
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(errs.join("\n").contains("align_axes"), "{errs:?}");

    let retired_standalone_abut = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column(net("vdd")), right_end(r)],
            rows = [r := rail(net("vdd"), c)],
        ),
    ],
    statements = [abut("top")],
)
"#;
    let errs = read(retired_standalone_abut, &schema())
        .expect_err("retired standalone abut must fail")
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(errs.join("\n").contains("abut"), "{errs:?}");
}

#[test]
fn static_site_filter_checks_reject_empty_duplicate_and_mutually_exclusive() {
    let facts = simple_facts(&["out"], &[("X1", &[("out", "out")])]);
    let wrap = |filter: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [c := column(net("out"))],
            rows = [
                r := cell(part("X1")),
                track(wire(net("out"), [contacts(r, {filter}), c], layer = "m2")),
            ],
        ),
    ],
)
"#
        )
    };
    for bad in [
        "only_sites = []",
        "without_sites = []",
        "only_sites = [\"a\", \"a\"]",
        "only = [pin(\"X1.out\")], only_sites = [\"a\"]",
        "only_sites = [\"a\"], without_sites = [\"b\"]",
    ] {
        let errs = resolve_text(&wrap(bad), &facts)
            .expect_err(&format!("expected filter error for `{bad}`"));
        assert!(!errs.is_empty(), "{bad}");
    }
}

#[test]
fn authored_interface_pins_preserve_symmetry_checks_across_columns_wires_rails_and_straps() {
    use circuit_rust_proto::ledare::module;

    let make_diff_facts = || -> Facts {
        let mut facts = simple_facts(&["outn", "outp", "inn", "inp", "vdd", "vss"], &[]);
        if let Some(module::Body::Netlist(nl)) = &mut facts.module.body {
            nl.nets.push("tail".into());
        }
        for (inst, d, g, s, b) in [
            ("M1", "outn", "inn", "tail", "vss"),
            ("M2", "outp", "inp", "tail", "vss"),
        ] {
            facts.devices.insert(
                inst.to_string(),
                Device {
                    kind: DeviceKind::Mosfet,
                    terminals: [
                        ("d".into(), d.into()),
                        ("g".into(), g.into()),
                        ("s".into(), s.into()),
                        ("b".into(), b.into()),
                    ]
                    .into_iter()
                    .collect(),
                },
            );
        }
        facts
    };

    let facts = make_diff_facts();

    // 1. Columns: whole column `a` vs top-edge `edge_part(b, "top")` under `mirror_x`
    //    reports unmatched pin ends on `a`/`t2` and `b`/`t1`, matching legacy `pin = True`/`pin = "top"`.
    let column_diagram = |outn_expr: &str, outp_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), {outn_expr}),
            expose(port("outp"), {outp_expr}),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                left_end(top, pair, bottom),
                a := column(net("outn"), to = "top"),
                b := column(net("outp"), to = "top"),
                right_end(top, pair, bottom),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    wire(net("outn"), [contacts(pair), a]),
                    wire(net("outp"), [contacts(pair), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t2 := track(
                    wire(net("outn"), a),
                    wire(net("outp"), b),
                ),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp"), net("inn"): net("inp")}}, columns = {{a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_col = resolve_text(&column_diagram("a", "edge_part(b, \"top\")"), &facts)
        .expect("check resolves with unpaired points");
    let unpaired_col: Vec<&str> = asym_col.unpaired.iter().map(|u| u.point.as_str()).collect();
    assert!(
        unpaired_col
            .iter()
            .any(|p| p.contains("`a`") && p.contains("`t2`")),
        "expected unmatched pin end at a/t2: {unpaired_col:?}"
    );
    assert!(
        unpaired_col
            .iter()
            .any(|p| p.contains("`b`") && p.contains("`t1`")),
        "expected unmatched pin end at b/t1: {unpaired_col:?}"
    );

    // Symmetric column exports (`a` + `b`, `edge_part(a, "top")` + `edge_part(b, "top")`,
    // and `between_joins(a, t1, t2)` + `between_joins(b, t1, t2)`) have zero unpaired points.
    for (ln, lp) in [
        ("a", "b"),
        ("edge_part(a, \"top\")", "edge_part(b, \"top\")"),
        ("between_joins(a, t1, t2)", "between_joins(b, t1, t2)"),
    ] {
        let sym = resolve_text(&column_diagram(ln, lp), &facts).expect("symmetric column resolves");
        assert!(
            sym.unpaired.is_empty(),
            "symmetric ({ln}, {lp}) must have no unpaired points: {:?}",
            sym.unpaired
        );
    }

    // 2. Wires: whole wire `w1n` vs `edge_part(w1p, "right")` reports unmatched wire pin ends;
    //    symmetric `edge_part(w1n, "left")` and `edge_part(w1p, "right")` have none.
    let wire_diagram = |outn_expr: &str, outp_expr: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), {outn_expr}),
            expose(port("outp"), {outp_expr}),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                a := column(net("outn")),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column(net("outp")),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, contacts(pair), to = "left"),
                    w1p := wire(net("outp"), contacts(pair), b, to = "right"),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp"), net("inn"): net("inp")}}, columns = {{a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_wire = resolve_text(&wire_diagram("w1n", "edge_part(w1p, \"right\")"), &facts)
        .expect("wire check resolves");
    assert!(
        !asym_wire.unpaired.is_empty(),
        "whole wire vs edge_part partner must report unpaired pin ends"
    );
    let sym_wire = resolve_text(
        &wire_diagram("edge_part(w1n, \"left\")", "edge_part(w1p, \"right\")"),
        &facts,
    )
    .expect("symmetric wire resolves");
    assert!(
        sym_wire.unpaired.is_empty(),
        "symmetric wire edge_parts must have no unpaired points: {:?}",
        sym_wire.unpaired
    );

    // 3. Rails: `run_at_end(top, "left")` without mirrored right export reports unmatched left edge;
    //    `run_at_end(top, "left")` paired with `edge_part(top, "right")` (with outer columns) also
    //    reports unmatched column pin end; symmetric `run_at_end` on both sides passes cleanly.
    let rail_diagram = |vdd_port: &str, reqs: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), a),
            expose(port("outp"), b),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            {vdd_port},
            expose(port("vss"), bottom),
        ],
        {reqs}
    ),
    frames = [
        frame(
            columns = [
                vl := column(net("vdd")),
                in_a := column(net("inn"), to = "bottom"),
                left_end(top, pair, bottom),
                a := column(net("outn"), to = "top"),
                b := column(net("outp"), to = "top"),
                right_end(top, pair, bottom),
                in_b := column(net("inp"), to = "bottom"),
                vr := column(net("vdd")),
            ],
            rows = [
                top := rail(net("vdd"), vl, vr, to = ["left", "right"]),
                t1 := track(
                    wire(net("outn"), [contacts(pair), a]),
                    wire(net("outp"), [contacts(pair), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp"), net("inn"): net("inp")}}, columns = {{vl: vr, a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_rail_one = resolve_text(
        &rail_diagram("expose(port(\"vdd\"), run_at_end(top, \"left\"))", ""),
        &facts,
    )
    .expect("one-sided rail resolves");
    assert!(
        asym_rail_one
            .unpaired
            .iter()
            .any(|u| u.point.contains("left edge")),
        "one-sided run_at_end must flag unmatched left edge: {:?}",
        asym_rail_one.unpaired
    );
    let asym_rail_mix = resolve_text(
        &rail_diagram(
            "expose(port(\"vdd\"), sites = {\"l\": run_at_end(top, \"left\"), \"r\": edge_part(top, \"right\")})",
            "requires_from_parent = [connect(port(\"vdd\"), all_sites = True)],",
        ),
        &facts,
    )
    .expect("mixed run_at_end / edge_part resolves");
    assert!(
        asym_rail_mix
            .unpaired
            .iter()
            .any(|u| u.point.contains("`vr`")),
        "run_at_end vs edge_part with outer column must flag unmatched pin end at vr: {:?}",
        asym_rail_mix.unpaired
    );
    let sym_rail = resolve_text(
        &rail_diagram(
            "expose(port(\"vdd\"), sites = {\"l\": run_at_end(top, \"left\"), \"r\": run_at_end(top, \"right\")})",
            "requires_from_parent = [connect(port(\"vdd\"), all_sites = True)],",
        ),
        &facts,
    )
    .expect("symmetric rail run_at_end resolves");
    assert!(
        sym_rail.unpaired.is_empty(),
        "symmetric rail run_at_end must have no unpaired points: {:?}",
        sym_rail.unpaired
    );

    // 4. Horizontal straps: whole strap `s_l` vs unexported partner flags unmatched strap pin ends,
    //    while symmetric straps pass cleanly.
    let strap_diagram = |vdd_port: &str, reqs: &str, label_sr: bool| {
        let sr = if label_sr {
            r#"s_r := strap(net("vdd"), top, vr, layer = "m2")"#
        } else {
            r#"strap(net("vdd"), top, vr, layer = "m2")"#
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), a),
            expose(port("outp"), b),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            {vdd_port},
            expose(port("vss"), bottom),
        ],
        {reqs}
    ),
    frames = [
        frame(
            columns = [
                vl := column(net("vdd")),
                in_a := column(net("inn"), to = "bottom"),
                left_end(top, pair, bottom),
                a := column(net("outn"), to = "top"),
                b := column(net("outp"), to = "top"),
                right_end(top, pair, bottom),
                in_b := column(net("inp"), to = "bottom"),
                vr := column(net("vdd")),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    wire(net("outn"), [contacts(pair), a]),
                    wire(net("outp"), [contacts(pair), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            straps = [
                s_l := strap(net("vdd"), vl, top, layer = "m2"),
                {sr},
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp"), net("inn"): net("inp")}}, columns = {{vl: vr, a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_strap = resolve_text(
        &strap_diagram("expose(port(\"vdd\"), s_l)", "", false),
        &facts,
    )
    .expect("strap resolves");
    assert!(
        !asym_strap.unpaired.is_empty(),
        "exported strap vs unexported partner strap must report unpaired pin ends"
    );
    let sym_strap = resolve_text(
        &strap_diagram(
            "expose(port(\"vdd\"), sites = {\"l\": s_l, \"r\": s_r})",
            "requires_from_parent = [connect(port(\"vdd\"), all_sites = True)],",
            true,
        ),
        &facts,
    )
    .expect("sym strap resolves");
    assert!(
        sym_strap.unpaired.is_empty(),
        "symmetric horizontal straps must have no unpaired points: {:?}",
        sym_strap.unpaired
    );
}

#[test]
fn between_joins_equivalent_contact_selectors_produce_consistent_symmetry() {
    use circuit_rust_proto::ledare::module;

    let mut facts = simple_facts(&["outn", "outp", "inn", "inp", "vdd", "vss"], &[]);
    if let Some(module::Body::Netlist(nl)) = &mut facts.module.body {
        nl.nets.push("tail".into());
    }
    for (inst, d, g, s, b) in [
        ("M1", "outn", "inn", "tail", "vss"),
        ("M2", "outp", "inp", "tail", "vss"),
    ] {
        facts.devices.insert(
            inst.to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: [
                    ("d".into(), d.into()),
                    ("g".into(), g.into()),
                    ("s".into(), s.into()),
                    ("b".into(), b.into()),
                ]
                .into_iter()
                .collect(),
            },
        );
    }
    // 1. Equivalent whole-row vs half-row `contact_set` selectors on symmetric wires
    //    (e.g. `contact_set(pair, net("outn"))` vs `contact_set(right(pair), net("outp"))`) must
    //    match their wire joins and produce zero unpaired symmetry points.
    let mixed_half_src = r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w1n, a, contact_set(pair, net("outn")))),
            expose(port("outp"), between_joins(w1p, contact_set(right(pair), net("outp")), b)),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                a := column(net("outn"), to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column(net("outp"), to = "top"),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, contacts(pair)),
                    w1p := wire(net("outp"), contacts(pair), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {net("outn"): net("outp"), net("inn"): net("inp")}, columns = {a: b, in_a: in_b}),
            ],
        ),
    ],
)
"#;
    let mixed_half =
        resolve_text(mixed_half_src, &facts).expect("mixed-half between_joins resolves");
    assert!(
        mixed_half.unpaired.is_empty(),
        "equivalent whole-row vs half-row contact_set selectors must produce zero unpaired points: {:?}",
        mixed_half.unpaired
    );

    // 2. Equivalent `outer(...)` part wrappers at different source spans must match too.
    let parts_src = r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w1n, a, outer(contact_set(left(pair), net("outn"))))),
            expose(port("outp"), between_joins(w1p, outer(contact_set(right(pair), net("outp"))), b)),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                a := column(net("outn"), to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column(net("outp"), to = "top"),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, outer(contacts(left(pair))), inner(contacts(left(pair)), -1)),
                    w1p := wire(net("outp"), inner(contacts(right(pair)), -1), outer(contacts(right(pair))), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {net("outn"): net("outp"), net("inn"): net("inp")}, columns = {a: b, in_a: in_b}),
            ],
        ),
    ],
)
"#;
    let with_parts = resolve_text(parts_src, &facts).expect("part-wrapped between_joins resolves");
    assert!(
        with_parts.unpaired.is_empty(),
        "part-wrapped contact_set selectors across distinct spans must match: {:?}",
        with_parts.unpaired
    );

    // 3. Asymmetric between_joins vs whole-wire export still reports the unmatched pin end.
    let asym_src = r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w1n, a, contact_set(pair, net("outn")))),
            expose(port("outp"), b),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                a := column(net("outn"), to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column(net("outp"), to = "top"),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, contacts(left(pair))),
                    wire(net("outp"), contacts(right(pair)), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {net("outn"): net("outp"), net("inn"): net("inp")}, columns = {a: b, in_a: in_b}),
            ],
        ),
    ],
)
"#;
    let asym = resolve_text(asym_src, &facts).expect("asym resolves");
    assert!(
        !asym.unpaired.is_empty(),
        "asymmetric between_joins vs column-only export must still report unpaired pin ends"
    );

    // 4. Site-filter equivalence on a cells row: `only_sites = ["left"]` on one wire's
    //    `between_joins` and `only = [site(pin("XR.outp"), key = "left")]` on its mirror partner both match
    //    the underlying `only_sites = ["left"]` wire joins and produce zero unpaired points.
    let mut cell_facts = simple_facts(
        &["outn", "outp", "vdd", "vss"],
        &[
            ("XL", &[("outn", "outn"), ("vdd", "vdd"), ("vss", "vss")]),
            ("XR", &[("outp", "outp"), ("vdd", "vdd"), ("vss", "vss")]),
        ],
    );
    cell_facts.devices.insert(
        "XL".into(),
        Device {
            kind: DeviceKind::Instance,
            terminals: [
                ("outn".into(), "outn".into()),
                ("vdd".into(), "vdd".into()),
                ("vss".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    cell_facts.devices.insert(
        "XR".into(),
        Device {
            kind: DeviceKind::Instance,
            terminals: [
                ("outp".into(), "outp".into()),
                ("vdd".into(), "vdd".into()),
                ("vss".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    let site_filter_src = |right_filter: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w1n, a, contact_set(c_row, net("outn"), only_sites = ["left"]))),
            expose(port("outp"), between_joins(w1p, contact_set(c_row, net("outp"), {right_filter}), b)),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                a := column(net("outn"), to = "top"),
                left_end(top, c_row, bottom),
                right_end(top, c_row, bottom),
                b := column(net("outp"), to = "top"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, contacts(c_row, only_sites = ["left"])),
                    w1p := wire(net("outp"), contacts(c_row, only_sites = ["left"]), b),
                ),
                c_row := cells("XL | XR", mirrored = [part("XL")]),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp")}}, columns = {{a: b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let site_eq = resolve_text(
        &site_filter_src(r#"only = [site(pin("XR.outp"), key = "left")]"#),
        &cell_facts,
    )
    .expect("equivalent site filter resolves");
    assert!(
        site_eq.unpaired.is_empty(),
        "equivalent only_sites vs keyed only filter must produce zero unpaired points: {:?}",
        site_eq.unpaired
    );
    let site_diff = resolve_text(&site_filter_src(r#"only_sites = ["right"]"#), &cell_facts)
        .expect("mismatched site filter resolves");
    assert!(
        !site_diff.unpaired.is_empty(),
        "disjoint site key in between_joins must not match the wire join and must report unpaired pin end"
    );

    // 5. Nested equivalent part selectors (`outer(S)` vs `outer(outer(S))`) on split joins
    //    must agree in symmetry checking, while disjoint complements (`inner(S, -1)`) still differ.
    let mut split_facts = simple_facts(&["outn", "outp", "inn", "inp", "vdd", "vss"], &[]);
    if let Some(module::Body::Netlist(nl)) = &mut split_facts.module.body {
        nl.nets.push("tail".into());
    }
    for (inst, d, g, s, b) in [
        ("M1", "outn", "inn", "tail", "vss"),
        ("MF", "outn", "inn", "tail", "vss"),
        ("ME", "outp", "inp", "tail", "vss"),
        ("M2", "outp", "inp", "tail", "vss"),
    ] {
        split_facts.devices.insert(
            inst.to_string(),
            Device {
                kind: DeviceKind::Mosfet,
                terminals: [
                    ("d".into(), d.into()),
                    ("g".into(), g.into()),
                    ("s".into(), s.into()),
                    ("b".into(), b.into()),
                ]
                .into_iter()
                .collect(),
            },
        );
    }
    let split_parts_src = |right_ep: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w1n, a, outer(contact_set(left(pair), net("outn"))))),
            expose(port("outp"), between_joins(w1p, {right_ep}, b)),
            expose(port("inn"), in_a),
            expose(port("inp"), in_b),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column(net("inn"), to = "bottom"),
                a := column(net("outn"), to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column(net("outp"), to = "top"),
                in_b := column(net("inp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(
                    w1n := wire(net("outn"), a, outer(contacts(left(pair))), inner(contacts(left(pair)), -1)),
                    w1p := wire(net("outp"), inner(contacts(right(pair)), -1), outer(contacts(right(pair))), b),
                ),
                pair := row("M1 . MF | ME . M2", sd = "up"),
                t_in := track(
                    wire(net("inn"), in_a, gate(left(pair))),
                    wire(net("inp"), gate(right(pair)), in_b),
                ),
                bottom := rail(net("vss")),
            ],
            symmetry = [
                mirror_x(nets = {{net("outn"): net("outp"), net("inn"): net("inp")}}, columns = {{a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let nested_outer = resolve_text(
        &split_parts_src(r#"outer(outer(contact_set(right(pair), net("outp"))))"#),
        &split_facts,
    )
    .expect("nested outer resolves");
    assert!(
        nested_outer.unpaired.is_empty(),
        "outer(S) and outer(outer(S)) must match identically: {:?}",
        nested_outer.unpaired
    );
    let inner_outer = resolve_text(
        &split_parts_src(r#"inner(outer(contact_set(right(pair), net("outp"))))"#),
        &split_facts,
    )
    .expect("inner(outer(S)) resolves");
    assert!(
        inner_outer.unpaired.is_empty(),
        "outer(S) and inner(outer(S)) must match identically: {:?}",
        inner_outer.unpaired
    );
}

#[test]
fn between_joins_rejects_repeated_identical_endpoints_and_child_site_grounds_shields() {
    use circuit_rust_proto::ledare::module;

    // 1. Repeated identical endpoints (`between_joins(w, a, a)`) are rejected statically.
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
    let dup_end_src = r#"layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w, a, a)),
            expose(port("outp"), g_col),
            expose(port("vdd"), top),
            expose(port("vss"), bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                a := column(net("outn"), to = "top"),
                left_end(top, r, bottom),
                right_end(top, r, bottom),
                g_col := column(net("outp"), to = "bottom"),
            ],
            rows = [
                top := rail(net("vdd")),
                t1 := track(w := wire(net("outn"), [contacts(r), a])),
                r := row("M1", sd = "up"),
                t2 := track(wire(net("outp"), gate(r), g_col)),
                bottom := rail(net("vss")),
            ],
        ),
    ],
)
"#;
    let errs = resolve_text(dup_end_src, &facts).expect_err("repeated endpoint must be rejected");
    assert!(
        errs.iter().any(|m| m.contains("two distinct endpoints")),
        "expected distinct-endpoints diagnostic, got: {errs:?}"
    );

    // 2. Authored `site(pin("X3.vss"))` (and `contact_set(supply, net("vss"))`) grounds shield columns
    //    connected to `X3.vss` through an m2 wire, matching `pass_through(supply)`.
    let mut shield_facts = simple_facts(&["sig", "vss"], &[("X3", &[("vss", "vss")])]);
    shield_facts.ports.get_mut("vss").unwrap().role = Role::Ground;
    shield_facts.devices.insert(
        "M1".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "sig".into()),
                ("g".into(), "sig".into()),
                ("s".into(), "vss".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    shield_facts.devices.insert(
        "X3".into(),
        Device {
            kind: DeviceKind::Instance,
            terminals: [("vss".into(), "vss".into())].into_iter().collect(),
        },
    );
    let shield_doc = |vss_export: &str, extra_col: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("sig"), s_col),
            {vss_export}
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column(net("vss"), to = "top"),
                s_col := column(net("sig"), to = "top"),
                sh_r := column(net("vss"), to = "top"),
                {extra_col}
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire(net("sig"), s_col, contacts(r))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire(net("vss"), sh_l, sh_r, contacts(supply))),
                supply := cell(part("X3")),
            ],
        ),
    ],
    statements = [
        shield(net("sig"), by = net("vss")),
    ],
)
"#
        )
    };
    resolve_text(
        &shield_doc(r#"expose(port("vss"), site(pin("X3.vss"))),"#, ""),
        &shield_facts,
    )
    .unwrap_or_else(|e| panic!("site(pin(\"X3.vss\")) must ground shields: {e:?}"));
    resolve_text(
        &shield_doc(
            r#"expose(port("vss"), contact_set(supply, net("vss"))),"#,
            "",
        ),
        &shield_facts,
    )
    .unwrap_or_else(|e| panic!("contact_set(supply, net(\"vss\")) must ground shields: {e:?}"));
    let ungrounded = resolve_text(
        &shield_doc(
            r#"expose(port("vss"), other_vss),"#,
            r#"other_vss := column(net("vss"), to = "bottom"),"#,
        ),
        &shield_facts,
    )
    .expect_err("unconnected vss column must leave shield columns ungrounded");
    assert!(
        ungrounded
            .iter()
            .any(|m| m.contains("rail") || m.contains("pin") || m.contains("shield")),
        "expected ungrounded shield diagnostic, got: {ungrounded:?}"
    );
}

#[test]
fn shield_grounding_respects_contact_set_pin_and_site_selection() {
    let mut facts = simple_facts(
        &["sig", "vss"],
        &[("X3", &[("vss", "vss")]), ("X4", &[("vss", "vss")])],
    );
    facts.ports.get_mut("vss").unwrap().role = Role::Ground;
    facts.devices.insert(
        "M1".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "sig".into()),
                ("g".into(), "sig".into()),
                ("s".into(), "vss".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );

    let half_doc = |vss_export: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("sig"), s_col),
            expose(port("vss"), {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column(net("vss"), to = "top"),
                s_col := column(net("sig"), to = "top"),
                sh_r := column(net("vss"), to = "top"),
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire(net("sig"), s_col, contacts(r))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire(net("vss"), sh_l, sh_r, contacts(right(supply)))),
                supply := cells("X3 | X4"),
            ],
        ),
    ],
    statements = [
        shield(net("sig"), by = net("vss")),
    ],
)
"#
        )
    };
    // Shields wire exclusively to right(supply) (= X4); exporting X3 alone must NOT ground them.
    for ungrounded_expr in [
        r#"site(pin("X3.vss"))"#,
        r#"contact_set(supply, net("vss"), only = [pin("X3.vss")])"#,
        r#"contact_set(supply, net("vss"), without = [pin("X4.vss")])"#,
    ] {
        let errs = resolve_text(&half_doc(ungrounded_expr), &facts)
            .expect_err(&format!("{ungrounded_expr} must leave shields ungrounded"));
        assert!(
            errs.iter().any(|m| m.contains("joins no rail")),
            "{ungrounded_expr}: expected ungrounded shield diagnostic, got: {errs:?}"
        );
    }
    // Exporting X4 (via site or contact_set) grounds the right(supply) shields.
    for grounded_expr in [
        r#"site(pin("X4.vss"))"#,
        r#"contact_set(supply, net("vss"), only = [pin("X4.vss")])"#,
        r#"contact_set(supply, net("vss"), without = [pin("X3.vss")])"#,
        r#"contact_set(right(supply), net("vss"))"#,
    ] {
        resolve_text(&half_doc(grounded_expr), &facts)
            .unwrap_or_else(|e| panic!("{grounded_expr} must ground shields: {e:?}"));
    }

    // Distinct site keys on the same pin must not ground one another.
    let site_doc = |vss_export: &str| {
        format!(
            r#"layout(
    interface = interface(
        ports = [
            expose(port("sig"), s_col),
            expose(port("vss"), {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column(net("vss"), to = "top"),
                s_col := column(net("sig"), to = "top"),
                sh_r := column(net("vss"), to = "top"),
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire(net("sig"), s_col, contacts(r))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire(net("vss"), sh_l, sh_r, contacts(supply, only = [site(pin("X3.vss"), key = "right")]))),
                supply := cells("X3 | X4"),
            ],
        ),
    ],
    statements = [
        shield(net("sig"), by = net("vss")),
    ],
)
"#
        )
    };
    let site_mismatch = resolve_text(&site_doc(r#"site(pin("X3.vss"), key = "left")"#), &facts)
        .expect_err("disjoint site key must not ground shield");
    assert!(
        site_mismatch.iter().any(|m| m.contains("joins no rail")),
        "{site_mismatch:?}"
    );
    resolve_text(&site_doc(r#"site(pin("X3.vss"), key = "right")"#), &facts)
        .unwrap_or_else(|e| panic!("matching site key must ground shield: {e:?}"));
}

#[test]
fn inactive_join_label_does_not_shadow_active_via_and_both_active_is_duplicate() {
    let mut facts = simple_facts(&["outn", "outp", "vss"], &[]);
    facts.devices.insert(
        "M1".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "outn".into()),
                ("g".into(), "outp".into()),
                ("s".into(), "vss".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    let doc_with_strap = |switch_expr: &str| {
        format!(
            r#"use_strap = {switch_expr}

layout(
    interface = interface(
        ports = [
            expose(port("outn"), between_joins(w_top, j_top, vp)),
            expose(port("outp"), g_col),
            expose(port("vss"), g1),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1),
                c_out := column(net("outn"), layer = "m3"),
                g_col := column(net("outp"), to = "bottom"),
                right_end(g1, r1),
            ],
            rows = [
                g1 := rail(net("vss")),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            w_top := wire(net("outn"), vp := via(c_out), j_top := contacts(r1)),
                        ),
                        t_g := track(wire(net("outp"), gate(r1), g_col)),
                    ],
                    sd = "up",
                ),
            ],
            straps = [
                strap(net("vss"), vp := via(g1), contacts(r1), layer = "m2", when = use_strap),
            ],
        ),
    ],
)
"#
        )
    };

    // Inactive join label `vp := via(g1)` (pdk == gf180mcuD while resolving on sky130A)
    // must NOT shadow the active wire via `vp := via(c_out)`.
    resolve_text(&doc_with_strap(r#"pdk() == "gf180mcuD""#), &facts)
        .unwrap_or_else(|e| panic!("inactive join label must not shadow active via label: {e:?}"));

    // When both definitions are active in the same variant, duplicate-label error is reported.
    let errs = resolve_text(&doc_with_strap(r#"pdk() == "sky130A""#), &facts)
        .expect_err("active join label colliding with active via label must be rejected");
    assert!(
        errs.iter()
            .any(|m| m.contains("`vp`") && m.contains("2 definitions")),
        "expected duplicate-label diagnostic for `vp`, got: {errs:?}"
    );
}
