// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for Stick `interface(...)`, `port(...)`, `union(...)`,
//! `edge_part`/`run_at_end`/`between_joins`, `site(...)`,
//! `only_sites`/`without_sites`, line expressions, `line_at`, `align_lines`,
//! static policy checks, round-trip formatting, and live-label preservation
//! through track edits.

use super::*;

fn test_schema() -> Schema {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    let pdks = [Pdk::new("sky130A"), Pdk::new("gf180mcuD")];
    Schema::new(&pool, "ledare.stick_test.StickTestParameters", &pdks).unwrap()
}

fn unset_params() -> DynamicMessage {
    let runfiles = runfiles::Runfiles::create().expect("runfiles");
    let path = std::env::var("STICK_TEST_DESCRIPTORS").expect("STICK_TEST_DESCRIPTORS");
    let path = runfiles.rlocation(&path).expect("descriptor set");
    let pool = DescriptorPool::decode(&std::fs::read(path).unwrap()).unwrap();
    DynamicMessage::new_by_name(
        std::sync::Arc::new(pool),
        "ledare.stick_test.StickTestParameters",
    )
    .unwrap()
}

fn simple_facts(port_names: &[&str], instances: &[(&str, &[(&str, &str)])]) -> Facts {
    use circuit_rust_proto::ledare::{Module, Netlist, module};
    let mut nets: std::collections::BTreeSet<String> =
        port_names.iter().map(|s| (*s).to_string()).collect();
    let mut devices = std::collections::BTreeMap::new();
    for &(inst, terms) in instances {
        let mut map = std::collections::BTreeMap::new();
        for &(t, n) in terms {
            map.insert(t.to_string(), n.to_string());
            nets.insert(n.to_string());
        }
        devices.insert(
            inst.to_string(),
            Device {
                kind: DeviceKind::Instance,
                terminals: map,
            },
        );
    }
    let ports = port_names
        .iter()
        .map(|p| ((*p).to_string(), Port { role: Role::Signal }))
        .collect();
    let metals = vec!["m1".into(), "m2".into(), "m3".into(), "m4".into()];
    let mut facts = Facts {
        module: Module {
            name: "blk".into(),
            body: Some(module::Body::Netlist(Box::new(Netlist {
                nets: nets.into_iter().collect(),
                ..Default::default()
            }))),
            ..Default::default()
        },
        devices,
        ports,
        groups: Vec::new(),
        resistance_critical: Default::default(),
        placed: Vec::new(),
        pairs: Vec::new(),
        images: Default::default(),
        pdk: PdkLayers::default(),
        cut: false,
        diode_bodies: Default::default(),
        units: Default::default(),
        unit_sizes: Default::default(),
        capacitors: Default::default(),
        port_groups: Default::default(),
        instance_port_groups: Default::default(),
        check_ports_pinned: true,
    };
    facts.pdk.layers = metals.iter().cloned().collect();
    facts.pdk.metals = metals;
    facts
}

fn resolve_text(text: &str, facts: &Facts) -> Result<Variant, Vec<String>> {
    let msgs = |ds: Vec<Diagnostic>| ds.into_iter().map(|d| d.message).collect::<Vec<_>>();
    let doc = read(text, &test_schema()).map_err(msgs)?;
    let pdk = Pdk::new("sky130A");
    let params = unset_params();
    let values = evaluate(&doc, &params, pdk.clone()).map_err(msgs)?;
    let sw = switches(&doc, &params, pdk);
    resolve(&doc, &sw, &values, facts).map_err(msgs)
}

#[test]
fn format_round_trips_full_interface_lines_filters_and_labels() {
    let text = r#"layout(
    frames = [
        f_left := frame(
            columns = [
                left_end(vdd_rail),
                c_out := column("out", to = ["top", "bottom"]),
                right_end(vdd_rail),
            ],
            rows = [
                vdd_rail := rail("vdd", c_out),
                r_cells := cells("X1 X2"),
                t_out := track(
                    w_out := wire(
                        "out",
                        [
                            contacts(r_cells, "out", only_sites = ["b", "a"]),
                            c_out,
                        ],
                        layer = "m2",
                    ),
                ),
                t_alt := track(
                    w_alt := wire(
                        "out",
                        [
                            contacts(
                                r_cells,
                                "out",
                                only = [site("X2.out", "r"), "X1.out", site("X1.out", "p")],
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
                c_vss := column("vss"),
                right_end(r_vss),
            ],
            rows = [
                r_vss := rail("vss", c_vss),
                r_other := cells("X3"),
            ],
        ),
    ],
    statements = [
        align_lines(landmark_of("X1", "sig"), landmark_of(r_other, "sig")),
        line_at(midline(c_out), x = 0),
    ],
    interface = interface(
        ports = [
            port("vdd", union(vdd_rail, site("X1.vdd", "top"))),
            port(
                "out",
                sites = {
                    "left": edge_part(w_out, "left"),
                    "right": run_at_end(w_alt, "right"),
                    "probe": site("X2.out", "probe"),
                },
                optional_sites = ["probe"],
            ),
            port("vss", r_vss),
        ],
        landmarks = {
            "mid_x": axis(sym_x),
            "rail_mid": midline(vdd_rail, r_vss),
            "child_sig": landmark_of("X1", "sig"),
        },
        guarantees = [
            abut("left", "right"),
            line_at(landmark("mid_x"), x = 0),
        ],
        requires_from_parent = [
            connect("out", any_of = ["left", "right"]),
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
        formatted1.contains("\"X1.out\""),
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
                c_a := column("a"),
                c_b := column("b"),
                right_end(top_rail),
            ],
            rows = [
                top_rail := rail("vdd", c_a),
                t_a := track(w_a := wire("a", [c_a], layer = "m2")),
                t_b := track(w_b := wire("b", [c_b], layer = "m2")),
            ],
        ),
    ],
    statements = [
        line_at(midline(w_a), y = 100),
    ],
    interface = interface(
        ports = [
            port("vdd", top_rail),
            port("a", w_a),
            port("b", w_b),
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
    let doc = read(text, &test_schema()).expect("reads");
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
    assert!(printed.contains("port(\"a\", w_a)"), "{printed}");
    assert!(printed.contains("midline(w_a, w_b)"), "{printed}");
    let pos_b = printed.find("t_b := track").unwrap();
    let pos_a = printed.find("t_a := track").unwrap();
    assert!(pos_b < pos_a, "t_b moved above t_a:\n{printed}");
}

fn multi_site_diagram(sites_block: &str, optional: &str, requires_block: &str) -> String {
    let opt_line = if optional.is_empty() {
        String::new()
    } else {
        format!("                optional_sites = {optional},\n")
    };
    format!(
        r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_vdd),
                c1 := column("vdd", to = ["top", "bottom"]),
                c2 := column("vdd", to = ["top", "bottom"]),
                c3 := column("vdd", to = ["top", "bottom"]),
                right_end(r_vdd),
            ],
            rows = [
                r_vdd := rail("vdd", c1, c2, c3),
            ],
        ),
    ],
    interface = interface(
        ports = [
            port(
                "vdd",
                sites = {{
{sites_block}                }},
{opt_line}            ),
        ],
        requires_from_parent = [
{requires_block}        ],
    ),
)
"#
    )
}

