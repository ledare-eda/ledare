// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of `align_lines` through whole expansions: the station that aligned
//! rails share, and the lines that it takes, of sets of contacts, of parts
//! and of a row's landmarks.

use std::sync::Arc;

use buffa::Message;
use circuit_rust_proto::ledare::Package;
use graph_rust_proto::ledare::routing::node;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, expanded_with, graph_sites, runfile};

#[test]
fn column_joining_opposite_aligned_rails_merges_into_one_station() {
    // 1. Two mirrored frames aligned via `align_lines(axis(s_left), axis(s_right))` with a shared
    //    `vss` column between them, joining a track above `g1` in frame 0 and a
    //    track below `g2` in frame 1: both rails merge into one station node
    //    with no vertical segment between them and no `above` needed.
    let opposite = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(net("vss")),
            ],
            rows = [
                t_top := track(wire(net("vss"), vss_c, to = "left")),
                u1 := row("ME", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), contacts(l1), v1 := via(vss_c)),
                l1 := row("MF", sd = "up"),
            ],
            symmetry = [s_left := mirror_y(nets = {net("outp"): net("outn")})],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("MC", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), contacts(l2), v2 := via(vss_c)),
                l2 := row("MD", sd = "up"),
                t_bot := track(wire(net("vss"), vss_c, to = "right")),
            ],
            symmetry = [s_right := mirror_y(nets = {net("outp"): net("outn")})],
        ),
    ],
    statements = [
        align_lines(axis(s_left), axis(s_right)),
        no_end_pads(at = [v1, v2], why = "merged station test"),
    ],
    interface = interface(
        ports = [
            expose(port("vss"), between_joins(vss_c, t_top, g2)),
        ],
    ),
)
"#;
    let found = expanded(opposite).expect("opposite aligned rails expand cleanly");
    closed(&found);
    let graph = found.graph.as_option().expect("a graph");

    // One shared station via (`v1`), no second node `v2`, and no vertical segment
    // between `g1` and `g2`.
    let vias: Vec<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "v1" || v.name == "v2" => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(vias, ["v1"], "both rail joins must share one via: {vias:?}");

    // Both rails continue on m1 into the single shared station `v1`, from opposite sides.
    let continuations: Vec<(&str, &str, &str, i32)> = graph
        .segments
        .iter()
        .filter(|s| s.continues)
        .map(|s| {
            (
                s.name.as_str(),
                s.start.as_str(),
                s.end.as_str(),
                s.direction.to_i32(),
            )
        })
        .collect();
    assert_eq!(
        continuations,
        [
            (
                "g1/right_end-vss_c",
                "g1.right_end",
                "v1",
                graph_rust_proto::ledare::routing::segment::Direction::RIGHT as i32
            ),
            (
                "g2/left_end-vss_c",
                "g2.left_end",
                "v1",
                graph_rust_proto::ledare::routing::segment::Direction::LEFT as i32
            ),
        ],
        "{continuations:?}"
    );

    // Column segments go `t_bot -> v1 -> t_top` directly, with no segment between `g1` and `g2`.
    let col_segs: Vec<(&str, &str, &str)> = graph
        .segments
        .iter()
        .filter(|s| s.name.starts_with("vss_c/"))
        .map(|s| (s.name.as_str(), s.start.as_str(), s.end.as_str()))
        .collect();
    assert_eq!(
        col_segs,
        [
            ("vss_c/g1-t_top", "v1", "vss_c@t_top"),
            ("vss_c/t_bot-g1", "vss_c@t_bot", "v1"),
        ],
        "{col_segs:?}"
    );

    // `between_joins(..., t_top, g2)` resolves `g2` to the merged station and exports `vss_c/g1-t_top`.
    assert!(
        graph
            .exports
            .iter()
            .any(|e| e.net == "vss" && e.segment == "vss_c/g1-t_top"),
        "{:?}",
        graph.exports
    );

    // `no_end_pads(at = [v1, v2])` deduplicates onto the single via `v1`.
    let no_pads: Vec<&[String]> = found
        .statements
        .iter()
        .filter_map(|s| match &s.kind {
            Some(statements_rust_proto::ledare::statement::Kind::NoEndPads(r)) => {
                Some(r.at.as_slice())
            }
            _ => None,
        })
        .collect();
    assert_eq!(no_pads, [vec!["v1".to_string()].as_slice()]);

    // 2. Labelling only the second rail's via names the merged station by that label.
    let second_label = opposite
        .replace("v1 := via(vss_c)", "vss_c")
        .replace("at = [v1, v2]", "at = [v2]");
    let found_second = expanded(&second_label).expect("second-via label expands");
    closed(&found_second);
    let graph_second = found_second.graph.as_option().expect("a graph");
    assert!(
        graph_second
            .nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.name == "v2")),
        "merged station should take the written via label `v2`"
    );

    // 3. Conflicting `cuts` on the two joins of the merged station is refused; matching `cuts` passes.
    let conflict_cuts = opposite
        .replace("v1 := via(vss_c)", "v1 := via(vss_c, cuts = \"one\")")
        .replace("v2 := via(vss_c)", "v2 := via(vss_c, cuts = \"two_x\")");
    let errs = expanded(&conflict_cuts).unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("state the via v1 two ways in their `cuts`")),
        "{errs:?}"
    );
    let same_cuts = opposite
        .replace("v1 := via(vss_c)", "v1 := via(vss_c, cuts = \"one\")")
        .replace("v2 := via(vss_c)", "v2 := via(vss_c, cuts = \"one\")");
    let found_cuts = expanded(&same_cuts).expect("matching cuts expand cleanly");
    closed(&found_cuts);

    // 4. Opposite-side rail (m1) + strap (m2) on aligned rails merges into one m1..m3 via,
    //    and a within-ends rail + aligned strap merges into one rail-pin via (`Via.at`).
    let rail_plus_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1)),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), vss_c),
            ],
        ),
    ],
    straps = [strap(net("vss"), g1, vss_c, layer = "m2")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_rs = expanded(rail_plus_strap).expect("rail + aligned strap expands cleanly");
    closed(&found_rs);
    let g_rs = found_rs.graph.as_option().expect("a graph");
    assert!(
        g_rs.nodes
            .iter()
            .any(|n| matches!(&n.kind, Some(node::Kind::Via(v)) if v.name == "vss_c@g2" && v.bottom == "m1" && v.top == "m3")),
        "{:?}",
        g_rs.nodes
    );

    let within_plus_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
                right_end(u1, g1),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail(net("vss"), contacts(u2)),
            ],
        ),
    ],
    straps = [strap(net("vss"), vss_c, g2, layer = "m2")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_ws = expanded(within_plus_strap).expect("within-ends rail + aligned strap expands");
    closed(&found_ws);
    let g_ws = found_ws.graph.as_option().expect("a graph");
    assert!(
        g_ws.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(node::Kind::Via(v)) if v.name == "vss_c@g1" && v.at.as_deref() == Some("vss_c@g1.pin")
        )),
        "merged within-ends station must keep its rail pin `at`: {:?}",
        g_ws.nodes
    );

    // 5. Merged station under an inter-frame strap does not open as a single-end `rail_end` site.
    let merged_under_strap = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), vss_c),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), vss_c),
            ],
        ),
    ],
    straps = [strap(net("vss"), g1, g2, layer = "m4")],
)
"#;
    let found_ms = expanded(merged_under_strap).expect("merged station under strap expands");
    closed(&found_ms);
    assert!(
        graph_sites(&found_ms).is_empty(),
        "merged station must not become a rail_end site: {:?}",
        graph_sites(&found_ms)
    );

    // 6. Defense-in-depth in expansion (`stations.rs`) when an explicit `above`
    //    between merged aligned rail vias reaches expansion directly.
    let errs = expanded_with(opposite, |variant| {
        let v1 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("v1"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("v1");
        let v2 = variant
            .things
            .iter()
            .position(|t| t.label.as_deref() == Some("v2"))
            .map(|i| stick_frontend::Id(i as u32))
            .expect("v2");
        variant.statements.push(stick_frontend::variant::Statement {
            kind: stick_frontend::variant::StatementKind::Above {
                a: v1,
                b: v2,
                layers: None,
            },
            range: stick_frontend::Span::default(),
            why: None,
            text: "above(v1, v2)".to_string(),
        });
    })
    .unwrap_err();
    assert!(
        errs.iter()
            .any(|m| m.contains("stand at one height") && m.contains("`align_lines`")),
        "{errs:?}"
    );

    // 7. Merged m1..m4 station (m3 column joining own-frame aligned rail via m4 strap
    //    and foreign-frame aligned rail directly on m1) emits an m2 column order
    //    against an adjacent m2 column spanning that height.
    let merged_m1_m4_order = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1),
                right_end(u1, g1),
                vss_c := column(net("vss"), layer = "m3", to = ["top", "bottom"]),
                side_m2 := column(net("tail"), layer = "m2", to = "bottom"),
            ],
            rows = [
                t_top := track(wire(net("tail"), contacts(u1), side_m2)),
                u1 := row("M0", sd = "down"),
                g1 := rail(net("vss"), contacts(u1)),
            ],
        ),
        frame(
            columns = [left_end(u2, g2), right_end(u2, g2)],
            rows = [
                u2 := row("M9", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), vss_c),
            ],
        ),
    ],
    straps = [strap(net("vss"), g1, vss_c, layer = "m4")],
    statements = [align_lines(midline(g1), midline(g2))],
)
"#;
    let found_order = expanded(merged_m1_m4_order).expect("merged m1..m4 beside m2 expands");
    closed(&found_order);
    let g_order = found_order.graph.as_option().expect("a graph");
    assert!(
        g_order.nodes.iter().any(|n| matches!(
            &n.kind,
            Some(node::Kind::Via(v)) if v.name == "vss_c@g2" && v.bottom == "m1" && v.top == "m4"
        )),
        "expected merged m1..m4 via: {:?}",
        g_order.nodes
    );
    assert!(
        g_order.orders.iter().any(|o| {
            o.direction.as_known()
                == Some(graph_rust_proto::ledare::routing::spatial_order::Direction::LEFT_TO_RIGHT)
                && o.items.iter().any(|i| i == "vss_c@g2")
                && o.items.iter().any(|i| i.starts_with("side_m2/"))
                && (o.layers.is_empty() || o.layers.iter().any(|l| l == "m2"))
        }),
        "expected LEFT_TO_RIGHT order on m2 between vss_c@g2 and side_m2: {:?}",
        g_order.orders
    );
}

