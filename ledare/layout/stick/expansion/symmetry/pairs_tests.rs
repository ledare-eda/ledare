// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of the nodes and the cells' pins that a statement pairs, the joins
//! of one statement on several tracks reconciled among them.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, runfile};

#[test]
fn mirror_y_columns_emits_correspondence_and_deduplicates_contacts_of_an_among() {
    // Columns standing beside contacts under `mirror_y(columns = {on_c: op_c})`
    // emit `(on_c@t_up, op_c@t_dn)` in the `MIRROR_Y` correspondence.
    let beside = "layout(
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
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let found = expanded(beside).unwrap();
    closed(&found);
    let graph = found.graph.as_option().unwrap();
    let corr = &graph.correspondences[0];
    assert_eq!(
        corr.transform.as_known(),
        Some(graph_rust_proto::ledare::routing::correspondence::Transform::MIRROR_Y)
    );
    let pairs: Vec<(&str, &str)> = corr
        .pairs
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        pairs.contains(&("on_c@t_up", "op_c@t_dn")) || pairs.contains(&("op_c@t_dn", "on_c@t_up")),
        "{pairs:?}"
    );
    // Where paired columns stand in an `among` with a single contact, the
    // contact's via is the column's station and appears once in `pairs`.
    let among = beside
        .replace(
            "wire(net(\"outn\"), contacts(upper), on_c)",
            "wire(net(\"outn\"), among(contacts(upper), on_c))",
        )
        .replace(
            "wire(net(\"outp\"), contacts(lower), op_c)",
            "wire(net(\"outp\"), among(contacts(lower), op_c))",
        )
        .replace(
            "                right_end(rail_u, upper, ground, lower, rail_l),\n                vss_c := column(net(\"vss\")),\n                on_c := column(net(\"outn\"), to = \"top\"),\n                op_c := column(net(\"outp\"), to = \"bottom\"),",
            "                on_c := column(net(\"outn\"), to = \"top\"),\n                op_c := column(net(\"outp\"), to = \"bottom\"),\n                right_end(rail_u, upper, ground, lower, rail_l),\n                vss_c := column(net(\"vss\")),",
        );
    let found_b = expanded(&among).unwrap();
    closed(&found_b);
    let corr_b = &found_b.graph.as_option().unwrap().correspondences[0];
    let unique: std::collections::BTreeSet<(&str, &str)> = corr_b
        .pairs
        .iter()
        .map(|p| {
            if p.first <= p.second {
                (p.first.as_str(), p.second.as_str())
            } else {
                (p.second.as_str(), p.first.as_str())
            }
        })
        .collect();
    assert_eq!(unique.len(), corr_b.pairs.len(), "{:?}", corr_b.pairs);
}

#[test]
fn mirror_y_columns_emits_matched_edge_boundaries_when_interior_joins_unmatched() {
    // Reproduces Finding 1: `t_dn` adds `to = "right"` so the interior column
    // stations have mismatched horizontal directions and do not pair, while
    // `on_c.top` and `op_c.bottom` stay matched and must be emitted in the
    // `MIRROR_Y` correspondence to keep both columns at one x.
    let text = "layout(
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
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c, to = \"right\")),
                rail_l := rail(net(\"vss\"), vss_c),
            ],
            symmetry = [
                mirror_y(nets = schematic(), columns = {on_c: op_c}),
            ],
        ),
    ],
)
";
    let found = expanded(text).expect("expanded");
    let graph = found.graph.as_option().expect("graph");
    let corr = &graph.correspondences[0];
    let pairs: Vec<(&str, &str)> = corr
        .pairs
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        pairs.contains(&("on_c.top", "op_c.bottom"))
            || pairs.contains(&("op_c.bottom", "on_c.top")),
        "expected matched top/bottom boundary pair in correspondence: {pairs:?}"
    );
}