#[test]
fn static_policy_checks_accept_valid_forms_and_reject_invalid_ones() {
    let facts = simple_facts(&["vdd"], &[]);
    let three_sites = "                    \"a\": c1,\n                    \"b\": c2,\n                    \"c\": c3,\n";

    // 1. Valid: `all_sites = True`, `all_of`, `any_of`, overlapping non-contained `(a,b)` + `(b,c)`.
    for valid_req in [
        "            connect(\"vdd\", all_sites = True),\n",
        "            connect(\"vdd\", all_of = [\"a\", \"b\", \"c\"]),\n",
        "            connect(\"vdd\", any_of = [\"a\", \"b\", \"c\"]),\n",
        "            connect(\"vdd\", any_of = [\"a\", \"b\"]),\n            connect(\"vdd\", any_of = [\"b\", \"c\"]),\n",
    ] {
        let txt = multi_site_diagram(three_sites, "", valid_req);
        resolve_text(&txt, &facts)
            .unwrap_or_else(|e| panic!("expected valid for {valid_req}: {e:?}"));
    }

    // 2. Valid single-site: omitted connect, explicit `all_sites = True`, or singleton naming sole site.
    let one_site = "                    \"only_s\": c1,\n";
    for valid_single in [
        "",
        "            connect(\"vdd\", all_sites = True),\n",
        "            connect(\"vdd\", all_of = [\"only_s\"]),\n",
        "            connect(\"vdd\", any_of = [\"only_s\"]),\n",
    ] {
        let txt = multi_site_diagram(one_site, "", valid_single);
        resolve_text(&txt, &facts)
            .unwrap_or_else(|e| panic!("expected valid single-site {valid_single}: {e:?}"));
    }

    // 3. Missing policy on multi-site port: shows BOTH `all_sites = True` AND `any_of`.
    let missing_txt = multi_site_diagram(three_sites, "", "");
    let errs = resolve_text(&missing_txt, &facts).expect_err("missing policy must fail");
    let joined = errs.join("\n");
    assert!(
        joined.contains("all_sites = True") && joined.contains("any_of = [\"a\", \"b\", \"c\"]"),
        "{joined}"
    );

    // 4. Uncovered sites: shows existing active declarations alongside uncovered sites.
    let uncovered_txt = multi_site_diagram(
        three_sites,
        "",
        "            connect(\"vdd\", all_of = [\"a\"]),\n",
    );
    let errs = resolve_text(&uncovered_txt, &facts).expect_err("uncovered sites must fail");
    let joined = errs.join("\n");
    assert!(
        joined.contains("b") && joined.contains("c") && joined.contains("all_of"),
        "{joined}"
    );

    // 5. Optional-only rejected.
    let opt_only = multi_site_diagram(
        "                    \"a\": c1,\n                    \"b\": c2,\n",
        "[\"a\", \"b\"]",
        "",
    );
    let errs = resolve_text(&opt_only, &facts).expect_err("all optional must fail");
    assert!(errs.join("\n").contains("optional"), "{errs:?}");

    // 6. Optional site named in `connect` rejected.
    let opt_in_conn = multi_site_diagram(
        three_sites,
        "[\"c\"]",
        "            connect(\"vdd\", all_of = [\"a\", \"b\", \"c\"]),\n",
    );
    let errs = resolve_text(&opt_in_conn, &facts).expect_err("optional in connect must fail");
    assert!(errs.join("\n").contains("optional"), "{errs:?}");

    // 7. Static redundancy: `(a, b)` subsuming `(a, b, c)` rejected, showing both sources!
    let redundant = multi_site_diagram(
        three_sites,
        "",
        "            connect(\"vdd\", any_of = [\"a\", \"b\"]),\n            connect(\"vdd\", any_of = [\"a\", \"b\", \"c\"]),\n",
    );
    let errs = resolve_text(&redundant, &facts).expect_err("subsumed choice must fail");
    let joined = errs.join("\n");
    assert!(
        joined.contains("redundant") || joined.contains("subsume") || joined.contains("implies"),
        "{joined}"
    );
}

#[test]
fn landmark_line_at_and_legacy_mixing_static_checks() {
    let facts = simple_facts(&["vdd"], &[]);

    // 1. Unknown landmark rejected.
    let unknown_lm = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    interface = interface(
        ports = [port("vdd", r)],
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
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    interface = interface(
        ports = [port("vdd", r)],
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
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    interface = interface(
        ports = [port("vdd", r)],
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
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    statements = [line_at(midline(r), y = 0)],
    interface = interface(
        ports = [port("vdd", r)],
    ),
)
"#;
    resolve_text(local_ok, &facts).expect("local anonymous line_at succeeds");

    // 4. Bare string in line position rejected.
    let bare_str = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    statements = [line_at("r", y = 0)],
    interface = interface(
        ports = [port("vdd", r)],
    ),
)
"#;
    let errs = resolve_text(bare_str, &facts).expect_err("bare string in line position must fail");
    assert!(!errs.is_empty());

    // 5. Supplying both `x` and `y` in `line_at` rejected.
    let both_xy = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    statements = [line_at(midline(r), x = 0, y = 0)],
    interface = interface(
        ports = [port("vdd", r)],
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
            columns = [left_end(r), c := column("vdd", pin = "vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    interface = interface(
        ports = [port("vdd", r)],
    ),
)
"#;
    let errs = resolve_text(retired_pin, &facts).expect_err("retired pin= must fail");
    assert!(errs.join("\n").contains("pin"), "{errs:?}");

    let retired_pass_through = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), right_end(r)],
            rows = [r := cells("X1")],
        ),
    ],
    statements = [pass_through(r)],
)
"#;
    let errs = read(retired_pass_through, &test_schema())
        .expect_err("retired pass_through must fail")
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(errs.join("\n").contains("pass_through"), "{errs:?}");

    let retired_align_axes = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    statements = [align_axes(r, r)],
)
"#;
    let errs = read(retired_align_axes, &test_schema())
        .expect_err("retired align_axes must fail")
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(errs.join("\n").contains("align_axes"), "{errs:?}");

    let retired_standalone_abut = r#"layout(
    frames = [
        frame(
            columns = [left_end(r), c := column("vdd"), right_end(r)],
            rows = [r := rail("vdd", c)],
        ),
    ],
    statements = [abut("top")],
)
"#;
    let errs = read(retired_standalone_abut, &test_schema())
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
            columns = [c := column("out")],
            rows = [
                r := cells("X1"),
                track(wire("out", [contacts(r, "out", {filter}), c], layer = "m2")),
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
        "only = [\"X1.out\"], only_sites = [\"a\"]",
        "only_sites = [\"a\"], without_sites = [\"b\"]",
    ] {
        let errs = resolve_text(&wrap(bad), &facts)
            .expect_err(&format!("expected filter error for `{bad}`"));
        assert!(!errs.is_empty(), "{bad}");
    }
}