#[test]
fn stick_align_lines_allows_midline_across_exact_gaps_and_rejects_free_gaps() {
    let make_doc = |gap_stmts: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(vdd, loads, vss),
                right_end(vdd, loads, vss),
            ],
            rows = [
                vdd := rail(net("vdd")),
                loads := row("M3", sd = "up"),
                vss := rail(net("vss")),
            ],
        ),
        frame(
            columns = [
                left_end(pair, s),
                right_end(pair, s),
            ],
            rows = [
                pair := row("M1", sd = "down"),
                s := rail(net("vss")),
            ],
        ),
    ],
    statements = [
        {gap_stmts}
        align_lines(midline(vdd, vss), midline(s)),
    ],
)
"#
        )
    };

    // Exact gaps between `vdd` and `vss` succeed through declarations, row placement, and expansion.
    expanded(&make_doc(
        "exact_gap(vdd, loads, 2000),\n        exact_gap(loads, vss, 2000),",
    ))
    .unwrap_or_else(|e| panic!("align_lines midline across exact_gaps must succeed: {e:?}"));

    // Free gaps (omitted or least_gap) are refused during row placement.
    for (label, gap_stmts) in [
        ("no gaps", ""),
        (
            "one least_gap",
            "exact_gap(vdd, loads, 2000),\n        least_gap(loads, vss, 2000),",
        ),
    ] {
        let errs = expanded(&make_doc(gap_stmts))
            .expect_err(&format!("{label}: free gap between midline rows must fail"));
        let joined = errs.join("\n");
        assert!(
            joined.contains("depends on a free gap"),
            "{label}: expected free-gap refusal, got:\n{joined}"
        );
    }
}

