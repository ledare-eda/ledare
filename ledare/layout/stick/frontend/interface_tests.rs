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
        .map(|p| {
            (
                (*p).to_string(),
                Port {
                    role: Role::Signal,
                    edge: None,
                },
            )
        })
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

    // 6. Mixing legacy `pin =` with `interface(...)` rejected.
    let mixed_legacy = r#"layout(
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
    let errs =
        resolve_text(mixed_legacy, &facts).expect_err("mixing legacy pin= and interface must fail");
    assert!(errs.join("\n").contains("interface"), "{errs:?}");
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