fn inverter_facts() -> Facts {
    let mut facts = simple_facts(&["a", "y", "vdd", "vss"], &[]);
    facts.devices.insert(
        "MP".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "y".into()),
                ("g".into(), "a".into()),
                ("s".into(), "vdd".into()),
                ("b".into(), "vdd".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    facts.devices.insert(
        "MN".into(),
        Device {
            kind: DeviceKind::Mosfet,
            terminals: [
                ("d".into(), "y".into()),
                ("g".into(), "a".into()),
                ("s".into(), "vss".into()),
                ("b".into(), "vss".into()),
            ]
            .into_iter()
            .collect(),
        },
    );
    facts
}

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
    let doc = read(valid_track_endpoints, &test_schema()).expect("read");
    let formatted = print(&doc);
    assert!(
        formatted.contains("between_joins(y_pin, t_y_pmos, t_y_nmos)"),
        "{formatted}"
    );
    let reparsed = read(&formatted, &test_schema()).expect("reparse formatted");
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
fn vertical_rows_strap_allows_x_line_at_and_column_midline_and_rejects_y() {
    let facts = inverter_facts();
    let make_doc = |label_w_y: bool, label_bridge: bool, stmt: &str| {
        let w_y_decl = if label_w_y {
            "w_y := wire(\"y\", y_pin, contacts(pmos, \"y\"))"
        } else {
            "wire(\"y\", y_pin, contacts(pmos, \"y\"))"
        };
        let bridge_decl = if label_bridge {
            "bridge := strap(\"a\", gate(pmos, \"a\"), gate(nmos, \"a\"))"
        } else {
            "strap(\"a\", gate(pmos, \"a\"), gate(nmos, \"a\"))"
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("a", a_pin),
            port("y", y_pin),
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
                t_a := track(wire("a", a_pin, gate(pmos, "a"))),
                nmos := row(
                    "MN",
                    below = [t_y_nmos := track(wire("y", y_pin, contacts(nmos, "y")))],
                    sd = "down",
                ),
                vss := rail("vss", contacts(nmos, "vss"), vss_pin),
            ],
            straps = [
                {bridge_decl},
            ],
        ),
    ],
    statements = [
        {stmt},
    ],
)
"#
        )
    };

    // Vertical gate-to-gate strap takes `x = ...` and pairs with a vertical column.
    resolve_text(
        &make_doc(false, true, "line_at(midline(bridge), x = 0)"),
        &facts,
    )
    .unwrap_or_else(|e| panic!("vertical strap with x=0 must pass: {e:?}"));
    resolve_text(
        &make_doc(false, true, "line_at(midline(bridge, y_pin), x = 0)"),
        &facts,
    )
    .unwrap_or_else(|e| panic!("vertical strap paired with vertical column must pass: {e:?}"));

    // Rejects `y = ...` on vertical gate-to-gate strap with clear orientation error.
    let err_y = resolve_text(
        &make_doc(false, true, "line_at(midline(bridge), y = 0)"),
        &facts,
    )
    .expect_err("vertical strap with y=0 must fail");
    let joined_y = err_y.join("\n");
    assert!(
        joined_y.contains("vertical") && joined_y.contains("`x`"),
        "{joined_y}"
    );

    // Rejects pairing vertical strap with a horizontal wire.
    let err_mix = resolve_text(
        &make_doc(true, true, "line_at(midline(bridge, w_y), x = 0)"),
        &facts,
    )
    .expect_err("vertical strap paired with horizontal wire must fail");
    assert!(
        err_mix.join("\n").contains("parallel conductors"),
        "{err_mix:?}"
    );

    // Still statically rejects horizontal wire with `x = ...` and vertical column with `y = ...`.
    let err_wx = resolve_text(
        &make_doc(true, false, "line_at(midline(w_y), x = 0)"),
        &facts,
    )
    .expect_err("horizontal wire with x=0 must fail");
    assert!(err_wx.join("\n").contains("horizontal"), "{err_wx:?}");
    let err_cy = resolve_text(
        &make_doc(false, false, "line_at(midline(y_pin), y = 0)"),
        &facts,
    )
    .expect_err("vertical column with y=0 must fail");
    assert!(err_cy.join("\n").contains("vertical"), "{err_cy:?}");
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
            port("outn", {outn_expr}),
            port("outp", {outp_expr}),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                left_end(top, pair, bottom),
                a := column("outn", to = "top"),
                b := column("outp", to = "top"),
                right_end(top, pair, bottom),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    wire("outn", [contacts(pair, "outn"), a]),
                    wire("outp", [contacts(pair, "outp"), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t2 := track(
                    wire("outn", a),
                    wire("outp", b),
                ),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp", "inn": "inp"}}, columns = {{a: b, in_a: in_b}}),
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
            port("outn", {outn_expr}),
            port("outp", {outp_expr}),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                a := column("outn"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column("outp"),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, contacts(pair, "outn"), to = "left"),
                    w1p := wire("outp", contacts(pair, "outp"), b, to = "right"),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp", "inn": "inp"}}, columns = {{a: b, in_a: in_b}}),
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
            port("outn", a),
            port("outp", b),
            port("inn", in_a),
            port("inp", in_b),
            {vdd_port},
            port("vss", bottom),
        ],
        {reqs}
    ),
    frames = [
        frame(
            columns = [
                vl := column("vdd"),
                in_a := column("inn", to = "bottom"),
                left_end(top, pair, bottom),
                a := column("outn", to = "top"),
                b := column("outp", to = "top"),
                right_end(top, pair, bottom),
                in_b := column("inp", to = "bottom"),
                vr := column("vdd"),
            ],
            rows = [
                top := rail("vdd", vl, vr, to = ["left", "right"]),
                t1 := track(
                    wire("outn", [contacts(pair, "outn"), a]),
                    wire("outp", [contacts(pair, "outp"), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp", "inn": "inp"}}, columns = {{vl: vr, a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_rail_one = resolve_text(
        &rail_diagram("port(\"vdd\", run_at_end(top, \"left\"))", ""),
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
            "port(\"vdd\", sites = {\"l\": run_at_end(top, \"left\"), \"r\": edge_part(top, \"right\")})",
            "requires_from_parent = [connect(\"vdd\", all_sites = True)],",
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
            "port(\"vdd\", sites = {\"l\": run_at_end(top, \"left\"), \"r\": run_at_end(top, \"right\")})",
            "requires_from_parent = [connect(\"vdd\", all_sites = True)],",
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
            r#"s_r := strap("vdd", top, vr, layer = "m2")"#
        } else {
            r#"strap("vdd", top, vr, layer = "m2")"#
        };
        format!(
            r#"layout(
    interface = interface(
        ports = [
            port("outn", a),
            port("outp", b),
            port("inn", in_a),
            port("inp", in_b),
            {vdd_port},
            port("vss", bottom),
        ],
        {reqs}
    ),
    frames = [
        frame(
            columns = [
                vl := column("vdd"),
                in_a := column("inn", to = "bottom"),
                left_end(top, pair, bottom),
                a := column("outn", to = "top"),
                b := column("outp", to = "top"),
                right_end(top, pair, bottom),
                in_b := column("inp", to = "bottom"),
                vr := column("vdd"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    wire("outn", [contacts(pair, "outn"), a]),
                    wire("outp", [contacts(pair, "outp"), b]),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            straps = [
                s_l := strap("vdd", vl, top, layer = "m2"),
                {sr},
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp", "inn": "inp"}}, columns = {{vl: vr, a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let asym_strap = resolve_text(&strap_diagram("port(\"vdd\", s_l)", "", false), &facts)
        .expect("strap resolves");
    assert!(
        !asym_strap.unpaired.is_empty(),
        "exported strap vs unexported partner strap must report unpaired pin ends"
    );
    let sym_strap = resolve_text(
        &strap_diagram(
            "port(\"vdd\", sites = {\"l\": s_l, \"r\": s_r})",
            "requires_from_parent = [connect(\"vdd\", all_sites = True)],",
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
    //    (e.g. `contact_set(pair, "outn")` vs `contact_set(right(pair), "outp")`) must
    //    match their wire joins and produce zero unpaired symmetry points.
    let mixed_half_src = r#"layout(
    interface = interface(
        ports = [
            port("outn", between_joins(w1n, a, contact_set(pair, "outn"))),
            port("outp", between_joins(w1p, contact_set(right(pair), "outp"), b)),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                a := column("outn", to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column("outp", to = "top"),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, contacts(pair, "outn")),
                    w1p := wire("outp", contacts(pair, "outp"), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {"outn": "outp", "inn": "inp"}, columns = {a: b, in_a: in_b}),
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
            port("outn", between_joins(w1n, a, outer(contact_set(left(pair), "outn")))),
            port("outp", between_joins(w1p, outer(contact_set(right(pair), "outp")), b)),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                a := column("outn", to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column("outp", to = "top"),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, outer(contacts(left(pair), "outn")), inner(contacts(left(pair), "outn"), -1)),
                    w1p := wire("outp", inner(contacts(right(pair), "outp"), -1), outer(contacts(right(pair), "outp")), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {"outn": "outp", "inn": "inp"}, columns = {a: b, in_a: in_b}),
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
            port("outn", between_joins(w1n, a, contact_set(pair, "outn"))),
            port("outp", b),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                a := column("outn", to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column("outp", to = "top"),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, contacts(left(pair), "outn")),
                    wire("outp", contacts(right(pair), "outp"), b),
                ),
                pair := row("M1 | M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {"outn": "outp", "inn": "inp"}, columns = {a: b, in_a: in_b}),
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
    //    `between_joins` and `only = [site("XR.outp", "left")]` on its mirror partner both match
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
            port("outn", between_joins(w1n, a, contact_set(c_row, "outn", only_sites = ["left"]))),
            port("outp", between_joins(w1p, contact_set(c_row, "outp", {right_filter}), b)),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                a := column("outn", to = "top"),
                left_end(top, c_row, bottom),
                right_end(top, c_row, bottom),
                b := column("outp", to = "top"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, contacts(c_row, "outn", only_sites = ["left"])),
                    w1p := wire("outp", contacts(c_row, "outp", only_sites = ["left"]), b),
                ),
                c_row := cells("XL | XR", mirrored = ["XL"]),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp"}}, columns = {{a: b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let site_eq = resolve_text(
        &site_filter_src(r#"only = [site("XR.outp", "left")]"#),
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
            port("outn", between_joins(w1n, a, outer(contact_set(left(pair), "outn")))),
            port("outp", between_joins(w1p, {right_ep}, b)),
            port("inn", in_a),
            port("inp", in_b),
            port("vdd", top),
            port("vss", bottom),
        ],
    ),
    frames = [
        frame(
            columns = [
                in_a := column("inn", to = "bottom"),
                a := column("outn", to = "top"),
                left_end(top, pair, bottom),
                right_end(top, pair, bottom),
                b := column("outp", to = "top"),
                in_b := column("inp", to = "bottom"),
            ],
            rows = [
                top := rail("vdd"),
                t1 := track(
                    w1n := wire("outn", a, outer(contacts(left(pair), "outn")), inner(contacts(left(pair), "outn"), -1)),
                    w1p := wire("outp", inner(contacts(right(pair), "outp"), -1), outer(contacts(right(pair), "outp")), b),
                ),
                pair := row("M1 . MF | ME . M2", sd = "up"),
                t_in := track(
                    wire("inn", in_a, gate(left(pair), "inn")),
                    wire("inp", gate(right(pair), "inp"), in_b),
                ),
                bottom := rail("vss"),
            ],
            symmetry = [
                mirror_x(nets = {{"outn": "outp", "inn": "inp"}}, columns = {{a: b, in_a: in_b}}),
            ],
        ),
    ],
)
"#
        )
    };
    let nested_outer = resolve_text(
        &split_parts_src(r#"outer(outer(contact_set(right(pair), "outp")))"#),
        &split_facts,
    )
    .expect("nested outer resolves");
    assert!(
        nested_outer.unpaired.is_empty(),
        "outer(S) and outer(outer(S)) must match identically: {:?}",
        nested_outer.unpaired
    );
    let inner_outer = resolve_text(
        &split_parts_src(r#"inner(outer(contact_set(right(pair), "outp")))"#),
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
            port("outn", between_joins(w, a, a)),
            port("outp", g_col),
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
                t1 := track(w := wire("outn", [contacts(r, "outn"), a])),
                r := row("M1", sd = "up"),
                t2 := track(wire("outp", gate(r, "outp"), g_col)),
                bottom := rail("vss"),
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

    // 2. Authored `site("X3.vss")` (and `contact_set(supply, "vss")`) grounds shield columns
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
            port("sig", s_col),
            {vss_export}
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column("vss", to = "top"),
                s_col := column("sig", to = "top"),
                sh_r := column("vss", to = "top"),
                {extra_col}
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire("sig", s_col, contacts(r, "sig"))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire("vss", sh_l, sh_r, contacts(supply, "vss"))),
                supply := cells("X3"),
            ],
        ),
    ],
    statements = [
        shield("sig", by = "vss"),
    ],
)
"#
        )
    };
    resolve_text(
        &shield_doc(r#"port("vss", site("X3.vss")),"#, ""),
        &shield_facts,
    )
    .unwrap_or_else(|e| panic!("site(\"X3.vss\") must ground shields: {e:?}"));
    resolve_text(
        &shield_doc(r#"port("vss", contact_set(supply, "vss")),"#, ""),
        &shield_facts,
    )
    .unwrap_or_else(|e| panic!("contact_set(supply, \"vss\") must ground shields: {e:?}"));
    let ungrounded = resolve_text(
        &shield_doc(
            r#"port("vss", other_vss),"#,
            r#"other_vss := column("vss", to = "bottom"),"#,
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
            port("sig", s_col),
            port("vss", {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column("vss", to = "top"),
                s_col := column("sig", to = "top"),
                sh_r := column("vss", to = "top"),
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire("sig", s_col, contacts(r, "sig"))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire("vss", sh_l, sh_r, contacts(right(supply), "vss"))),
                supply := cells("X3 | X4"),
            ],
        ),
    ],
    statements = [
        shield("sig", by = "vss"),
    ],
)
"#
        )
    };
    // Shields wire exclusively to right(supply) (= X4); exporting X3 alone must NOT ground them.
    for ungrounded_expr in [
        r#"site("X3.vss")"#,
        r#"contact_set(supply, "vss", only = ["X3.vss"])"#,
        r#"contact_set(supply, "vss", without = ["X4.vss"])"#,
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
        r#"site("X4.vss")"#,
        r#"contact_set(supply, "vss", only = ["X4.vss"])"#,
        r#"contact_set(supply, "vss", without = ["X3.vss"])"#,
        r#"contact_set(right(supply), "vss")"#,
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
            port("sig", s_col),
            port("vss", {vss_export}),
        ],
    ),
    frames = [
        frame(
            columns = [
                sh_l := column("vss", to = "top"),
                s_col := column("sig", to = "top"),
                sh_r := column("vss", to = "top"),
                left_end(r, supply),
                right_end(r, supply),
            ],
            rows = [
                t_sig := track(wire("sig", s_col, contacts(r, "sig"))),
                r := row("M1", sd = "up"),
                t_gnd := track(wire("vss", sh_l, sh_r, contacts(supply, "vss", only = [site("X3.vss", "right")]))),
                supply := cells("X3 | X4"),
            ],
        ),
    ],
    statements = [
        shield("sig", by = "vss"),
    ],
)
"#
        )
    };
    let site_mismatch = resolve_text(&site_doc(r#"site("X3.vss", "left")"#), &facts)
        .expect_err("disjoint site key must not ground shield");
    assert!(
        site_mismatch.iter().any(|m| m.contains("joins no rail")),
        "{site_mismatch:?}"
    );
    resolve_text(&site_doc(r#"site("X3.vss", "right")"#), &facts)
        .unwrap_or_else(|e| panic!("matching site key must ground shield: {e:?}"));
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
            port("outn", between_joins(w_top, j_top, vp)),
            port("outp", g_col),
            port("vss", g1),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(g1, r1),
                c_out := column("outn", layer = "m3"),
                g_col := column("outp", to = "bottom"),
                right_end(g1, r1),
            ],
            rows = [
                g1 := rail("vss"),
                r1 := row(
                    "M1",
                    below = [
                        t_top := track(
                            w_top := wire("outn", vp := via(c_out), j_top := contacts(r1, "outn")),
                        ),
                        t_g := track(wire("outp", gate(r1, "outp"), g_col)),
                    ],
                    sd = "up",
                ),
            ],
            straps = [
                strap("vss", vp := via(g1), contacts(r1, "vss"), layer = "m2", when = use_strap),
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

#[test]
fn forward_forward_group_and_private_subcell_interface_static_checks_and_formatting() {
    use crate::facts::{InstancePortGroups, InstancePortMember};
    use crate::variant::PortBody as VariantPortBody;
    use circuit_rust_proto::ledare::Port as ProtoPort;

    // Facts with a direct schematic child `XD` that has a port group `bits` (`b0`, `b1`, `b2`),
    // plus `vdd` and `vss`, and a second child `X2` on internal net `mid`.
    let mut facts = simple_facts(
        &["out_b0", "out_b1", "out_b2", "vdd", "vss"],
        &[
            (
                "XD",
                &[
                    ("b0", "out_b0"),
                    ("b1", "out_b1"),
                    ("b2", "out_b2"),
                    ("mid", "internal_mid"),
                    ("vdd", "vdd"),
                    ("vss", "vss"),
                ],
            ),
            (
                "X2",
                &[("a", "internal_mid"), ("vdd", "vdd"), ("vss", "vss")],
            ),
        ],
    );
    facts.instance_port_groups.insert(
        "XD".into(),
        InstancePortGroups {
            child_module: "dac".into(),
            groups: Some(vec![(
                "bits".into(),
                vec![
                    InstancePortMember {
                        port_index: 0,
                        port: ProtoPort {
                            name: "b0".into(),
                            group: "bits".into(),
                            ..Default::default()
                        },
                        net: Some("out_b0".into()),
                        pin: "XD.b0".into(),
                    },
                    InstancePortMember {
                        port_index: 1,
                        port: ProtoPort {
                            name: "b1".into(),
                            group: "bits".into(),
                            ..Default::default()
                        },
                        net: Some("out_b1".into()),
                        pin: "XD.b1".into(),
                    },
                    InstancePortMember {
                        port_index: 2,
                        port: ProtoPort {
                            name: "b2".into(),
                            group: "bits".into(),
                            ..Default::default()
                        },
                        net: Some("out_b2".into()),
                        pin: "XD.b2".into(),
                    },
                ],
            )]),
        },
    );

    // 1. Canonical formatter round-trips `forward(...)` and `forward_group(..., without = [...])`,
    //    and two nested private cuts (`outer -> mid_sub -> inner_sub`) with whole forwards,
    //    explicit `optional_sites`, `only_sites`/`without_sites`, and `landmark_of(row, ...)` resolve cleanly.
    let nested_ok = r#"def inner_sub():
    return layout(
        interface = interface(
            ports = [
                forward_group("XD", "bits", without = ["b2"]),
                port("out_b2", b2_col),
                port("internal_mid", mid_col),
                forward("XD.vdd"),
                port("vss", sites = {"main": vss_col, "aux": vss_aux}, optional_sites = ["aux"]),
            ],
            landmarks = {"mid_line": midline(mid_col)},
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_xd),
                    b2_col := column("out_b2", to = "top"),
                    mid_col := column("internal_mid", to = "top"),
                    vss_col := column("vss", to = "bottom"),
                    vss_aux := column("vss", to = "top"),
                    right_end(r_xd),
                ],
                rows = [
                    r_xd := cells(
                        "XD",
                        above = [
                            t_b2 := track(wire("out_b2", contacts(r_xd, "out_b2"), b2_col, layer = "m4")),
                            t_mid := track(wire("internal_mid", contacts(r_xd, "internal_mid"), mid_col, layer = "m4")),
                            t_vss := track(wire("vss", contacts(r_xd, "vss"), vss_col, vss_aux, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def mid_sub():
    return layout(
        interface = interface(
            ports = [
                forward_group("XD", "bits", without = ["b2"]),
                port("out_b2", contact_set(r_in, "out_b2")),
                port("internal_mid", contact_set(r_in, "internal_mid")),
                forward("XD.vdd"),
                port("vss", contact_set(r_in, "vss", only_sites = ["main"])),
            ],
            landmarks = {"mid_ref": landmark_of(r_in, "mid_line")},
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_in),
                    right_end(r_in),
                ],
                rows = [
                    r_in := cells(
                        inner_sub(),
                        above = [
                            t_vdd_tap := track(wire("vdd", contacts(r_in, "vdd"), layer = "m4", to = "left")),
                            t_vss_tap := track(wire("vss", contacts(r_in, "vss", only_sites = ["main"]), layer = "m4", to = "left")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward_group("XD", "bits", without = ["b2"]),
            port("out_b2", contact_set(r_mid, "out_b2")),
            forward("XD.vdd"),
            port("vss", contact_set(r_mid, "vss")),
        ],
        landmarks = {"top_ref": landmark_of(r_mid, "mid_ref")},
    ),
    frames = [
        frame(
            columns = [
                left_end(r_mid, r_x2),
                right_end(r_mid, r_x2),
            ],
            rows = [
                r_mid := cells(mid_sub()),
                r_x2 := cells(
                    "X2",
                    above = [
                        t_x2_mid := track(wire("internal_mid", contacts(r_x2, "internal_mid"), layer = "m4")),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let doc = read(nested_ok, &test_schema()).expect("nested_ok parses");
    let printed = print(&doc);
    assert!(printed.contains("forward_group(\"XD\", \"bits\", without = [\"b2\"])"));
    assert!(printed.contains("forward(\"XD.vdd\")"));
    let doc2 = read(&printed, &test_schema()).expect("printed nested_ok parses back");
    assert_eq!(print(&doc2), printed);

    let resolved = resolve_text(nested_ok, &facts)
        .unwrap_or_else(|e| panic!("valid nested private subcells with forwards must pass: {e:?}"));

    // Private subcell accepts both guaranteed `line_at(landmark(...), ...)` and local
    // `statements = [line_at(...)]`.
    let nested_with_line_at = nested_ok
        .replace(
            "            landmarks = {\"mid_line\": midline(mid_col)},\n",
            "            landmarks = {\"mid_line\": midline(mid_col)},\n            guarantees = [line_at(landmark(\"mid_line\"), x = 0)],\n",
        )
        .replace(
            "        ],\n    )\n\ndef mid_sub():",
            "        ],\n        statements = [line_at(midline(b2_col), x = 0)],\n    )\n\ndef mid_sub():",
        );
    let doc_la = read(&nested_with_line_at, &test_schema()).expect("private line_at parses");
    assert!(print(&doc_la).contains("line_at(midline(b2_col), x = 0)"));
    resolve_text(&nested_with_line_at, &facts).unwrap_or_else(|e| {
        panic!("private subcell must allow both guaranteed and local line_at: {e:?}")
    });
    let iface = resolved.interface.as_ref().expect("resolved interface");
    let fwd_names: Vec<(&str, bool)> = iface
        .ports
        .iter()
        .map(|p| {
            (
                p.name.as_str(),
                matches!(p.body, VariantPortBody::Forward { .. }),
            )
        })
        .collect();
    assert_eq!(
        fwd_names,
        vec![
            ("out_b0", true),
            ("out_b1", true),
            ("out_b2", false),
            ("vdd", true),
            ("vss", false),
        ]
    );

    // 2. Private subcell rejects `requires_from_parent`.
    let bad_priv_req = nested_ok.replace(
        "landmarks = {\"mid_line\": midline(mid_col)},",
        "landmarks = {\"mid_line\": midline(mid_col)},\n            requires_from_parent = [connect(\"vss\", all_sites = True)],",
    );
    let err = resolve_text(&bad_priv_req, &facts)
        .expect_err("private subcell requires_from_parent must fail")
        .join("\n");
    assert!(err.contains("requires_from_parent"), "{err}");

    // 3. Private subcell rejects marking every site optional.
    let bad_all_opt = nested_ok.replace(
        "optional_sites = [\"aux\"]",
        "optional_sites = [\"main\", \"aux\"]",
    );
    let err = resolve_text(&bad_all_opt, &facts)
        .expect_err("all-optional private port must fail")
        .join("\n");
    assert!(err.contains("every site as optional"), "{err}");

    // 4. Broken forward chain: `forward_group("XD", "bits")` without excluding rewritten `b2`
    //    fails naming intervening private subcell `inner_sub`, its explicit `port("out_b2", ...)`,
    //    and suggesting `without = ["b2"]`.
    let broken_group = nested_ok.replace(
        "forward_group(\"XD\", \"bits\", without = [\"b2\"]),\n                port(\"out_b2\", contact_set(r_in, \"out_b2\")),",
        "forward_group(\"XD\", \"bits\"),",
    );
    let err = resolve_text(&broken_group, &facts)
        .expect_err("broken forward_group chain must fail")
        .join("\n");
    assert!(
        err.contains("inner_sub")
            && err.contains("breaks the whole-forward chain")
            && err.contains("without = [\"b2\"]"),
        "{err}"
    );

    // 5. Broken forward chain on single `forward("XD.vss")` fails naming intervening `inner_sub`,
    //    site keys `"main"`, `"aux"`, and suggesting `contact_set`.
    let broken_single = nested_ok.replace(
        "port(\"vss\", contact_set(r_in, \"vss\", only_sites = [\"main\"])),",
        "forward(\"XD.vss\"),",
    );
    let err = resolve_text(&broken_single, &facts)
        .expect_err("broken single forward chain must fail")
        .join("\n");
    assert!(
        err.contains("inner_sub")
            && err.contains("\"main\"")
            && err.contains("\"aux\"")
            && err.contains("contact_set"),
        "{err}"
    );

    // 6. Reaching through private subcell with `site("XD.vdd")` or `landmark_of("XD", ...)` is rejected
    //    naming intervening private subcell and row.
    let reach_site = nested_ok.replace(
        "forward(\"XD.vdd\"),\n                port(\"vss\", contact_set(r_in, \"vss\", only_sites = [\"main\"])),",
        "port(\"vdd\", site(\"XD.vdd\")),\n                port(\"vss\", contact_set(r_in, \"vss\", only_sites = [\"main\"])),",
    );
    let err = resolve_text(&reach_site, &facts)
        .expect_err("site() reaching through private subcell must fail")
        .join("\n");
    assert!(
        err.contains("cannot reach through private subcell `inner_sub`") && err.contains("`r_in`"),
        "{err}"
    );

    let reach_lm = nested_ok.replace(
        "landmark_of(r_in, \"mid_line\")",
        "landmark_of(\"XD\", \"mid_line\")",
    );
    let err = resolve_text(&reach_lm, &facts)
        .expect_err("landmark_of() reaching through private subcell must fail")
        .join("\n");
    assert!(
        err.contains("cannot reach through private subcell `inner_sub`")
            && err.contains("`r_in`")
            && err.contains("\"mid_line\""),
        "{err}"
    );

    // 7. Duplicate destinations name BOTH sources regardless of declaration order (group member vs explicit port).
    let dup_a = nested_ok.replace(
        "forward_group(\"XD\", \"bits\", without = [\"b2\"]),\n            port(\"out_b2\", contact_set(r_mid, \"out_b2\")),",
        "forward_group(\"XD\", \"bits\", without = [\"b2\"]),\n            port(\"out_b0\", contact_set(r_mid, \"out_b0\")),\n            port(\"out_b2\", contact_set(r_mid, \"out_b2\")),",
    );
    let err_a = resolve_text(&dup_a, &facts)
        .expect_err("group then port duplicate must fail")
        .join("\n");
    assert!(
        err_a.contains("\"out_b0\"")
            && err_a.contains("forward_group(\"XD\", \"bits\")")
            && err_a.contains("port(\"out_b0\", ...)"),
        "{err_a}"
    );

    let dup_b = nested_ok.replace(
        "forward_group(\"XD\", \"bits\", without = [\"b2\"]),\n            port(\"out_b2\", contact_set(r_mid, \"out_b2\")),",
        "port(\"out_b0\", contact_set(r_mid, \"out_b0\")),\n            forward_group(\"XD\", \"bits\", without = [\"b2\"]),\n            port(\"out_b2\", contact_set(r_mid, \"out_b2\")),",
    );
    let err_b = resolve_text(&dup_b, &facts)
        .expect_err("port then group duplicate must fail")
        .join("\n");
    assert!(
        err_b.contains("\"out_b0\"")
            && err_b.contains("forward_group(\"XD\", \"bits\")")
            && err_b.contains("port(\"out_b0\", ...)"),
        "{err_b}"
    );

    // 8. Internal destination rejected (`forward("XD.mid")` at block scope targets `internal_mid`).
    let internal_fwd = nested_ok.replace(
        "forward(\"XD.vdd\"),\n            port(\"vss\", contact_set(r_mid, \"vss\")),",
        "forward(\"XD.vdd\"),\n            forward(\"XD.mid\"),\n            port(\"vss\", contact_set(r_mid, \"vss\")),",
    );
    let err = resolve_text(&internal_fwd, &facts)
        .expect_err("forwarding internal net must fail")
        .join("\n");
    assert!(err.contains("internal_mid"), "{err}");

    // 9. Attaching local `connect(...)` to a forwarded port at block scope is rejected.
    let bad_connect = nested_ok.replace(
        "landmarks = {\"top_ref\": landmark_of(r_mid, \"mid_ref\")},",
        "landmarks = {\"top_ref\": landmark_of(r_mid, \"mid_ref\")},\n        requires_from_parent = [connect(\"vdd\", all_sites = True)],",
    );
    let err = resolve_text(&bad_connect, &facts)
        .expect_err("connect on forwarded port must fail")
        .join("\n");
    assert!(
        err.contains("forwarded port") && err.contains("XD.vdd"),
        "{err}"
    );

    // 10. Halves on private subcell row are rejected, and `only` on private row is rejected with hint.
    let bad_half = nested_ok.replace(
        "contacts(r_in, \"vss\", only_sites = [\"main\"])",
        "contacts(left(r_in), \"vss\")",
    );
    let err = resolve_text(&bad_half, &facts)
        .expect_err("half of private subcell row must fail")
        .join("\n");
    assert!(err.contains("no halves"), "{err}");

    let bad_only = nested_ok.replace(
        "contacts(r_in, \"vss\", only_sites = [\"main\"])",
        "contacts(r_in, \"vss\", only = [\"XD.vss\"])",
    );
    let err = resolve_text(&bad_only, &facts)
        .expect_err("only on private subcell row must fail")
        .join("\n");
    assert!(
        err.contains("not a subcell's row") && err.contains("only_sites"),
        "{err}"
    );
}

#[test]
fn stick_frontend_allows_disjoint_private_site_meets_and_rejects_duplicate_meet() {
    let facts = simple_facts(
        &["vdd", "vss"],
        &[
            ("X1", &[("vdd", "vdd"), ("vss", "vss")]),
            ("X2", &[("vdd", "vdd"), ("vss", "vss")]),
        ],
    );

    let make_doc = |meets_block: &str| {
        format!(
            r#"def cut_top():
    return layout(
        interface = interface(
            ports = [
                port("vdd", sites = {{"pos": vdd_pos, "neg": vdd_neg}}),
                port("vss", vss_col),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_x1),
                    vdd_pos := column("vdd", layer = "m3", to = "bottom"),
                    vdd_neg := column("vdd", layer = "m3", to = "bottom"),
                    vss_col := column("vss", layer = "m3", to = "top"),
                    right_end(r_x1),
                ],
                rows = [
                    r_x1 := cells(
                        "X1",
                        above = [
                            t1 := track(wire("vdd", contacts(r_x1, "vdd"), vdd_pos, vdd_neg, layer = "m4")),
                            t2 := track(wire("vss", contacts(r_x1, "vss"), vss_col, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def cut_bot():
    return layout(
        interface = interface(
            ports = [
                port("vdd", sites = {{"pos": vdd_pos, "neg": vdd_neg}}),
                port("vss", vss_col),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_x2),
                    vdd_pos := column("vdd", layer = "m3", to = "top"),
                    vdd_neg := column("vdd", layer = "m3", to = "top"),
                    vss_col := column("vss", layer = "m3", to = "bottom"),
                    right_end(r_x2),
                ],
                rows = [
                    r_x2 := cells(
                        "X2",
                        above = [
                            t1 := track(wire("vdd", contacts(r_x2, "vdd"), vdd_pos, vdd_neg, layer = "m4")),
                            t2 := track(wire("vss", contacts(r_x2, "vss"), vss_col, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            port("vdd", contact_set(r_top, "vdd", only_sites = ["pos"])),
            port("vss", contact_set(r_top, "vss")),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cells(cut_top()),
                r_bot := cells(cut_bot()),
            ],
        ),
    ],
    statements = [
        exact_gap(r_top, r_bot, 0),
{meets_block}    ],
)
"#
        )
    };

    // 1. Separate `meet` calls on the same private subcell row & net with disjoint `only_sites` pass planning.
    let disjoint_only = make_doc(
        r#"        meet(contact_set(r_top, "vdd", only_sites = ["pos"]), contact_set(r_bot, "vdd", only_sites = ["pos"])),
        meet(contact_set(r_top, "vdd", only_sites = ["neg"]), contact_set(r_bot, "vdd", only_sites = ["neg"])),
"#,
    );
    resolve_text(&disjoint_only, &facts)
        .unwrap_or_else(|e| panic!("disjoint private-site meets must pass Stick frontend: {e:?}"));

    // 2. Disjoint `only_sites` and `without_sites` on the same private row & net pass planning.
    let disjoint_without = make_doc(
        r#"        meet(contact_set(r_top, "vdd", only_sites = ["pos"]), contact_set(r_bot, "vdd", only_sites = ["pos"])),
        meet(contact_set(r_top, "vdd", without_sites = ["pos"]), contact_set(r_bot, "vdd", without_sites = ["pos"])),
"#,
    );
    resolve_text(&disjoint_without, &facts).unwrap_or_else(|e| {
        panic!("disjoint only_sites/without_sites private meets must pass Stick frontend: {e:?}")
    });

    // 3. Exact duplicate private-site `meet` is still rejected immediately at frontend planning.
    let duplicate = make_doc(
        r#"        meet(contact_set(r_top, "vdd", only_sites = ["pos"]), contact_set(r_bot, "vdd", only_sites = ["pos"])),
        meet(contact_set(r_top, "vdd", only_sites = ["pos"]), contact_set(r_bot, "vdd", only_sites = ["pos"])),
"#,
    );
    let errs = resolve_text(&duplicate, &facts)
        .expect_err("identical duplicate private-site meet must be rejected")
        .join("\n");
    assert!(errs.contains("meet others already"), "{errs}");
}

#[test]
fn continuable_and_contacts_continues_parse_roundtrip_and_static_checks() {
    let facts = simple_facts(
        &["a", "y", "vdd", "vss"],
        &[
            (
                "X1",
                &[("a", "a"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")],
            ),
            (
                "X2",
                &[("a", "a"), ("y", "y"), ("vdd", "vdd"), ("vss", "vss")],
            ),
        ],
    );

    // 1. Valid `continuable(...)` (sole-site omission, named site, optional site, `along`, `to`,
    //    `when = False` suppression) and `contacts(..., continues = True)` round-trip cleanly.
    let valid = r#"never = False

layout(
    interface = interface(
        ports = [
            port("a", col_a),
            port("y", sites = {"main": col_y, "opt": col_y_opt}, optional_sites = ["opt"]),
            port("vdd", w_vdd),
            port("vss", w_vss),
        ],
        requires_from_parent = [
            connect("y", all_of = ["main"]),
        ],
        guarantees = [
            continuable("a", to = "top"),
            continuable("y", site = "opt", along = col_y_opt, to = "bottom"),
            continuable("vdd", along = w_vdd),
            continuable("vdd", to = "left", when = never),
            continuable("vss"),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stage),
                col_a := column("a", to = "top"),
                col_y := column("y", to = "top"),
                col_y_opt := column("y", to = "bottom"),
                right_end(stage),
            ],
            rows = [
                stage := cells(
                    "X1 X2",
                    above = [
                        t_vdd := track(w_vdd := wire("vdd", contacts(stage, "vdd", continues = True), layer = "m1", to = ["left", "right"])),
                        t_a := track(wire("a", contacts(stage, "a"), col_a, layer = "m2")),
                    ],
                    below = [
                        t_y := track(wire("y", contacts(stage, "y"), col_y, col_y_opt, layer = "m2")),
                        t_vss := track(w_vss := wire("vss", contacts(stage, "vss", continues = True), layer = "m1", to = ["left", "right"])),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let doc = read(valid, &test_schema()).expect("valid continuable diagram parses");
    let printed = print(&doc);
    assert!(
        printed.contains("continuable(\"a\", to = \"top\")"),
        "{printed}"
    );
    assert!(
        printed.contains("continuable(\"y\", site = \"opt\", along = col_y_opt, to = \"bottom\")"),
        "{printed}"
    );
    assert!(
        printed.contains("contacts(stage, \"vdd\", continues = True)"),
        "{printed}"
    );
    let doc2 = read(&printed, &test_schema()).expect("printed continuable diagram parses back");
    assert_eq!(print(&doc2), printed);
    resolve_text(valid, &facts).unwrap_or_else(|e| panic!("valid continuable must resolve: {e:?}"));

    // 2. Reject duplicate active `continuable` on same site (even on different axes).
    let dup = valid.replace("never = False\n\n", "").replace(
        "continuable(\"vdd\", to = \"left\", when = never),",
        "continuable(\"vdd\", to = \"top\"),",
    );
    let err = resolve_text(&dup, &facts)
        .expect_err("duplicate active continuable must fail")
        .join("\n");
    assert!(
        err.contains("continuable") && err.contains("\"vdd\""),
        "{err}"
    );

    // 3. Reject omitted `site` on multi-site port and unknown `site` key.
    let omit_multi = valid.replace(
        "continuable(\"y\", site = \"opt\", along = col_y_opt, to = \"bottom\"),",
        "continuable(\"y\", along = col_y_opt, to = \"bottom\"),",
    );
    let err = resolve_text(&omit_multi, &facts)
        .expect_err("omitting site on multi-site port must fail")
        .join("\n");
    assert!(err.contains("multi-site") || err.contains("site"), "{err}");

    let bad_site = valid.replace("site = \"opt\"", "site = \"ghost\"");
    let err = resolve_text(&bad_site, &facts)
        .expect_err("unknown site key must fail")
        .join("\n");
    assert!(err.contains("ghost"), "{err}");

    // 4. Reject `union(...)` in `along` and reject `cuts` with `continues = True`.
    let union_along = valid.replace("along = w_vdd", "along = union(w_vdd, w_vss)");
    assert!(
        read(&union_along, &test_schema()).is_err(),
        "union in along must fail at read"
    );

    let cuts_continues = valid.replace(
        "contacts(stage, \"vdd\", continues = True)",
        "contacts(stage, \"vdd\", cuts = \"two_x\", continues = True)",
    );
    let err = resolve_text(&cuts_continues, &facts)
        .expect_err("cuts with continues = True must fail")
        .join("\n");
    assert!(err.contains("cuts"), "{err}");

    // 5. Reject `continues = True` on `contact_set(...)`.
    let bad_cs = valid.replace(
        "port(\"vdd\", w_vdd),",
        "port(\"vdd\", contact_set(stage, \"vdd\", continues = True)),",
    );
    assert!(
        read(&bad_cs, &test_schema()).is_err(),
        "continues on contact_set must fail at read"
    );
}

#[test]
fn reaches_reaches_group_abut_and_line_at_static_checks() {
    use circuit_rust_proto::ledare::Port as ProtoPort;

    use crate::facts::PortGroupFacts;

    let mut facts = simple_facts(
        &["b0", "b1", "y", "vdd", "vss"],
        &[(
            "X1",
            &[
                ("b0", "b0"),
                ("b1", "b1"),
                ("y", "y"),
                ("vdd", "vdd"),
                ("vss", "vss"),
            ],
        )],
    );
    facts.module.ports = vec![
        ProtoPort {
            name: "b0".into(),
            group: "bits".into(),
            ..Default::default()
        },
        ProtoPort {
            name: "b1".into(),
            group: "bits".into(),
            ..Default::default()
        },
        ProtoPort {
            name: "y".into(),
            ..Default::default()
        },
        ProtoPort {
            name: "vdd".into(),
            ..Default::default()
        },
        ProtoPort {
            name: "vss".into(),
            ..Default::default()
        },
    ];
    facts.port_groups.push(PortGroupFacts {
        name: "bits".into(),
        port_indices: vec![0, 1],
    });

    // 1. Valid `reaches` (single edge, list of edges, `site`, `along`, `when = False`),
    //    `reaches_group`, and optional `line_at(x = None)` / `line_at(x = 0)` round-trip cleanly.
    let valid = r#"never = False
unset = None

layout(
    interface = interface(
        ports = [
            port("b0", col_b0),
            port("b1", col_b1),
            port("y", sites = {"main": col_y, "aux": col_y_aux}),
            port("vdd", w_vdd),
            port("vss", w_vss),
        ],
        landmarks = {
            "b0_x": midline(col_b0),
            "b1_x": midline(col_b1),
        },
        requires_from_parent = [
            connect("y", all_sites = True),
        ],
        guarantees = [
            abut("top", "bottom", "left", "right"),
            reaches_group("bits", to = "bottom"),
            reaches("b0", to = "bottom", when = never),
            reaches("y", site = "main", along = col_y, to = ["top", "bottom"]),
            reaches("vdd", to = ["left", "right"]),
            line_at(landmark("b0_x"), x = unset),
            line_at(landmark("b0_x"), x = 0, when = never),
            line_at(landmark("b1_x"), x = 0),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stage),
                col_b0 := column("b0", to = "bottom"),
                col_b1 := column("b1", to = "bottom"),
                col_y := column("y", to = ["top", "bottom"]),
                col_y_aux := column("y", to = "top"),
                right_end(stage),
            ],
            rows = [
                stage := cells(
                    "X1",
                    above = [
                        t_vdd := track(w_vdd := wire("vdd", contacts(stage, "vdd"), layer = "m1", to = ["left", "right"])),
                        t_b0 := track(wire("b0", contacts(stage, "b0"), col_b0, layer = "m2")),
                        t_b1 := track(wire("b1", contacts(stage, "b1"), col_b1, layer = "m2")),
                    ],
                    below = [
                        t_y := track(wire("y", contacts(stage, "y"), col_y, col_y_aux, layer = "m2")),
                        t_vss := track(w_vss := wire("vss", contacts(stage, "vss"), layer = "m1", to = ["left", "right"])),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        line_at(landmark("b0_x"), x = unset),
        line_at(midline(col_b0), x = 0, when = never),
    ],
)
"#;
    let doc = read(valid, &test_schema()).expect("valid reaches diagram parses");
    let printed = print(&doc);
    assert!(
        printed.contains("reaches_group(\"bits\", to = \"bottom\")"),
        "{printed}"
    );
    assert!(
        printed
            .contains("reaches(\"y\", to = [\"top\", \"bottom\"], site = \"main\", along = col_y)"),
        "{printed}"
    );
    let doc2 = read(&printed, &test_schema()).expect("printed reaches diagram parses back");
    assert_eq!(print(&doc2), printed);

    let resolved = resolve_text(valid, &facts)
        .unwrap_or_else(|e| panic!("valid reaches/reaches_group must resolve: {e:?}"));
    let iface = resolved.interface.as_ref().expect("interface");
    // `reaches_group("bits", to = "bottom")` expanded in declaration order (`b0`, then `b1`).
    let reaches_ports: Vec<(&str, Option<&str>)> = iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            variant::GuaranteeKind::Reaches {
                port, from_group, ..
            } => Some((port.as_str(), from_group.as_deref())),
            _ => None,
        })
        .collect();
    assert_eq!(
        reaches_ports,
        vec![
            ("b0", Some("bits")),
            ("b1", Some("bits")),
            ("y", None),
            ("vdd", None),
        ]
    );
    // Inactive `line_at(x = None)` and `when = False` dropped out, leaving only `b1_x = 0`,
    // while landmark `"b0_x"` remains published!
    assert!(iface.landmarks.iter().any(|l| l.name == "b0_x"));
    let active_line_ats: Vec<i64> = iface
        .guarantees
        .iter()
        .filter_map(|g| match &g.kind {
            variant::GuaranteeKind::LineAt(spec) => Some(spec.value),
            _ => None,
        })
        .collect();
    assert_eq!(active_line_ats, vec![0]);

    // 2. Duplicate explicit `reaches` vs `reaches_group` on same `(port, site, side)` fails
    //    naming BOTH declarations!
    let dup_group = valid.replace(
        "reaches(\"b0\", to = \"bottom\", when = never),",
        "reaches(\"b0\", to = \"bottom\"),",
    );
    let err = resolve_text(&dup_group, &facts)
        .expect_err("duplicate explicit reaches with reaches_group must fail")
        .join("\n");
    assert!(
        err.contains("reaches_group(\"bits\")") && err.contains("reaches(\"b0\")"),
        "{err}"
    );

    // 3. Mixed horizontal/vertical `to` rejected; empty `to` rejected; `union(...)` in `along` rejected.
    let mixed_to = valid.replace(
        "along = col_y, to = [\"top\", \"bottom\"]",
        "along = col_y, to = [\"top\", \"left\"]",
    );
    let err = resolve_text(&mixed_to, &facts)
        .expect_err("mixed H/V reaches to must fail")
        .join("\n");
    assert!(
        err.contains("horizontal") && err.contains("vertical"),
        "{err}"
    );

    let empty_to = valid.replace("to = [\"left\", \"right\"]", "to = []");
    let err = resolve_text(&empty_to, &facts)
        .expect_err("empty reaches to must fail")
        .join("\n");
    assert!(err.contains("at least one outline edge"), "{err}");

    let union_along = valid.replace("along = col_y", "along = union(col_y, col_y_aux)");
    assert!(
        read(&union_along, &test_schema()).is_err(),
        "union in reaches along must fail at read"
    );

    // 4. `reaches_group` member with multiple sites fails naming BOTH group and member!
    let mut multi_facts = facts.clone();
    multi_facts.port_groups.push(PortGroupFacts {
        name: "bad_group".into(),
        port_indices: vec![0, 2],
    });
    let multi_member = valid.replace(
        "reaches_group(\"bits\", to = \"bottom\"),",
        "reaches_group(\"bad_group\", to = \"bottom\"),",
    );
    let err = resolve_text(&multi_member, &multi_facts)
        .expect_err("reaches_group on multi-site member must fail")
        .join("\n");
    assert!(
        err.contains("reaches_group(\"bad_group\")") && err.contains("\"y\""),
        "{err}"
    );

    // 5. `reaches_group` in private subcell (cut = true) refused.
    let mut cut_facts = facts.clone();
    cut_facts.cut = true;
    let err = resolve_text(valid, &cut_facts)
        .expect_err("reaches_group in private subcell must fail")
        .join("\n");
    assert!(err.contains("private subcell"), "{err}");

    // 6. Top-level `abut(...)` in `statements` rejected when `interface(...)` is present.
    let bad_abut = valid.replace(
        "statements = [\n",
        "statements = [\n        abut(\"top\"),\n",
    );
    assert!(
        read(&bad_abut, &test_schema()).is_err(),
        "abut outside guarantees when interface(...) is present must fail"
    );

    // 7. Moving `line_at(landmark("b1_x"), x = 0)` from `guarantees` to `statements` resolves cleanly.
    let moved_stmt = valid
        .replace("line_at(landmark(\"b1_x\"), x = 0),", "")
        .replace(
            "statements = [\n",
            "statements = [\n        line_at(landmark(\"b1_x\"), x = 0),\n",
        );
    resolve_text(&moved_stmt, &facts)
        .unwrap_or_else(|e| panic!("moving line_at(landmark) to statements must resolve: {e:?}"));
}

#[test]
fn without_port_pin_check_allows_partial_block_interface_but_still_checks_subcell_cuts() {
    let text = r#"layout(
    interface = interface(
        ports = [
            port("a", col_a),
        ],
    ),
    frames = [
        frame(
            columns = [
                col_a := column("a", to = ["top", "bottom"]),
            ],
            rows = [],
        ),
    ],
)
"#;

    let full_facts = simple_facts(&["a", "b"], &[]);
    let err = resolve_text(text, &full_facts)
        .expect_err("full block facts must require every schematic port")
        .join("\n");
    assert!(err.contains("schematic port \"b\" has no active"), "{err}");

    let partial_facts = full_facts.clone().without_port_pin_check();
    resolve_text(text, &partial_facts)
        .unwrap_or_else(|e| panic!("partial block facts must permit partial interface: {e:?}"));

    let mut cut_facts = partial_facts;
    cut_facts.cut = true;
    let err = resolve_text(text, &cut_facts)
        .expect_err("private subcell cut must still require every crossing net")
        .join("\n");
    assert!(
        err.contains("crossing net \"b\" of this private subcell"),
        "{err}"
    );
}