#[test]
fn transitive_align_lines_through_non_rail_anchor_merges_aligned_rail_station() {
    // Splitting `align_lines(midline(g1), midline(g2), midline(g3, g4))` into
    // two `align_lines` statements connected via the non-rail anchor
    // `midline(g3, g4)` must still recognize `g1` and `g2` as one aligned rail
    // group so a shared column joining both opposing rails merges into one
    // station cleanly.
    let doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(u1, g1, l1),
                right_end(u1, g1, l1),
                vss_c := column(net("vss")),
            ],
            rows = [
                t_top := track(wire(net("vss"), vss_c, to = "left")),
                u1 := row("ME", sd = "down"),
                g1 := rail(net("vss"), contacts(u1), contacts(l1), v1 := via(vss_c)),
                l1 := row("MF", sd = "up"),
            ],
        ),
        frame(
            columns = [left_end(u2, g2, l2), right_end(u2, g2, l2)],
            rows = [
                u2 := row("MC", sd = "down"),
                g2 := rail(net("vss"), contacts(u2), contacts(l2), v2 := via(vss_c)),
                l2 := row("MD", sd = "up"),
                t_bot := track(wire(net("vss"), vss_c, to = "right")),
            ],
        ),
        frame(
            columns = [left_end(g3, n3, g4), right_end(g3, n3, g4)],
            rows = [
                g3 := rail(net("vdd")),
                n3 := row("M3", sd = "up"),
                g4 := rail(net("vss")),
            ],
        ),
    ],
    statements = [
        exact_gap(g3, n3, 2000),
        exact_gap(n3, g4, 2000),
        align_lines(midline(g1), midline(g3, g4)),
        align_lines(midline(g2), midline(g4, g3)),
        no_end_pads(at = [v1, v2], why = "merged station test"),
    ],
    interface = interface(
        ports = [
            expose(port("vss"), between_joins(vss_c, t_top, g2)),
        ],
    ),
)
"#;
    let found = expanded(doc).unwrap_or_else(|e| {
        panic!("transitive align_lines through midline(g3, g4) must merge g1/g2 station: {e:?}")
    });
    closed(&found);
    let graph = found.graph.as_option().expect("a graph");
    let vias: Vec<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(node::Kind::Via(v)) if v.name == "v1" || v.name == "v2" => Some(v.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(
        vias,
        ["v1"],
        "transitively aligned rails g1 and g2 must share one station via: {vias:?}"
    );
}