#[test]
fn mirror_x_self_pair_column_does_not_emit_top_boundary_pair() {
    // Re-review Finding 1 (`legacy_mirror_x_boundary.stk`): top/bottom boundary
    // pairs are emitted only for explicit, distinct `mirror_y(columns = ...)`
    // pairs; `mirror_x(columns = {centre: centre, off: off})` must not emit
    // `off.top ~ off.top` when `off`'s interior join is unmatched.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(strips),
                centre := column(net(\"vss\"), layer = \"m4\", to = \"top\", centred_on = contact_set(strips, net(\"vss\"))),
                right_end(strips),
                off := column(net(\"mid\"), to = \"top\"),
            ],
            rows = [
                strips := cell(part(\"XV\")),
            ],
            straps = [
                strap(net(\"vss\"), among(contacts(strips), centre), layer = \"m3\"),
                strap(net(\"mid\"), contacts(strips), off, layer = \"m3\"),
            ],
            symmetry = [
                mirror_x(columns = {centre: centre, off: off}),
            ],
        ),
    ],
)
";
    let found = expanded(text).expect("legacy mirror_x expanded");
    let corr = &found.graph.as_option().expect("graph").correspondences[0];
    assert!(
        !corr
            .pairs
            .iter()
            .any(|p| p.first == "off.top" || p.second == "off.top"),
        "expected no `off.top` boundary pair in mirror_x correspondence: {:?}",
        corr.pairs
    );
}

#[test]
fn symmetry_records_cell_pin_pairs_for_mirror_x_half_turn_and_within_only() {
    // 1. Node-less `mirror_x` with forwarded child pins (no routing nodes at all):
    //    `cell_pin_pairs` records paired cell contacts across both rows.
    let node_less = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                right_end(upper, lower),
            ],
            rows = [
                upper := cell(part(\"X7\")),
                lower := cell(part(\"X9\")),
            ],
            symmetry = [
                mirror_x(nets = {net(\"inp\"): net(\"inn\"), net(\"outp\"): net(\"outn\")}, within = [upper, lower]),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"inp\"), pins = {\"u\": pin(port(\"X7.p\")), \"l\": pin(port(\"X9.p\"))}),
            expose(port(\"inn\"), pins = {\"u\": pin(port(\"X7.q\")), \"l\": pin(port(\"X9.q\"))}),
            expose(port(\"outp\"), pins = {\"u\": pin(port(\"X7.l\")), \"l\": pin(port(\"X9.l\"))}),
            expose(port(\"outn\"), pins = {\"u\": pin(port(\"X7.r\")), \"l\": pin(port(\"X9.r\"))}),
        ],
        requires_from_parent = [
            connect(port(\"inp\"), all_pins = True),
            connect(port(\"inn\"), all_pins = True),
            connect(port(\"outp\"), all_pins = True),
            connect(port(\"outn\"), all_pins = True),
        ],
    ),
)
";
    let found = expanded(node_less).expect("node-less cell mirror_x expands");
    assert_eq!(found.cell_pin_pairs.len(), 1);
    let pairs: Vec<(&str, &str)> = found.cell_pin_pairs[0]
        .pins
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert_eq!(
        pairs,
        vec![("upper.X7.r", "upper.X7.l"), ("lower.X9.r", "lower.X9.l")],
        "expected paired pins from node-less pass_through cells, got {pairs:?}"
    );

    // 2. Real `half_turn` over two distinct placed cell rows (`XV` and `XW`
    //    turned 180): `cell_pin_pairs` records their half-turn pin pairs.
    let half_turn_src = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                b := column(net(\"mid\"), layer = \"m4\", unordered = [lower], to = \"top\"),
                a := column(net(\"mid\"), layer = \"m4\", unordered = [upper], to = \"bottom\"),
                right_end(upper, lower),
            ],
            rows = [
                upper := cell(
                    part(\"XV\"),
                    above = [t_up := track(wire(net(\"mid\"), among(contacts(upper), a), layer = \"m4\"))],
                ),
                lower := cell(
                    part(\"XW\"),
                    turned = 180,
                    below = [
                        t_low := track(wire(net(\"mid\"), among(contacts(lower), b), layer = \"m4\")),
                    ],
                ),
            ],
            symmetry = [
                half_turn(columns = {a: b}),
            ],
        ),
    ],
)
";
    let found = expanded(half_turn_src).expect("half_turn over cells expands");
    assert_eq!(found.cell_pin_pairs.len(), 1);
    assert_eq!(found.cell_pin_pairs[0].name, "half_turn(columns = {a: b})");
    let ht_pairs: Vec<(&str, &str)> = found.cell_pin_pairs[0]
        .pins
        .iter()
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        ht_pairs.contains(&("upper.XV.h", "lower.XW.h"))
            && ht_pairs.contains(&("upper.XV.d", "lower.XW.d"))
            && ht_pairs.contains(&("upper.XV.s", "lower.XW.s")),
        "expected half_turn cell pin pairs, got {ht_pairs:?}"
    );

    // 3. `within` excludes rows outside its scope (`lower` and `outside` are
    //    NOT paired).
    let with_outside = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, outside),
                right_end(upper, lower, outside),
            ],
            rows = [
                upper := cell(part(\"X7\")),
                lower := cell(part(\"X9\")),
                outside := cell(part(\"XT\")),
            ],
            symmetry = [
                mirror_x(nets = {net(\"inp\"): net(\"inn\"), net(\"outp\"): net(\"outn\")}, within = [upper, upper]),
            ],
        ),
    ],
    interface = interface(
        exports = [
            expose(port(\"inp\"), pins = {\"u\": pin(port(\"X7.p\")), \"l\": pin(port(\"X9.p\"))}),
            expose(port(\"inn\"), pins = {\"u\": pin(port(\"X7.q\")), \"l\": pin(port(\"X9.q\"))}),
            expose(port(\"outp\"), pins = {\"u\": pin(port(\"X7.l\")), \"l\": pin(port(\"X9.l\"))}),
            expose(port(\"outn\"), pins = {\"u\": pin(port(\"X7.r\")), \"l\": pin(port(\"X9.r\"))}),
            expose(port(\"bias\"), pin(port(\"XT.c\"))),
        ],
        requires_from_parent = [
            connect(port(\"inp\"), all_pins = True),
            connect(port(\"inn\"), all_pins = True),
            connect(port(\"outp\"), all_pins = True),
            connect(port(\"outn\"), all_pins = True),
        ],
    ),
)
";
    let found = expanded(with_outside).expect("within-scoped cells expand");
    let all_pins: Vec<(&str, &str)> = found
        .cell_pin_pairs
        .iter()
        .flat_map(|g| g.pins.iter().map(|p| (p.first.as_str(), p.second.as_str())))
        .collect();
    assert_eq!(all_pins, vec![("upper.X7.r", "upper.X7.l")]);
}

#[test]
fn symmetry_merges_unfiltered_default_and_filtered_optional_pin_joins_in_either_order() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_order = |straps: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                right_end(pair),
            ],
            rows = [
                pair := cells("XS | XU", mirrored = [part("XU")]),
            ],
            straps = [
                {straps}
            ],
            symmetry = [
                mirror_x(),
            ],
        ),
    ],
)
"#
        );
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(&doc, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        let row = rows
            .rows
            .iter_mut()
            .find(|r| r.name == "pair")
            .expect("pair row");
        for (device, specs) in [
            (
                "XS",
                [
                    ("left", -2200i64, -2000i64, false),
                    ("right", -600i64, -400i64, false),
                    ("bus", -1400i64, -1000i64, true),
                ],
            ),
            (
                "XU",
                [
                    ("left", 2000i64, 2200i64, false),
                    ("right", 400i64, 600i64, false),
                    ("bus", 1000i64, 1400i64, true),
                ],
            ),
        ] {
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .cloned()
                .expect("base s contact");
            let y0 = base.shape.as_option().unwrap().rect.as_option().unwrap().y0;
            let y1 = base.shape.as_option().unwrap().rect.as_option().unwrap().y1;
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (pin_key, x0, x1, optional_pin) in specs {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{pin_key}");
                c.pin_key = pin_key.to_string();
                c.optional_pin = optional_pin;
                c.checked_pin = true;
                if let Some(s) = c.shape.as_option_mut() {
                    s.layer = "m3".to_string();
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0,
                        x1,
                        y1,
                        ..Default::default()
                    });
                }
                c.pin_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                row.contacts.push(c);
            }
        }
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    let default_first = r#"strap(net("vss"), contacts(pair), layer = "m4"),
                strap(net("vss"), contacts(pair, key = "bus"), layer = "m5"),"#;
    let optional_first = r#"strap(net("vss"), contacts(pair, key = "bus"), layer = "m5"),
                strap(net("vss"), contacts(pair), layer = "m4"),"#;

    for (label, straps) in [
        ("default_first", default_first),
        ("optional_first", optional_first),
    ] {
        let found = run_order(straps).unwrap_or_else(|e| {
            panic!("{label}: disjoint default + optional straps must expand: {e:?}")
        });
        let pairs: Vec<(String, String)> = found
            .graph
            .as_option()
            .unwrap()
            .correspondences
            .iter()
            .flat_map(|c| {
                c.pairs
                    .iter()
                    .map(|p| (p.first.clone(), p.second.clone()))
                    .collect::<Vec<_>>()
            })
            .collect();
        let has_pair = |k: &str| {
            let needle_a = format!("XS.s.{k}");
            let needle_b = format!("XU.s.{k}");
            pairs.iter().any(|(a, b)| {
                (a.contains(&needle_a) && b.contains(&needle_b))
                    || (a.contains(&needle_b) && b.contains(&needle_a))
            })
        };
        assert!(
            has_pair("left") && has_pair("right") && has_pair("bus"),
            "{label}: mirror_x must retain all three pin pairs (left, right, bus), got: {pairs:?}"
        );
    }
}

#[test]
fn stacked_checked_pins_reuse_one_to_one_cell_pin_matches_in_routing_correspondences() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_sym = |sym_stmt: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
            ],
            straps = [
                strap(
                    net("vss"),
                    contacts(r_top),
                    contacts(r_bot),
                    layer = "m4",
                ),
                strap(
                    net("vss"),
                    contacts(r_top, key = "bus"),
                    contacts(r_bot, key = "bus"),
                    layer = "m5",
                ),
            ],
            symmetry = [
                {sym_stmt},
            ],
        ),
    ],
)
"#
        );
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(&doc, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &sw, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        for (row_name, device, normal_y, bus_y) in [
            ("r_top", "XS", (4000i64, 4400i64), (4800i64, 5200i64)),
            ("r_bot", "XV", (1000i64, 1400i64), (200i64, 600i64)),
        ] {
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == row_name)
                .expect("row");
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (pin_key, (y0, y1), optional) in [("normal", normal_y, false), ("bus", bus_y, true)]
            {
                let mut c = base.clone();
                c.name = format!("{row_name}.{device}.s.{pin_key}");
                c.pin_key = pin_key.into();
                c.checked_pin = true;
                c.optional_pin = optional;
                c.pin_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: 200,
                        x1: 1000,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                if let Some(s) = c.shape.as_option_mut() {
                    s.layer = "m3".into();
                    s.rect = MessageField::some(ProtoRect {
                        x0: 200,
                        y0,
                        x1: 1000,
                        y1,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    // 1. `half_turn(about = ...)` with vertically stacked `normal` and `bus` pins
    //    must pair `normal <-> normal` and `bus <-> bus` in the routing graph, never
    //    `bus <-> normal`.
    let ht = run_sym(
        r#"half_turn(about = [
            contact_set(r_top, net("vss"), key = "normal"),
            contact_set(r_bot, net("vss"), key = "normal"),
        ])"#,
    )
    .unwrap_or_else(|e| panic!("stacked half_turn with about must expand: {e:?}"));
    let ht_pairs: Vec<(String, String)> = ht
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| {
            c.pairs
                .iter()
                .map(|p| (p.first.clone(), p.second.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        ht_pairs
            .iter()
            .any(|(a, b)| a.contains("XS.s.normal") && b.contains("XV.s.normal")),
        "expected normal <-> normal routing pair, got: {ht_pairs:?}"
    );
    assert!(
        ht_pairs
            .iter()
            .any(|(a, b)| a.contains("XS.s.bus") && b.contains("XV.s.bus")),
        "expected bus <-> bus routing pair, got: {ht_pairs:?}"
    );
    assert!(
        !ht_pairs.iter().any(|(a, b)| {
            (a.contains("bus") && b.contains("normal"))
                || (a.contains("normal") && b.contains("bus"))
        }),
        "must never emit contradictory bus <-> normal routing pair, got: {ht_pairs:?}"
    );

    // 2. `mirror_y()` without known vertical centre must emit zero contradictory
    //    routing pairs for the stacked pins and list all four in `unpaired`.
    let my =
        run_sym("mirror_y()").unwrap_or_else(|e| panic!("stacked mirror_y must expand: {e:?}"));
    let my_pairs: Vec<(String, String)> = my
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .iter()
        .flat_map(|c| {
            c.pairs
                .iter()
                .map(|p| (p.first.clone(), p.second.clone()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        my_pairs.is_empty(),
        "stacked mirror_y without vertical centre must emit no contradictory routing pairs, got: \
         {my_pairs:?}"
    );
    let unpaired_contacts: Vec<&str> = my.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in [
        "r_top.XS.s.normal",
        "r_top.XS.s.bus",
        "r_bot.XV.s.normal",
        "r_bot.XV.s.bus",
    ] {
        assert!(
            unpaired_contacts.contains(&expected),
            "expected {expected} in unpaired, got: {unpaired_contacts:?}"
        );
    }

    // 3. Mixed case: stacked `normal`/`bus` at x = 200..1000 PLUS unstacked
    //    `solo` at x = 1600..2400 under `mirror_y()`. Only `solo` pairs, all
    //    four stacked pins are listed unpaired, and automatic centre discovery
    //    must select `(solo, solo)` rather than the unpaired `(normal, normal)`.
    let mixed_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
            ],
            straps = [
                strap(
                    net("vss"),
                    contacts(r_top),
                    contacts(r_bot),
                    layer = "m4",
                ),
                strap(
                    net("vss"),
                    contacts(r_top, key = "bus"),
                    contacts(r_bot, key = "bus"),
                    layer = "m5",
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let pool = Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
    let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
    let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
    let circuit = runfile("FIXTURE_CIRCUIT");
    let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
        .unwrap()
        .without_port_pin_check();
    let pdk = Pdk::new("gf180mcuD");
    let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
    let document = read(mixed_doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", mixed_doc).unwrap();
    let mut mixed_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();
    for (row_name, device, specs) in [
        (
            "r_top",
            "XS",
            [
                ("normal", 200i64, 1000i64, 4000i64, 4400i64, false),
                ("bus", 200i64, 1000i64, 4800i64, 5200i64, true),
                ("solo", 1600i64, 2400i64, 4400i64, 4800i64, false),
            ],
        ),
        (
            "r_bot",
            "XV",
            [
                ("normal", 200i64, 1000i64, 200i64, 600i64, false),
                ("bus", 200i64, 1000i64, 1000i64, 1400i64, true),
                ("solo", 1600i64, 2400i64, 600i64, 1000i64, false),
            ],
        ),
    ] {
        let row = mixed_rows
            .rows
            .iter_mut()
            .find(|r| r.name == row_name)
            .expect("row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (pin_key, x0, x1, y0, y1, optional) in specs {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{pin_key}");
            c.pin_key = pin_key.into();
            c.checked_pin = true;
            c.optional_pin = optional;
            c.pin_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
                        y0,
                        y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            });
            if let Some(s) = c.shape.as_option_mut() {
                s.layer = "m3".into();
                s.rect = MessageField::some(ProtoRect {
                    x0,
                    y0,
                    x1,
                    y1,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }
    let mixed = crate::expand(&variant, &mixed_rows, &facts)
        .map_err(messages)
        .unwrap_or_else(|e| panic!("mixed stacked + solo mirror_y must expand: {e:?}"));
    let corr = mixed
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about = corr.about.as_option().expect("automatic about");
    assert_eq!(about.first, "r_top.XS.s.solo");
    assert_eq!(about.second, "r_bot.XV.s.solo");
    assert_eq!(corr.pairs.len(), 1);
    assert!(corr.pairs[0].first.contains("XS.s.solo"));
    assert!(corr.pairs[0].second.contains("XV.s.solo"));
}

#[test]
fn filtered_track_wires_reconcile_whole_row_and_cross_track_cell_pin_matches() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};
    use std::collections::BTreeSet;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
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
    let circuit_pkg = Package::decode_from_slice(&circuit).unwrap();
    let pdk_desc = PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap();
    let fixture_cells = Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap();

    let run_case_result =
        |doc: &str,
         top_pins: &[(&str, i64, i64, i64, i64, bool)],
         bot_pins: &[(&str, i64, i64, i64, i64, bool)]| {
            let document = read(doc, &schema).unwrap();
            let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
            let sw = switches(&document, &parameters, pdk.clone());
            let variant = resolve(&document, &sw, &values, &facts).unwrap();
            let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
            let mut placed_rows = stick_expansion_testing::placed(
                declarations,
                &circuit_pkg,
                &pdk_desc,
                &fixture_cells,
            )
            .unwrap();
            for (row_name, device, specs) in [("r_top", "XS", top_pins), ("r_bot", "XV", bot_pins)]
            {
                let row = placed_rows
                    .rows
                    .iter_mut()
                    .find(|r| r.name == row_name)
                    .expect("row");
                let base = row
                    .contacts
                    .iter()
                    .find(|c| c.device == device && c.terminal == "s")
                    .expect("s contact")
                    .clone();
                row.contacts
                    .retain(|c| !(c.device == device && c.terminal == "s"));
                for &(pin_key, x0, x1, y0, y1, optional) in specs {
                    let mut c = base.clone();
                    c.name = format!("{row_name}.{device}.s.{pin_key}");
                    c.pin_key = pin_key.into();
                    c.checked_pin = true;
                    c.optional_pin = optional;
                    c.pin_region = MessageField::some(CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0,
                            x1,
                            y_intervals: vec![YInterval {
                                y0,
                                y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                    if let Some(s) = c.shape.as_option_mut() {
                        s.layer = "m3".into();
                        s.rect = MessageField::some(ProtoRect {
                            x0,
                            y0,
                            x1,
                            y1,
                            ..Default::default()
                        });
                    }
                    row.contacts.push(c);
                }
            }
            crate::expand(&variant, &placed_rows, &facts).map_err(messages)
        };
    let run_case = |doc: &str,
                    top_pins: &[(&str, i64, i64, i64, i64, bool)],
                    bot_pins: &[(&str, i64, i64, i64, i64, bool)]| {
        run_case_result(doc, top_pins, bot_pins)
            .unwrap_or_else(|e| panic!("expansion failed: {e:?}"))
    };

    // 1. Two stacked default pins (`normal`, `bus`) on each row, mirrored m4
    //    track wires selecting `key = "normal"`. Unrouted whole-row
    //    defaults must not mark `normal` unpaired or erase the automatic centre.
    let single_filtered_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire(net("vss"), contacts(r_top, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
                t_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out1 = run_case(
        single_filtered_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, false),
        ],
    );
    let corr1 = out1
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about1 = corr1.about.as_option().expect("automatic about");
    assert_eq!(about1.first, "r_top.XS.s.normal");
    assert_eq!(about1.second, "r_bot.XV.s.normal");
    assert!(
        out1.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out1.unpaired
    );
    let s_pairs1: Vec<(&str, &str)> = out1
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs1, vec![("r_top.XS.s.normal", "r_bot.XV.s.normal")]);

    // 2. `normal` default + `bus` optional; upper track selects `normal` and
    //    lower track selects `bus`. Expansion must record ONLY the single
    //    one-to-one pair `XS.s.normal <-> XV.s.bus` and never assign two
    //    partners to `XS.s.normal`.
    let asymmetric_filtered_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire(net("vss"), contacts(r_top, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
                t_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "bus"), free_end("left"), free_end("right"), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out2 = run_case(
        asymmetric_filtered_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, true),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, true),
        ],
    );
    let corr2 = out2
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about2 = corr2.about.as_option().expect("automatic about");
    assert_eq!(about2.first, "r_top.XS.s.normal");
    assert_eq!(about2.second, "r_bot.XV.s.bus");
    assert!(
        out2.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out2.unpaired
    );
    let s_pairs2: Vec<(&str, &str)> = out2
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs2, vec![("r_top.XS.s.normal", "r_bot.XV.s.bus")]);

    // 3. Cross-track conflict: track pair 1 maps `normal <-> bus` while track
    //    pair 2 maps `normal <-> normal`, alongside an unambiguous `solo` pair.
    //    Reconciliation must drop both conflicting `normal` pairs, list all
    //    three conflicting contacts unpaired, and keep `solo` as the centre.
    let conflicting_tracks_doc = r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
            ],
            rows = [
                t1_top := track(
                    wire(net("vss"), contacts(r_top, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                t2_top := track(
                    wire(net("vss"), contacts(r_top, key = "normal"), free_end("left"), free_end("right"), layer = "m5"),
                ),
                t3_top := track(
                    wire(net("vss"), contacts(r_top, key = "solo"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
                t3_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "solo"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                t2_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "normal"), free_end("left"), free_end("right"), layer = "m5"),
                ),
                t1_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "bus"), free_end("left"), free_end("right"), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out3 = run_case(
        conflicting_tracks_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, true),
            ("solo", 1600, 2400, 4400, 4800, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 200, 1000, 1000, 1400, true),
            ("solo", 1600, 2400, 600, 1000, false),
        ],
    );
    let corr3 = out3
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about3 = corr3.about.as_option().expect("automatic about");
    assert_eq!(about3.first, "r_top.XS.s.solo");
    assert_eq!(about3.second, "r_bot.XV.s.solo");
    let s_pairs3: Vec<(&str, &str)> = out3
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs3, vec![("r_top.XS.s.solo", "r_bot.XV.s.solo")]);
    let unpaired3: BTreeSet<&str> = out3.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in ["r_top.XS.s.normal", "r_bot.XV.s.normal", "r_bot.XV.s.bus"] {
        assert!(
            unpaired3.contains(expected),
            "expected {expected} in unpaired, got: {unpaired3:?}"
        );
    }

    // 4. Missing mirror bucket on track pair 1 (`bus` at x = 2800..3600) must
    //    feed unmatched `XS.s.normal` and `XV.s.bus` into statement-wide
    //    reconciliation so `XS.s.normal` never appears simultaneously in
    //    `cell_pin_pairs` (or track 2's routing pairs) and `unpaired`.
    let out4 = run_case(
        conflicting_tracks_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 2800, 3600, 4800, 5200, true),
            ("solo", 1600, 2400, 4400, 4800, false),
        ],
        &[
            ("normal", 200, 1000, 200, 600, false),
            ("bus", 2800, 3600, 1000, 1400, true),
            ("solo", 1600, 2400, 600, 1000, false),
        ],
    );
    let corr4 = out4
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about4 = corr4.about.as_option().expect("automatic about");
    assert_eq!(about4.first, "r_top.XS.s.solo");
    assert_eq!(about4.second, "r_bot.XV.s.solo");
    let s_pairs4: Vec<(&str, &str)> = out4
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(s_pairs4, vec![("r_top.XS.s.solo", "r_bot.XV.s.solo")]);
    assert!(
        corr4
            .pairs
            .iter()
            .all(|p| !p.first.contains(".normal") && !p.second.contains(".normal")),
        "track 2 vias for unmatched normal pin must not be paired: {:?}",
        corr4.pairs
    );
    assert!(
        corr4
            .pairs
            .iter()
            .any(|p| p.first.contains("XS.s.solo.via") && p.second.contains("XV.s.solo.via")),
        "expected solo via pair in correspondence: {:?}",
        corr4.pairs
    );
    let unpaired4: BTreeSet<&str> = out4.unpaired.iter().map(|u| u.contact.as_str()).collect();
    for expected in ["r_top.XS.s.normal", "r_bot.XV.s.normal", "r_bot.XV.s.bus"] {
        assert!(
            unpaired4.contains(expected),
            "expected {expected} in unpaired, got: {unpaired4:?}"
        );
    }

    // 5. Mixed routed and unrouted exports: mirrored track wires route only
    //    `normal` while `interface` exports both `normal` and `bus` on both
    //    rows. Already-routed `normal` must be excluded from the unrouted
    //    export matching pass so both `normal` and `bus` pair cleanly and
    //    automatic centre discovery keeps `normal`.
    let mixed_routed_exported_doc = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(
                port("vss"),
                pins = {
                    "top_normal": pin(port("XS.s"), key = "normal"),
                    "top_bus": pin(port("XS.s"), key = "bus"),
                    "bot_normal": pin(port("XV.s"), key = "normal"),
                    "bot_bus": pin(port("XV.s"), key = "bus"),
                },
            ),
        ],
        requires_from_parent = [
            connect(port("vss"), all_pins = True),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                right_end(r_top, r_bot),
                p_bias := column(net("bias"), to = ["top", "bottom"]),
                p_inn := column(net("inn"), to = ["top", "bottom"]),
                p_inp := column(net("inp"), to = ["top", "bottom"]),
                p_mid := column(net("mid"), to = ["top", "bottom"]),
                p_outn := column(net("outn"), to = ["top", "bottom"]),
                p_outp := column(net("outp"), to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), to = ["top", "bottom"]),
            ],
            rows = [
                t_top := track(
                    wire(net("vss"), contacts(r_top, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
                t_bot := track(
                    wire(net("vss"), contacts(r_bot, key = "normal"), free_end("left"), free_end("right"), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#;
    let out5 = run_case(
        mixed_routed_exported_doc,
        &[
            ("normal", 200, 1000, 4000, 4400, false),
            ("bus", 200, 1000, 4800, 5200, false),
        ],
        &[
            ("normal", 200, 1000, 1000, 1400, false),
            ("bus", 200, 1000, 200, 600, false),
        ],
    );
    let corr5 = out5
        .graph
        .as_option()
        .unwrap()
        .correspondences
        .first()
        .expect("mirror_y correspondence");
    let about5 = corr5.about.as_option().expect("automatic about");
    assert_eq!(about5.first, "r_top.XS.s.normal");
    assert_eq!(about5.second, "r_bot.XV.s.normal");
    assert!(
        out5.unpaired.is_empty(),
        "expected zero unpaired contacts, got: {:?}",
        out5.unpaired
    );
    let s_pairs5: BTreeSet<(&str, &str)> = out5
        .cell_pin_pairs
        .iter()
        .flat_map(|c| c.pins.iter())
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .filter(|(a, b)| a.contains(".s.") || b.contains(".s."))
        .collect();
    assert_eq!(
        s_pairs5,
        BTreeSet::from([
            ("r_top.XS.s.normal", "r_bot.XV.s.normal"),
            ("r_top.XS.s.bus", "r_bot.XV.s.bus"),
        ])
    );

    // 6. Filtered `centred_on` symmetry must require a one-to-one bijection between
    //    the two columns' contact sets regardless of `columns = {a: b}` vs
    //    `{b: a}` direction.
    let over_doc = |cols: &str| {
        format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(r_top, r_bot),
                a := column(net("vss"), layer = "m5", centred_on = contact_set(r_top, net("vss"), only = [pin(port("XS.s"), key = "normal"), pin(port("XS.s"), key = "bus")])),
                b := column(net("vss"), layer = "m5", centred_on = contact_set(r_bot, net("vss"), only = [pin(port("XV.s"), key = "normal"), pin(port("XV.s"), key = "bus")])),
                right_end(r_top, r_bot),
            ],
            rows = [
                t_top := track(
                    wire(net("vss"), in_order(among(contacts(r_top, only = [pin(port("XS.s"), key = "normal"), pin(port("XS.s"), key = "bus")]), via(a)), contacts(r_top, key = "solo")), free_end("left"), free_end("right"), layer = "m4"),
                ),
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
                t_bot := track(
                    wire(net("vss"), in_order(among(contacts(r_bot, only = [pin(port("XV.s"), key = "normal"), pin(port("XV.s"), key = "bus")]), via(b)), contacts(r_bot, key = "solo")), free_end("left"), free_end("right"), layer = "m4"),
                ),
            ],
            symmetry = [
                mirror_y(columns = {cols}),
            ],
        ),
    ],
)
"#
        )
    };
    let top_over = &[
        ("normal", 200, 1000, 4000, 4400, false),
        ("bus", 200, 1000, 4800, 5200, true),
        ("solo", 1600, 2400, 4400, 4800, false),
    ];
    let bot_over_mismatched = &[
        ("normal", 200, 1000, 1000, 1400, false),
        ("bus", 400, 1200, 200, 600, true),
        ("solo", 1600, 2400, 600, 1000, false),
    ];
    for cols in ["{a: b}", "{b: a}"] {
        let errs = run_case_result(&over_doc(cols), top_over, bot_over_mismatched).expect_err(
            &format!("non-bijective over with columns = {cols} must fail"),
        );
        assert!(
            errs.iter()
                .any(|m| m.contains("don't stand at each other's mirror places")),
            "expected mirror-place refusal for columns = {cols}, got: {errs:?}"
        );
    }
    let bot_over_matched = &[
        ("normal", 200, 1000, 1000, 1400, false),
        ("bus", 200, 1000, 200, 600, true),
        ("solo", 1600, 2400, 600, 1000, false),
    ];
    for cols in ["{a: b}", "{b: a}"] {
        run_case(&over_doc(cols), top_over, bot_over_matched);
    }
}
