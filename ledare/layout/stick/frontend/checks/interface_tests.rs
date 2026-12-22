// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `interface(...)`'s own checks: that every port of the block or
//! the cut is declared, the policies of its sites, its forwards through
//! private subcells, and its guarantees.

use crate::tests::fixtures::{
    pair_facts, resolve_text, resolved_with, schema, simple_facts, unset,
};
use crate::*;

#[test]
fn block_ports_without_pins_are_refused_in_the_front_end() {
    use circuit_rust_proto::ledare::Port as ProtoPort;

    let mut facts = pair_facts();
    facts.check_ports_pinned = true;
    // Give the module declared ports in explicit order (including a no-device
    // port "extra" to mirror a schematic `no_connect = True` port).
    facts.module.ports = ["inp", "inn", "outn", "outp", "vss", "extra"]
        .into_iter()
        .map(|name| ProtoPort {
            name: name.to_string(),
            ..Default::default()
        })
        .collect();
    facts.ports = ["inp", "inn", "outn", "outp", "vss", "extra"]
        .into_iter()
        .map(|name| (name.to_string(), Port { role: Role::Signal }))
        .collect();
    let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) = &mut facts.module.body
    else {
        panic!("netlist");
    };
    netlist.nets.push("extra".to_string());

    // 1. Multiple missing ports are reported in schematic port order when `interface(...)` is absent.
    let missing_many = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, bottom),
                inp_col := column(net(\"inp\"), to = \"bottom\"),
                inn_col := column(net(\"inn\"), to = \"bottom\"),
                right_end(pair, bottom),
            ],
            rows = [
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    wire(net(\"inp\"), inp_col, gate(left(pair))),
                    wire(net(\"inn\"), gate(right(pair)), inn_col),
                ),
                bottom := rail(net(\"vss\")),
            ],
        ),
    ],
)
";
    assert_eq!(
        resolved_with(missing_many, &facts).unwrap_err(),
        vec![
            "the ports \"inp\", \"inn\", \"outn\", \"outp\", \"vss\", \"extra\" have no pin: \
             declare each in `interface(ports = [...])`"
        ]
    );

    // 2. A single missing port (including one with no device terminal on it)
    //    is refused when `interface(...)` omits it.
    let missing_one = "layout(
    frames = [
        frame(
            columns = [
                left_end(pair, bottom),
                inp_col := column(net(\"inp\"), to = \"bottom\"),
                outn_col := column(net(\"outn\"), to = \"top\"),
                outp_col := column(net(\"outp\"), to = \"top\"),
                inn_col := column(net(\"inn\"), to = \"bottom\"),
                right_end(pair, bottom),
            ],
            rows = [
                t_out := track(
                    wire(net(\"outn\"), [contacts(pair), outn_col]),
                    wire(net(\"outp\"), [contacts(pair), outp_col]),
                ),
                pair := row(\"M1 | M2\", sd = \"up\"),
                t_in := track(
                    wire(net(\"inp\"), inp_col, gate(left(pair))),
                    wire(net(\"inn\"), gate(right(pair)), inn_col),
                ),
                bottom := rail(net(\"vss\")),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(port(\"inp\"), edge_part(inp_col, \"bottom\")),
            expose(port(\"outn\"), edge_part(outn_col, \"top\")),
            expose(port(\"outp\"), edge_part(outp_col, \"top\")),
            expose(port(\"inn\"), edge_part(inn_col, \"bottom\")),
            expose(port(\"vss\"), bottom),
        ],
    ),
)
";
    let err = resolved_with(missing_one, &facts).unwrap_err();
    assert!(
        err.iter()
            .any(|m| m.contains("schematic port \"extra\" has no active")),
        "{err:?}"
    );

    // 3. Pinning the remaining port satisfies the check.
    let pinned_all = missing_one
        .replace(
            "inn_col := column(net(\"inn\"), to = \"bottom\"),",
            "inn_col := column(net(\"inn\"), to = \"bottom\"),\n                \
             extra_col := column(net(\"extra\"), to = [\"top\", \"bottom\"]),",
        )
        .replace(
            "expose(port(\"vss\"), bottom),",
            "expose(port(\"vss\"), bottom),\n            expose(port(\"extra\"), extra_col),",
        );
    assert!(resolved_with(&pinned_all, &facts).is_ok());

    // 4. `resolve_derived` on `Scope::Block` enforces the same check.
    let pdk = Pdk::new("gf180mcuD");
    let params = unset();
    let doc = read_derived(missing_one, &schema()).unwrap();
    let values = evaluate(&doc, &params, pdk.clone()).unwrap();
    let sw = switches(&doc, &params, pdk);
    let derived_err = resolve_derived(&doc, &sw, &values, &facts, Scope::Block(&[]))
        .unwrap_err()
        .into_iter()
        .map(|d| d.message)
        .collect::<Vec<_>>();
    assert!(
        derived_err
            .iter()
            .any(|m| m.contains("schematic port \"extra\" has no active")),
        "{derived_err:?}"
    );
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
                c1 := column(net("vdd"), to = ["top", "bottom"]),
                c2 := column(net("vdd"), to = ["top", "bottom"]),
                c3 := column(net("vdd"), to = ["top", "bottom"]),
                right_end(r_vdd),
            ],
            rows = [
                r_vdd := rail(net("vdd"), c1, c2, c3),
            ],
        ),
    ],
    interface = interface(
        ports = [
            expose(
                port("vdd"),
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
        "            connect(port(\"vdd\"), all_sites = True),\n",
        "            connect(port(\"vdd\"), all_of = [\"a\", \"b\", \"c\"]),\n",
        "            connect(port(\"vdd\"), any_of = [\"a\", \"b\", \"c\"]),\n",
        "            connect(port(\"vdd\"), any_of = [\"a\", \"b\"]),\n            connect(port(\"vdd\"), any_of = [\"b\", \"c\"]),\n",
    ] {
        let txt = multi_site_diagram(three_sites, "", valid_req);
        resolve_text(&txt, &facts)
            .unwrap_or_else(|e| panic!("expected valid for {valid_req}: {e:?}"));
    }

    // 2. Valid single-site: omitted connect, explicit `all_sites = True`, or singleton naming sole site.
    let one_site = "                    \"only_s\": c1,\n";
    for valid_single in [
        "",
        "            connect(port(\"vdd\"), all_sites = True),\n",
        "            connect(port(\"vdd\"), all_of = [\"only_s\"]),\n",
        "            connect(port(\"vdd\"), any_of = [\"only_s\"]),\n",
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
        "            connect(port(\"vdd\"), all_of = [\"a\"]),\n",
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
        "            connect(port(\"vdd\"), all_of = [\"a\", \"b\", \"c\"]),\n",
    );
    let errs = resolve_text(&opt_in_conn, &facts).expect_err("optional in connect must fail");
    assert!(errs.join("\n").contains("optional"), "{errs:?}");

    // 7. Static redundancy: `(a, b)` subsuming `(a, b, c)` rejected, showing both sources!
    let redundant = multi_site_diagram(
        three_sites,
        "",
        "            connect(port(\"vdd\"), any_of = [\"a\", \"b\"]),\n            connect(port(\"vdd\"), any_of = [\"a\", \"b\", \"c\"]),\n",
    );
    let errs = resolve_text(&redundant, &facts).expect_err("subsumed choice must fail");
    let joined = errs.join("\n");
    assert!(
        joined.contains("redundant") || joined.contains("subsume") || joined.contains("implies"),
        "{joined}"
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
                forward_group(part("XD"), "bits", without = ["b2"]),
                expose(port("out_b2"), b2_col),
                expose(port("internal_mid"), mid_col),
                forward(pin("XD.vdd")),
                expose(port("vss"), sites = {"main": vss_col, "aux": vss_aux}, optional_sites = ["aux"]),
            ],
            landmarks = {"mid_line": midline(mid_col)},
        ),
        frames = [
            frame(
                columns = [
                    left_end(r_xd),
                    b2_col := column(net("out_b2"), to = "top"),
                    mid_col := column(net("internal_mid"), to = "top"),
                    vss_col := column(net("vss"), to = "bottom"),
                    vss_aux := column(net("vss"), to = "top"),
                    right_end(r_xd),
                ],
                rows = [
                    r_xd := cell(
                        part("XD"),
                        above = [
                            t_b2 := track(wire(net("out_b2"), contacts(r_xd), b2_col, layer = "m4")),
                            t_mid := track(wire(net("internal_mid"), contacts(r_xd), mid_col, layer = "m4")),
                            t_vss := track(wire(net("vss"), contacts(r_xd), vss_col, vss_aux, layer = "m4")),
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
                forward_group(part("XD"), "bits", without = ["b2"]),
                expose(port("out_b2"), contact_set(r_in, net("out_b2"))),
                expose(port("internal_mid"), contact_set(r_in, net("internal_mid"))),
                forward(pin("XD.vdd")),
                expose(port("vss"), contact_set(r_in, net("vss"), only_sites = ["main"])),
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
                    r_in := cell(
                        inner_sub(),
                        above = [
                            t_vdd_tap := track(wire(net("vdd"), contacts(r_in), layer = "m4", to = "left")),
                            t_vss_tap := track(wire(net("vss"), contacts(r_in, only_sites = ["main"]), layer = "m4", to = "left")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward_group(part("XD"), "bits", without = ["b2"]),
            expose(port("out_b2"), contact_set(r_mid, net("out_b2"))),
            forward(pin("XD.vdd")),
            expose(port("vss"), contact_set(r_mid, net("vss"))),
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
                r_mid := cell(mid_sub()),
                r_x2 := cell(
                    part("X2"),
                    above = [
                        t_x2_mid := track(wire(net("internal_mid"), contacts(r_x2), layer = "m4")),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let doc = read(nested_ok, &schema()).expect("nested_ok parses");
    let printed = print(&doc);
    assert!(printed.contains("forward_group(part(\"XD\"), \"bits\", without = [\"b2\"])"));
    assert!(printed.contains("forward(pin(\"XD.vdd\"))"));
    let doc2 = read(&printed, &schema()).expect("printed nested_ok parses back");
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
    let doc_la = read(&nested_with_line_at, &schema()).expect("private line_at parses");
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
        "landmarks = {\"mid_line\": midline(mid_col)},\n            requires_from_parent = [connect(port(\"vss\"), all_sites = True)],",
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

    // 4. Broken forward chain: `forward_group(part("XD"), "bits")` without excluding rewritten `b2`
    //    fails naming intervening private subcell `inner_sub`, its explicit `expose(port("out_b2"), ...)`,
    //    and suggesting `without = ["b2"]`.
    let broken_group = nested_ok.replace(
        "forward_group(part(\"XD\"), \"bits\", without = [\"b2\"]),\n                expose(port(\"out_b2\"), contact_set(r_in, net(\"out_b2\"))),",
        "forward_group(part(\"XD\"), \"bits\"),",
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

    // 5. Broken forward chain on single `forward(pin("XD.vss"))` fails naming intervening `inner_sub`,
    //    site keys `"main"`, `"aux"`, and suggesting `contact_set`.
    let broken_single = nested_ok.replace(
        "expose(port(\"vss\"), contact_set(r_in, net(\"vss\"), only_sites = [\"main\"])),",
        "forward(pin(\"XD.vss\")),",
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

    // 6. Reaching through private subcell with `site(pin("XD.vdd"))` or `landmark_of(part("XD"), ...)` is rejected
    //    naming intervening private subcell and row.
    let reach_site = nested_ok.replace(
        "forward(pin(\"XD.vdd\")),\n                expose(port(\"vss\"), contact_set(r_in, net(\"vss\"), only_sites = [\"main\"])),",
        "expose(port(\"vdd\"), site(pin(\"XD.vdd\"))),\n                expose(port(\"vss\"), contact_set(r_in, net(\"vss\"), only_sites = [\"main\"])),",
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
        "landmark_of(part(\"XD\"), \"mid_line\")",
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
        "forward_group(part(\"XD\"), \"bits\", without = [\"b2\"]),\n            expose(port(\"out_b2\"), contact_set(r_mid, net(\"out_b2\"))),",
        "forward_group(part(\"XD\"), \"bits\", without = [\"b2\"]),\n            expose(port(\"out_b0\"), contact_set(r_mid, net(\"out_b0\"))),\n            expose(port(\"out_b2\"), contact_set(r_mid, net(\"out_b2\"))),",
    );
    let err_a = resolve_text(&dup_a, &facts)
        .expect_err("group then port duplicate must fail")
        .join("\n");
    assert!(
        err_a.contains("\"out_b0\"")
            && err_a.contains("forward_group(part(\"XD\"), \"bits\")")
            && err_a.contains("expose(port(\"out_b0\"), ...)"),
        "{err_a}"
    );

    let dup_b = nested_ok.replace(
        "forward_group(part(\"XD\"), \"bits\", without = [\"b2\"]),\n            expose(port(\"out_b2\"), contact_set(r_mid, net(\"out_b2\"))),",
        "expose(port(\"out_b0\"), contact_set(r_mid, net(\"out_b0\"))),\n            forward_group(part(\"XD\"), \"bits\", without = [\"b2\"]),\n            expose(port(\"out_b2\"), contact_set(r_mid, net(\"out_b2\"))),",
    );
    let err_b = resolve_text(&dup_b, &facts)
        .expect_err("port then group duplicate must fail")
        .join("\n");
    assert!(
        err_b.contains("\"out_b0\"")
            && err_b.contains("forward_group(part(\"XD\"), \"bits\")")
            && err_b.contains("expose(port(\"out_b0\"), ...)"),
        "{err_b}"
    );

    // 8. Internal destination rejected (`forward(pin("XD.mid"))` at block scope targets `internal_mid`).
    let internal_fwd = nested_ok.replace(
        "forward(pin(\"XD.vdd\")),\n            expose(port(\"vss\"), contact_set(r_mid, net(\"vss\"))),",
        "forward(pin(\"XD.vdd\")),\n            forward(pin(\"XD.mid\")),\n            expose(port(\"vss\"), contact_set(r_mid, net(\"vss\"))),",
    );
    let err = resolve_text(&internal_fwd, &facts)
        .expect_err("forwarding internal net must fail")
        .join("\n");
    assert!(err.contains("internal_mid"), "{err}");

    // 9. Attaching local `connect(...)` to a forwarded port at block scope is rejected.
    let bad_connect = nested_ok.replace(
        "landmarks = {\"top_ref\": landmark_of(r_mid, \"mid_ref\")},",
        "landmarks = {\"top_ref\": landmark_of(r_mid, \"mid_ref\")},\n        requires_from_parent = [connect(port(\"vdd\"), all_sites = True)],",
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
        "contacts(r_in, only_sites = [\"main\"])",
        "contacts(left(r_in))",
    );
    let err = resolve_text(&bad_half, &facts)
        .expect_err("half of private subcell row must fail")
        .join("\n");
    assert!(err.contains("no halves"), "{err}");

    let bad_only = nested_ok.replace(
        "contacts(r_in, only_sites = [\"main\"])",
        "contacts(r_in, only = [pin(\"XD.vss\")])",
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
            expose(port("a"), col_a),
            expose(port("y"), sites = {"main": col_y, "opt": col_y_opt}, optional_sites = ["opt"]),
            expose(port("vdd"), w_vdd),
            expose(port("vss"), w_vss),
        ],
        requires_from_parent = [
            connect(port("y"), all_of = ["main"]),
        ],
        guarantees = [
            continuable(port("a"), to = "top"),
            continuable(port("y"), site = "opt", along = col_y_opt, to = "bottom"),
            continuable(port("vdd"), along = w_vdd),
            continuable(port("vdd"), to = "left", when = never),
            continuable(port("vss")),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stage),
                col_a := column(net("a"), to = "top"),
                col_y := column(net("y"), to = "top"),
                col_y_opt := column(net("y"), to = "bottom"),
                right_end(stage),
            ],
            rows = [
                stage := cells(
                    "X1 X2",
                    above = [
                        t_vdd := track(w_vdd := wire(net("vdd"), contacts(stage, continues = True), layer = "m1", to = ["left", "right"])),
                        t_a := track(wire(net("a"), contacts(stage), col_a, layer = "m2")),
                    ],
                    below = [
                        t_y := track(wire(net("y"), contacts(stage), col_y, col_y_opt, layer = "m2")),
                        t_vss := track(w_vss := wire(net("vss"), contacts(stage, continues = True), layer = "m1", to = ["left", "right"])),
                    ],
                ),
            ],
        ),
    ],
)
"#;
    let doc = read(valid, &schema()).expect("valid continuable diagram parses");
    let printed = print(&doc);
    assert!(
        printed.contains("continuable(port(\"a\"), to = \"top\")"),
        "{printed}"
    );
    assert!(
        printed.contains(
            "continuable(port(\"y\"), site = \"opt\", along = col_y_opt, to = \"bottom\")"
        ),
        "{printed}"
    );
    assert!(
        printed.contains("contacts(stage, continues = True)"),
        "{printed}"
    );
    let doc2 = read(&printed, &schema()).expect("printed continuable diagram parses back");
    assert_eq!(print(&doc2), printed);
    resolve_text(valid, &facts).unwrap_or_else(|e| panic!("valid continuable must resolve: {e:?}"));

    // 2. Reject duplicate active `continuable` on same site (even on different axes).
    let dup = valid.replace("never = False\n\n", "").replace(
        "continuable(port(\"vdd\"), to = \"left\", when = never),",
        "continuable(port(\"vdd\"), to = \"top\"),",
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
        "continuable(port(\"y\"), site = \"opt\", along = col_y_opt, to = \"bottom\"),",
        "continuable(port(\"y\"), along = col_y_opt, to = \"bottom\"),",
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
        read(&union_along, &schema()).is_err(),
        "union in along must fail at read"
    );

    let cuts_continues = valid.replace(
        "contacts(stage, continues = True)",
        "contacts(stage, cuts = \"two_x\", continues = True)",
    );
    let err = resolve_text(&cuts_continues, &facts)
        .expect_err("cuts with continues = True must fail")
        .join("\n");
    assert!(err.contains("cuts"), "{err}");

    // 5. Reject `continues = True` on `contact_set(...)`.
    let bad_cs = valid.replace(
        "expose(port(\"vdd\"), w_vdd),",
        "expose(port(\"vdd\"), contact_set(stage, net(\"vdd\"), continues = True)),",
    );
    assert!(
        read(&bad_cs, &schema()).is_err(),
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
            expose(port("b0"), col_b0),
            expose(port("b1"), col_b1),
            expose(port("y"), sites = {"main": col_y, "aux": col_y_aux}),
            expose(port("vdd"), w_vdd),
            expose(port("vss"), w_vss),
        ],
        landmarks = {
            "b0_x": midline(col_b0),
            "b1_x": midline(col_b1),
        },
        requires_from_parent = [
            connect(port("y"), all_sites = True),
        ],
        guarantees = [
            abut("top", "bottom", "left", "right"),
            reaches(port_group("bits"), to = "bottom"),
            reaches(port("b0"), to = "bottom", when = never),
            reaches(port("y"), site = "main", along = col_y, to = ["top", "bottom"]),
            reaches(port("vdd"), to = ["left", "right"]),
            line_at(landmark("b0_x"), x = unset),
            line_at(landmark("b0_x"), x = 0, when = never),
            line_at(landmark("b1_x"), x = 0),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stage),
                col_b0 := column(net("b0"), to = "bottom"),
                col_b1 := column(net("b1"), to = "bottom"),
                col_y := column(net("y"), to = ["top", "bottom"]),
                col_y_aux := column(net("y"), to = "top"),
                right_end(stage),
            ],
            rows = [
                stage := cell(
                    part("X1"),
                    above = [
                        t_vdd := track(w_vdd := wire(net("vdd"), contacts(stage), layer = "m1", to = ["left", "right"])),
                        t_b0 := track(wire(net("b0"), contacts(stage), col_b0, layer = "m2")),
                        t_b1 := track(wire(net("b1"), contacts(stage), col_b1, layer = "m2")),
                    ],
                    below = [
                        t_y := track(wire(net("y"), contacts(stage), col_y, col_y_aux, layer = "m2")),
                        t_vss := track(w_vss := wire(net("vss"), contacts(stage), layer = "m1", to = ["left", "right"])),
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
    let doc = read(valid, &schema()).expect("valid reaches diagram parses");
    let printed = print(&doc);
    assert!(
        printed.contains("reaches(port_group(\"bits\"), to = \"bottom\")"),
        "{printed}"
    );
    assert!(
        printed.contains(
            "reaches(port(\"y\"), to = [\"top\", \"bottom\"], site = \"main\", along = col_y)"
        ),
        "{printed}"
    );
    let doc2 = read(&printed, &schema()).expect("printed reaches diagram parses back");
    assert_eq!(print(&doc2), printed);

    let resolved = resolve_text(valid, &facts)
        .unwrap_or_else(|e| panic!("valid reaches/reaches_group must resolve: {e:?}"));
    let iface = resolved.interface.as_ref().expect("interface");
    // `reaches(port_group("bits"), to = "bottom")` expanded in declaration order (`b0`, then `b1`).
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
        "reaches(port(\"b0\"), to = \"bottom\", when = never),",
        "reaches(port(\"b0\"), to = \"bottom\"),",
    );
    let err = resolve_text(&dup_group, &facts)
        .expect_err("duplicate explicit reaches with reaches_group must fail")
        .join("\n");
    assert!(
        err.contains("reaches(port_group(\"bits\"))") && err.contains("reaches(port(\"b0\"))"),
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
        read(&union_along, &schema()).is_err(),
        "union in reaches along must fail at read"
    );

    // 4. `reaches_group` member with multiple sites fails naming BOTH group and member!
    let mut multi_facts = facts.clone();
    multi_facts.port_groups.push(PortGroupFacts {
        name: "bad_group".into(),
        port_indices: vec![0, 2],
    });
    let multi_member = valid.replace(
        "reaches(port_group(\"bits\"), to = \"bottom\"),",
        "reaches(port_group(\"bad_group\"), to = \"bottom\"),",
    );
    let err = resolve_text(&multi_member, &multi_facts)
        .expect_err("reaches_group on multi-site member must fail")
        .join("\n");
    assert!(
        err.contains("reaches(port_group(\"bad_group\"))") && err.contains("\"y\""),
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
        read(&bad_abut, &schema()).is_err(),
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
            expose(port("a"), col_a),
        ],
    ),
    frames = [
        frame(
            columns = [
                col_a := column(net("a"), to = ["top", "bottom"]),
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