#[test]
fn align_lines_resolves_row_handle_landmark_of_and_refuses_multi_instance_row() {
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();

    let declare =
        |doc: &str| -> Result<placement_rust_proto::ledare::rows::Declarations, Vec<String>> {
            let messages = |found: Vec<stick_frontend::Diagnostic>| {
                found.into_iter().map(|d| d.message).collect()
            };
            let document = read(doc, &schema).map_err(messages)?;
            let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
            let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
            let sw = switches(&document, &parameters, pdk.clone());
            let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
            crate::declarations(&variant, "test.stk", doc).map_err(messages)
        };

    // Row-handle `landmark_of(r_left, "mid")` resolves to singleton instance "XS",
    // matching `landmark_of(part("XS"), "mid")` in transitive `align_lines`.
    let singleton_doc = r#"layout(
    frames = [
        frame(
            columns = [left_end(r_left), right_end(r_left)],
            rows = [r_left := cell(part("XS"))],
        ),
        frame(
            columns = [left_end(r_right), right_end(r_right)],
            rows = [r_right := cell(part("XU"))],
        ),
        frame(
            columns = [left_end(r_mid), right_end(r_mid)],
            rows = [r_mid := rail(net("vss"))],
        ),
    ],
    statements = [
        align_lines(landmark_of(r_left, "mid"), landmark_of(r_right, "mid")),
        align_lines(landmark_of(part("XS"), "mid"), midline(r_mid)),
    ],
)
"#;
    let decls = declare(singleton_doc)
        .unwrap_or_else(|e| panic!("singleton row-handle landmark_of must resolve: {e:?}"));
    assert_eq!(decls.align_links.len(), 2);
    let link_right = decls
        .align_links
        .iter()
        .find(|l| l.frame == 1)
        .expect("link for frame 1");
    assert_eq!(link_right.anchor.as_option().unwrap().instance, "XU");
    assert_eq!(link_right.ref_anchor.as_option().unwrap().instance, "XS");

    // Multi-instance row handle in `align_lines` is refused clearly.
    let multi_doc = r#"layout(
    frames = [
        frame(
            columns = [left_end(pair), right_end(pair)],
            rows = [pair := cells("XS | XU")],
        ),
        frame(
            columns = [left_end(r_mid), right_end(r_mid)],
            rows = [r_mid := rail(net("vss"))],
        ),
    ],
    statements = [
        align_lines(landmark_of(pair, "mid"), midline(r_mid)),
    ],
)
"#;
    let errs = declare(multi_doc).expect_err("multi-instance row handle must be refused");
    assert!(
        errs.iter().any(|e| e.contains("places multiple instances")),
        "expected multi-instance refusal, got: {errs:?}"
    );
}

#[test]
fn stick_align_lines_private_contact_set_lowers_structured_filter_and_disjoint_meets_resolve() {
    use buffa::{EnumValue, MessageField};
    use placed_rust_proto::ledare::rows::{
        Anchor, Contact, Object, PlacedInstance, PlacedPort, Row, contact::Kind as ContactKind,
    };
    use placement_rust_proto::ledare::rows::{align_anchor, pin_set};

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let mut package = Package::decode_from_slice(&runfile("FIXTURE_CIRCUIT")).unwrap();
    for module in &mut package.modules {
        if module.name == package.top
            && let Some(circuit_rust_proto::ledare::module::Body::Netlist(netlist)) =
                &mut module.body
        {
            netlist.devices.clear();
            netlist
                .instances
                .retain(|i| matches!(i.name.as_str(), "X1" | "X2"));
            netlist.intents.clear();
        }
    }
    let circuit = package.encode_to_vec();
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();

    // 1. Verify `align_lines(midline(contact_set(r_mid, ...)), ...)` lowers BOTH
    //    unfiltered default and `without_sites` to structured `AlignAnchor::CONTACT_SET`
    //    carrying the `PinSet` filter rather than a lossy empty string site key.
    let align_doc = |cs_expr: &str| {
        format!(
            r#"def mid_sub():
    return layout(
        interface = interface(
            ports = [
                forward(pin("X1.a")),
                expose(port("mid"), site(pin("X1.y"))),
                expose(
                    port("vdd"),
                    sites = {{"bus": vdd_bus, "left": vdd_l, "right": vdd_r}},
                    optional_sites = ["left", "right"],
                ),
                expose(port("vss"), site(pin("X1.vss"))),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    vdd_l := column(net("vdd"), layer = "m3", to = "top"),
                    vdd_r := column(net("vdd"), layer = "m3", to = "top"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cell(
                        part("X1"),
                        above = [
                            t_vdd := track(vdd_bus := wire(net("vdd"), contacts(s1), vdd_l, vdd_r, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward(pin("X1.a")),
            expose(port("mid"), contact_set(r_mid, net("mid"))),
            expose(port("vdd"), contact_set(r_mid, net("vdd"))),
            expose(port("vss"), contact_set(r_mid, net("vss"))),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_mid),
                right_end(r_mid),
            ],
            rows = [
                r_mid := cell(mid_sub()),
            ],
        ),
        frame(
            columns = [
                left_end(r2),
                right_end(r2),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r2 := cell(part("X2")),
            ],
        ),
    ],
    statements = [
        align_lines(midline({cs_expr}), landmark_of(part("X2"), "sig")),
    ],
)
"#
        )
    };

    let parse_variant = |src: &str| {
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let doc = read(src, &schema).unwrap_or_else(|e| panic!("read failed: {e:?}"));
        let params = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&doc, &params, pdk.clone()).expect("evaluates");
        let sw = switches(&doc, &params, pdk);
        resolve(&doc, &sw, &values, &facts).unwrap_or_else(|e| panic!("resolve failed: {e:?}"))
    };

    let v_default = parse_variant(&align_doc(r#"contact_set(r_mid, net("vdd"))"#));
    let decl_default = crate::declarations::declarations(&v_default, "align_default.stk", "")
        .unwrap_or_else(|e| panic!("default contact_set align_lines must lower cleanly: {e:?}"));
    assert_eq!(decl_default.align_links.len(), 1);
    let ref_anchor = decl_default.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    let ps_default = ref_anchor
        .contact_set
        .as_option()
        .expect("structured PinSet on CONTACT_SET anchor");
    assert_eq!(ps_default.row, "r_mid");
    assert_eq!(ps_default.net, "vdd");
    assert!(ps_default.filter.is_none());

    let v_without = parse_variant(&align_doc(
        r#"contact_set(r_mid, net("vdd"), without_sites = ["left"])"#,
    ));
    let decl_without = crate::declarations::declarations(&v_without, "align_without.stk", "")
        .unwrap_or_else(|e| {
            panic!("without_sites contact_set align_lines must lower cleanly: {e:?}")
        });
    let ref_anchor_w = decl_without.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor_w.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    let ps_without = ref_anchor_w
        .contact_set
        .as_option()
        .expect("structured PinSet on without_sites anchor");
    assert_eq!(ps_without.row, "r_mid");
    assert_eq!(ps_without.net, "vdd");
    assert!(matches!(
        &ps_without.filter,
        Some(pin_set::Filter::WithoutSites(list)) if list.sites == vec!["left"]
    ));

    // 2. Verify Stick expansion accepts disjoint private-site meets (`only_sites = ["pos"]` and
    //    `only_sites = ["neg"]`) and rejects overlapping private-site meets on resolved sites.
    let meet_doc = |meets_block: &str| {
        format!(
            r#"def cut_a():
    return layout(
        interface = interface(
            ports = [
                forward(pin("X1.a")),
                expose(port("mid"), site(pin("X1.y"))),
                expose(port("vdd"), sites = {{"pos": v_pos, "mid": v_mid, "neg": v_neg}}),
                expose(port("vss"), site(pin("X1.vss"))),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s1),
                    v_pos := column(net("vdd"), layer = "m3", to = "bottom"),
                    v_mid := column(net("vdd"), layer = "m3", to = "bottom"),
                    v_neg := column(net("vdd"), layer = "m3", to = "bottom"),
                    right_end(s1),
                ],
                rows = [
                    s1 := cell(
                        part("X1"),
                        above = [
                            t1 := track(wire(net("vdd"), contacts(s1), v_pos, v_mid, v_neg, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

def cut_b():
    return layout(
        interface = interface(
            ports = [
                expose(port("mid"), site(pin("X2.a"))),
                expose(port("vdd"), sites = {{"pos": v_pos, "mid": v_mid, "neg": v_neg}}),
                expose(port("vss"), site(pin("X2.vss"))),
            ],
        ),
        frames = [
            frame(
                columns = [
                    left_end(s2),
                    v_pos := column(net("vdd"), layer = "m3", to = "top"),
                    v_mid := column(net("vdd"), layer = "m3", to = "top"),
                    v_neg := column(net("vdd"), layer = "m3", to = "top"),
                    right_end(s2),
                ],
                rows = [
                    s2 := cell(
                        part("X2"),
                        above = [
                            t2 := track(wire(net("vdd"), contacts(s2), v_pos, v_mid, v_neg, layer = "m4")),
                        ],
                    ),
                ],
            ),
        ],
    )

layout(
    interface = interface(
        ports = [
            forward(pin("X1.a")),
            expose(port("mid"), contact_set(r_a, net("mid"))),
            expose(port("vdd"), contact_set(r_a, net("vdd"), only_sites = ["pos"])),
            expose(port("vss"), contact_set(r_a, net("vss"))),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_a, r_b),
                right_end(r_a, r_b),
                p_inn := column(net("inn"), layer = "m3", to = ["top", "bottom"]),
                p_inp := column(net("inp"), layer = "m3", to = ["top", "bottom"]),
                p_outn := column(net("outn"), layer = "m3", to = ["top", "bottom"]),
                p_outp := column(net("outp"), layer = "m3", to = ["top", "bottom"]),
            ],
            rows = [
                r_a := cell(cut_a()),
                r_b := cell(cut_b()),
            ],
        ),
    ],
    statements = [
        exact_gap(r_a, r_b, 0),
{meets_block}    ],
)
"#
        )
    };

    let make_meet_rows = || -> placed_rust_proto::ledare::rows::Rows {
        use cell_rust_proto::ledare::Shape;
        use physical_interface_rust_proto::ledare::WholeForwardRequirement;
        use placed_rust_proto::ledare::rows::object::Role;

        let shape_of = |net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
            layer: "m3".into(),
            net: net.into(),
            rect: MessageField::some(cell_rust_proto::ledare::Rect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }),
            ..Default::default()
        };
        let make_site_contact =
            |row: &str, dev: &str, net: &str, key: &str, x0: i64, y0: i64, x1: i64, y1: i64| {
                let name = if key.is_empty() {
                    format!("{row}.{dev}.{net}")
                } else {
                    format!("{row}.{dev}.{net}.{key}")
                };
                Contact {
                    name,
                    kind: EnumValue::from(ContactKind::TERMINAL),
                    device: dev.into(),
                    terminal: net.into(),
                    site_key: key.into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0,
                                x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0,
                                        y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ),
                    shape: MessageField::some(shape_of(net, x0, y0, x1, y1)),
                    ..Default::default()
                }
            };
        let mut rows = placed_rust_proto::ledare::rows::Rows::default();
        rows.rows.push(Row {
            name: "r_a".into(),
            placed_instances: vec![PlacedInstance {
                instance: "cut_a".into(),
                checked: true,
                is_subcell: true,
                ports: vec![
                    PlacedPort {
                        name: "bias".into(),
                        parent_net: "bias".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.bias".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "X1".into(),
                            child_port: "a".into(),
                            site_keys: vec![String::new()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "mid".into(),
                        parent_net: "mid".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.mid".into()],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "r_a.cut_a.vdd.pos".into(),
                            "r_a.cut_a.vdd.mid".into(),
                            "r_a.cut_a.vdd.neg".into(),
                        ],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_a.cut_a.vss".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                make_site_contact("r_a", "cut_a", "bias", "", 100, 1000, 300, 1200),
                make_site_contact("r_a", "cut_a", "mid", "", 400, 1000, 600, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "pos", 700, 1000, 900, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "mid", 1000, 1000, 1200, 1200),
                make_site_contact("r_a", "cut_a", "vdd", "neg", 1300, 1000, 1500, 1200),
                make_site_contact("r_a", "cut_a", "vss", "", 1600, 1000, 1800, 1200),
            ],
            ..Default::default()
        });
        rows.rows.push(Row {
            name: "r_b".into(),
            placed_instances: vec![PlacedInstance {
                instance: "cut_b".into(),
                checked: true,
                is_subcell: true,
                ports: vec![
                    PlacedPort {
                        name: "vdd".into(),
                        parent_net: "vdd".into(),
                        single_unnamed_site: false,
                        contacts: vec![
                            "r_b.cut_b.vdd.pos".into(),
                            "r_b.cut_b.vdd.mid".into(),
                            "r_b.cut_b.vdd.neg".into(),
                        ],
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: true,
                        contacts: vec!["r_b.cut_b.vss".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                make_site_contact("r_b", "cut_b", "vdd", "pos", 700, 800, 900, 1000),
                make_site_contact("r_b", "cut_b", "vdd", "mid", 1000, 800, 1200, 1000),
                make_site_contact("r_b", "cut_b", "vdd", "neg", 1300, 800, 1500, 1000),
                make_site_contact("r_b", "cut_b", "vss", "", 1600, 800, 1800, 1000),
            ],
            ..Default::default()
        });
        for row_name in ["r_a", "r_b"] {
            rows.objects.push(Object {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                role: EnumValue::from(Role::BOUND),
                rect: MessageField::some(cell_rust_proto::ledare::Rect {
                    x0: 0,
                    y0: 0,
                    x1: 2000,
                    y1: 2000,
                    ..Default::default()
                }),
                ..Default::default()
            });
            rows.anchors.push(Anchor {
                name: format!("row.{row_name}"),
                row: row_name.into(),
                ..Default::default()
            });
        }
        rows
    };

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
    };

    let disjoint_variant = parse_variant(&meet_doc(
        r#"        meet(contact_set(r_a, net("vdd"), only_sites = ["pos"]), contact_set(r_b, net("vdd"), only_sites = ["pos"])),
        meet(contact_set(r_a, net("vdd"), only_sites = ["neg"]), contact_set(r_b, net("vdd"), only_sites = ["neg"])),
"#,
    ));
    let expanded_ok = crate::expand_freeing(
        &disjoint_variant,
        &make_meet_rows(),
        &facts,
        &crate::Free::Nothing,
    )
    .map_err(messages)
    .expect("disjoint private-site meets must expand cleanly");
    assert_eq!(expanded_ok.meets.len(), 2);
    assert_eq!(expanded_ok.meets[0].a, vec!["r_a.cut_a.vdd.pos"]);
    assert_eq!(expanded_ok.meets[1].a, vec!["r_a.cut_a.vdd.neg"]);

    let overlap_variant = parse_variant(&meet_doc(
        r#"        meet(contact_set(r_a, net("vdd"), only_sites = ["pos", "mid"]), contact_set(r_b, net("vdd"), only_sites = ["pos", "mid"])),
        meet(contact_set(r_a, net("vdd"), only_sites = ["mid", "neg"]), contact_set(r_b, net("vdd"), only_sites = ["mid", "neg"])),
"#,
    ));
    let overlap_errs = crate::expand_freeing(
        &overlap_variant,
        &make_meet_rows(),
        &facts,
        &crate::Free::Nothing,
    )
    .map_err(messages)
    .expect_err("overlapping private-site meets must fail on resolved site");
    let joined = overlap_errs.join("\n");
    assert!(
        joined.contains("r_a.cut_a.vdd.mid") && joined.contains("already participates in"),
        "{joined}"
    );
}

#[test]
fn stick_align_lines_contact_set_lowers_inner_and_outer_parts() {
    use placement_rust_proto::ledare::rows::{align_anchor, contact_part};

    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();

    let parse_and_declare = |doc: &str| {
        let document = read(doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let decls = crate::declarations(&variant, "test.stk", doc).unwrap();
        (variant, decls)
    };

    let doc = r#"
layout(
    frames = [
        frame(
            columns = [left_end(r_l), right_end(r_l)],
            rows = [
                r_l := cells("XS | XV", mirrored = [part("XV")]),
            ],
        ),
        frame(
            columns = [left_end(m1, r_tap), right_end(m1, r_tap)],
            rows = [
                m1 := row("M0", sd = "down"),
                r_tap := rail(net("vss"), contacts(m1)),
            ],
        ),
    ],
    statements = [
        align_lines(midline(inner(contact_set(left(r_l), net("vss")), 99)), midline(r_tap)),
    ],
)
"#;
    let (_variant, decls) = parse_and_declare(doc);
    assert_eq!(decls.align_links.len(), 1);
    let ref_anchor = decls.align_links[0]
        .ref_anchor
        .as_option()
        .expect("ref_anchor");
    assert_eq!(
        ref_anchor.kind.as_known(),
        Some(align_anchor::Kind::CONTACT_SET)
    );
    assert_eq!(ref_anchor.contact_parts.len(), 1);
    assert_eq!(
        ref_anchor.contact_parts[0].end.as_known(),
        Some(contact_part::End::INNER)
    );
    assert_eq!(ref_anchor.contact_parts[0].count, 99);

    // Distinct `inner` vs `outer` anchors on the same row/half/net must NOT merge
    // unrelated rails in `aligned_rail_groups()`.
    let distinct_doc = r#"
layout(
    frames = [
        frame(
            columns = [left_end(r_l), right_end(r_l)],
            rows = [
                r_l := cells("XS | XV", mirrored = [part("XV")]),
            ],
        ),
        frame(
            columns = [left_end(m1, r_tap1), right_end(m1, r_tap1)],
            rows = [
                m1 := row("M0", sd = "down"),
                r_tap1 := rail(net("vss"), contacts(m1)),
            ],
        ),
        frame(
            columns = [left_end(m2, r_tap2), right_end(m2, r_tap2)],
            rows = [
                m2 := row("M0", sd = "down"),
                r_tap2 := rail(net("vss"), contacts(m2)),
            ],
        ),
    ],
    statements = [
        align_lines(midline(inner(contact_set(left(r_l), net("vss")))), midline(r_tap1)),
        align_lines(midline(outer(contact_set(left(r_l), net("vss")))), midline(r_tap2)),
    ],
)
"#;
    let distinct_document = read(distinct_doc, &schema).unwrap();
    let distinct_values = evaluate(&distinct_document, &parameters, pdk.clone()).unwrap();
    let distinct_sw = switches(&distinct_document, &parameters, pdk);
    let distinct_variant =
        resolve(&distinct_document, &distinct_sw, &distinct_values, &facts).unwrap();
    assert!(
        distinct_variant.aligned_rail_groups().is_empty(),
        "inner(...) and outer(...) on the same contact_set must stay distinct in \
         aligned_rail_groups"
    );
    let distinct_errs = crate::declarations(&distinct_variant, "test.stk", distinct_doc)
        .expect_err("aligning one frame on both inner(...) and outer(...) must be refused");
    assert!(
        distinct_errs
            .iter()
            .any(|d| d.message.contains("aligns frame `r_l` on a different line")),
        "{distinct_errs:?}"
    );
}
