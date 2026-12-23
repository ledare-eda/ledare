// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of straps that continue the checked sites of a row of cells
//! (`continues = True`): their ends' pins, their exports, and the refusals.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use expansion_rust_proto::ledare::stick::Expanded;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, runfile};

#[test]
fn checked_upright_continuable_strap_emits_both_end_pins_and_refuses_perpendicular_obstruction() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let make_checked_rows = |rows: &mut placed_rust_proto::ledare::rows::Rows| {
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.terminal == "vss" {
                    let rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.upright = false;
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
    };

    let expand_checked = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        make_checked_rows(&mut rows);
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // 1. Flush turned m1 rail continued above and below via `strap(net("vss"), [contacts(stages, continues = True), up], layer = "m1")`
    //    emits BOTH `.top_end` and `.bottom_end` with `Pin.continues = true` and `Segment.continues = false`!
    let flush_two_way = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower),
                up := column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                c := column(net(\"mid\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(upper, lower),
            ],
            rows = [
                upper := cell(part(\"X1\"), turned = 90),
                lower := cell(part(\"X2\"), turned = 90),
                t := track(wire(net(\"mid\"), c, layer = \"m1\", to = [\"right\"])),
            ],
            straps = [
                strap(net(\"vss\"), [contacts(upper, continues = True), up], layer = \"m1\"),
                strap(net(\"vss\"), [contacts(lower, continues = True), up], layer = \"m1\"),
            ],
        ),
    ],
)
";
    let exp = expand_checked(flush_two_way)
        .unwrap_or_else(|e| panic!("explicit upright checked continuations must expand: {e:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().unwrap();
    let cont_pins: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.name.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        cont_pins,
        BTreeSet::from([
            "up/upper.X1.vss.top_end",
            "up/upper.X1.vss.bottom_end",
            "up/lower.X2.vss.top_end",
            "up/lower.X2.vss.bottom_end",
        ])
    );
    assert!(
        graph.segments.iter().all(|s| !s.continues),
        "explicit Pin.continues must keep Segment.continues = false"
    );
    // `orders.rs` inspects BOTH endpoints of the explicit upright bridge between upper and lower!
    let up_orders: Vec<String> = graph
        .orders
        .iter()
        .filter(|o| o.label == "left_of(up, c)")
        .map(|o| o.items[0].clone())
        .collect();
    assert_eq!(
        up_orders,
        [
            "up/upper.X1.vss.top_end-top",
            "up/lower.X2.vss.top_end-upper.X1.vss.bottom_end",
            "up/lower.X2.vss.bottom_end-bottom",
        ]
    );

    // 2. Without `continues = True`, a checked continuable site MUST NOT auto-continue!
    let plain_checked = flush_two_way.replace(", continues = True", "");
    let exp_plain = expand_checked(&plain_checked).expect("plain landing on checked site expands");
    closed(&exp_plain);
    let g_plain = exp_plain.graph.as_option().unwrap();
    assert!(
        g_plain.nodes.iter().all(|n| !matches!(
            &n.kind,
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues
        )),
        "checked site without continues = True must not emit Pin.continues"
    );
    assert!(
        g_plain.segments.iter().all(|s| !s.continues),
        "checked site without continues = True must not emit Segment.continues"
    );

    // 3. A perpendicular track at the same station obstructs upright departure and is refused!
    let obstructed = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                up := column(net(\"vss\"), layer = \"m1\", to = [\"top\", \"bottom\"]),
                right_end(stages),
            ],
            rows = [
                stages := cell(
                    part(\"X2\"),
                    turned = 90,
                    above = [
                        t := track(
                            wire(net(\"vss\"), [contacts(stages, continues = True), up], layer = \"m1\", to = [\"left\"]),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
";
    let err = expand_checked(obstructed)
        .expect_err("perpendicular track at same station must fail explicit upright continuation")
        .join("\n");
    assert!(
        err.contains("obstructs upright departure") && err.contains("perpendicular"),
        "{err}"
    );
}

#[test]
fn mirrored_axis_contacts_reject_conflicting_continues_in_either_join_order() {
    use std::collections::BTreeSet;

    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let expand_abutting_mirrored = |text: &str| -> Result<Expanded, Vec<String>> {
        let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            ds.into_iter().map(|d| d.message).collect()
        };
        let pool =
            Arc::new(DescriptorPool::decode(&runfile("EXPANSION_TEST_DESCRIPTORS")).unwrap());
        let pdk_pool = Arc::new(DescriptorPool::decode(&runfile("PDK_DESCRIPTORS")).unwrap());
        let layers = PdkLayers::decode(&pdk_pool, &runfile("GF180MCUD")).unwrap();
        let circuit = runfile("FIXTURE_CIRCUIT");
        let facts = Facts::decode(&circuit, &runfile("FIXTURE_IMAGES"), layers)
            .unwrap()
            .without_port_pin_check();
        let pdk = Pdk::new("gf180mcuD");
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).map_err(messages)?;
        let document = read(text, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", text).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .map_err(|p| vec![p])?;
        // Make both abutting mirrored cells' m1 `vss` rails touch x = 0 so both
        // `left(stages)` and `right(stages)` select them across the mirror axis.
        for r in &mut rows.rows {
            for c in &mut r.contacts {
                if c.terminal == "vss" {
                    let mut rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    if c.device == "X1" {
                        rect.x1 = 0;
                    } else if c.device == "X2" {
                        rect.x0 = 0;
                    }
                    c.shape.get_or_insert_default().rect = MessageField::some(rect.clone());
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_HORIZONTAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    let make_doc = |layer: &str, left_cont: bool, right_cont: bool, to_edges: &str| {
        let left_join = if left_cont {
            "contacts(left(stages), continues = True)"
        } else {
            "contacts(left(stages))"
        };
        let right_join = if right_cont {
            "contacts(right(stages), continues = True)"
        } else {
            "contacts(right(stages))"
        };
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 | X2\",
                    mirrored = [part(\"X1\")],
                    above = [
                        t := track(
                            wire(net(\"vss\"), [{left_join}, {right_join}], layer = \"{layer}\"{to_edges}),
                        ),
                    ],
                ),
            ],
        ),
    ],
)
"
        )
    };

    // Conflicting `continues` across mirrored opposite halves must be refused in
    // BOTH join orders, on both m4 and m1.
    for (layer, left_cont, right_cont) in [
        ("m4", false, true),
        ("m4", true, false),
        ("m1", false, true),
        ("m1", true, false),
    ] {
        let doc = make_doc(layer, left_cont, right_cont, "");
        let err = expand_abutting_mirrored(&doc)
            .expect_err(&format!(
                "layer={layer} left={left_cont} right={right_cont} must reject conflicting continues"
            ))
            .join("\n");
        assert!(
            err.contains("continues = True") && err.contains("conflict"),
            "layer={layer} left={left_cont} right={right_cont}: {err}"
        );
    }

    // Both halves requesting `continues = True` on m4 (against m1 strips) must
    // still be rejected for layer mismatch.
    let m4_both = make_doc("m4", true, true, "");
    let err_m4 = expand_abutting_mirrored(&m4_both)
        .expect_err("both halves continues = True on m4 against m1 strips must fail")
        .join("\n");
    assert!(err_m4.contains("m1") && err_m4.contains("m4"), "{err_m4}");

    // Both halves agreeing on `continues = True` on m1 succeeds and emits
    // explicit `Pin.continues = true` end pins without duplicating axis contacts.
    let m1_both = make_doc("m1", true, true, ", to = [\"left\", \"right\"]");
    let exp = expand_abutting_mirrored(&m1_both)
        .unwrap_or_else(|e| panic!("matching continues = True on both halves must succeed: {e:?}"));
    closed(&exp);
    let graph = exp.graph.as_option().unwrap();
    let cont_sources: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.source.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        cont_sources,
        BTreeSet::from(["stages.X1.vss", "stages.X2.vss"])
    );
}

#[test]
fn continued_vertical_strap_exports_individual_pieces_for_whole_and_between_joins() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{Axis, MatingEnd};
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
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

    for (label, port_expr, outer_continues) in [
        ("whole_continued", "s", true),
        (
            "between_joins_continued",
            "between_joins(s, contact_set(r_top, net(\"vss\")), contact_set(r_bot, net(\"vss\")))",
            true,
        ),
        ("whole_ordinary", "s", false),
    ] {
        let outer_flag = if outer_continues {
            ", continues = True"
        } else {
            ""
        };
        let doc = format!(
            "layout(
    interface = interface(
        exports = [
            expose(port(\"bias\"), p_bias),
            expose(port(\"inn\"), p_inn),
            expose(port(\"inp\"), p_inp),
            expose(port(\"mid\"), p_mid),
            expose(port(\"outn\"), p_outn),
            expose(port(\"outp\"), p_outp),
            expose(port(\"vdd\"), p_vdd),
            expose(port(\"vss\"), {port_expr}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(r_top, r_mid, r_bot),
                right_end(r_top, r_mid, r_bot),
                p_bias := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                p_inn := column(net(\"inn\"), to = [\"top\", \"bottom\"]),
                p_inp := column(net(\"inp\"), to = [\"top\", \"bottom\"]),
                p_mid := column(net(\"mid\"), to = [\"top\", \"bottom\"]),
                p_outn := column(net(\"outn\"), to = [\"top\", \"bottom\"]),
                p_outp := column(net(\"outp\"), to = [\"top\", \"bottom\"]),
                p_vdd := column(net(\"vdd\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                r_top := cell(part(\"XS\")),
                r_mid := cell(part(\"XV\")),
                r_bot := cell(part(\"XW\")),
            ],
            straps = [
                s := strap(
                    net(\"vss\"),
                    contacts(r_top{outer_flag}),
                    contacts(r_mid),
                    contacts(r_bot{outer_flag}),
                    layer = \"m1\",
                ),
            ],
        ),
    ],
)
"
        );
        let document = read(&doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &doc).unwrap();
        let mut rows =
            stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
                .unwrap();

        // Give each stacked row an aligned vertical m1 `vss` strip offering
        // top and bottom continuations at the outer rows (and ordinary m1 at mid).
        let row_y = [
            ("r_top", 4000, 5000),
            ("r_mid", 2000, 3000),
            ("r_bot", 0, 1000),
        ];
        for (row_name, y0, y1) in row_y {
            let row = rows
                .rows
                .iter_mut()
                .find(|r| r.name == row_name)
                .expect("row");
            for c in &mut row.contacts {
                if c.shape.as_option().is_some_and(|s| s.net == "vss") {
                    let rect = ProtoRect {
                        x0: 200,
                        y0,
                        x1: 700,
                        y1,
                        ..Default::default()
                    };
                    if let Some(s) = c.shape.as_option_mut() {
                        s.layer = "m1".into();
                        s.rect = MessageField::some(rect.clone());
                    }
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    c.site_region = MessageField::some(
                        physical_interface_rust_proto::ledare::CanonicalRegion {
                            slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                                x0: rect.x0,
                                x1: rect.x1,
                                y_intervals: vec![
                                    physical_interface_rust_proto::ledare::YInterval {
                                        y0: rect.y0,
                                        y1: rect.y1,
                                        ..Default::default()
                                    },
                                ],
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    );
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::BOTTOM),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }

        let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
            .map_err(messages)
            .unwrap_or_else(|e| panic!("{label}: expansion failed: {e:?}"));
        let graph = exp.graph.as_option().unwrap();
        let vss_exports: Vec<_> = graph.exports.iter().filter(|e| e.net == "vss").collect();
        if outer_continues {
            assert_eq!(
                vss_exports.len(),
                2,
                "{label}: continued multi-piece strap must export individual pieces, got: \
                 {vss_exports:?}"
            );
            assert!(
                vss_exports.iter().all(|e| e.parts.is_empty()),
                "{label}: continued multi-piece strap must not emit Export.parts: {vss_exports:?}"
            );
        } else {
            assert_eq!(
                vss_exports.len(),
                1,
                "{label}: ordinary multi-piece strap should combine into one Export.parts: \
                 {vss_exports:?}"
            );
            assert_eq!(vss_exports[0].parts.len(), 1);
        }
        let exported_segs: BTreeSet<&str> = vss_exports
            .iter()
            .flat_map(|e| {
                std::iter::once(e.segment.as_str()).chain(e.parts.iter().map(String::as_str))
            })
            .collect();
        assert_eq!(
            exported_segs.len(),
            2,
            "{label}: both vertical pieces exported"
        );
    }
}

#[test]
fn single_join_multi_contact_continued_strap_expands_while_lone_contact_refuses() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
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

    let run_strap_case = |cells_spec: &str, vss_expr: &str| {
        let doc = format!(
            "layout(
    interface = interface(
        exports = [
            expose(port(\"bias\"), p_bias),
            expose(port(\"inn\"), p_inn),
            expose(port(\"inp\"), p_inp),
            expose(port(\"mid\"), p_mid),
            expose(port(\"outn\"), p_outn),
            expose(port(\"outp\"), p_outp),
            expose(port(\"vdd\"), p_vdd),
            expose(port(\"vss\"), {vss_expr}),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
                p_bias := column(net(\"bias\"), to = [\"top\", \"bottom\"]),
                p_inn := column(net(\"inn\"), to = [\"top\", \"bottom\"]),
                p_inp := column(net(\"inp\"), to = [\"top\", \"bottom\"]),
                p_mid := column(net(\"mid\"), to = [\"top\", \"bottom\"]),
                p_outn := column(net(\"outn\"), to = [\"top\", \"bottom\"]),
                p_outp := column(net(\"outp\"), to = [\"top\", \"bottom\"]),
                p_vdd := column(net(\"vdd\"), to = [\"top\", \"bottom\"]),
            ],
            rows = [
                stages := {cells_spec},
            ],
            straps = [
                s := strap(net(\"vss\"), contacts(stages, continues = True), layer = \"m1\"),
            ],
        ),
    ],
)
"
        );
        let document = read(&doc, &schema).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let sw = switches(&document, &parameters, pdk.clone());
        let variant = resolve(&document, &sw, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &doc).unwrap();
        let mut rows =
            stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
                .unwrap();
        for row in &mut rows.rows {
            if row.name != "stages" {
                continue;
            }
            for c in &mut row.contacts {
                if c.shape.as_option().is_some_and(|s| s.net == "vss") {
                    let rect = c
                        .shape
                        .as_option()
                        .and_then(|s| s.rect.as_option())
                        .cloned()
                        .unwrap_or_default();
                    c.shape.get_or_insert_default().layer = "m1".into();
                    c.region = MessageField::some(rect.clone());
                    c.kind = EnumValue::from(ContactKind::TERMINAL);
                    c.checked_site = true;
                    // Give each site an L-shaped nonrectangular region with the horizontal
                    // strip as its checked designated strip, verifying `lone_pin` passes
                    // `continues = true` through `self.take`.
                    let mid_x = rect.x0 + (rect.x1 - rect.x0) / 2;
                    c.site_region = MessageField::some(CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: rect.x0,
                                x1: mid_x,
                                y_intervals: vec![YInterval {
                                    y0: rect.y0,
                                    y1: rect.y1 + 200,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: mid_x,
                                x1: rect.x1,
                                y_intervals: vec![YInterval {
                                    y0: rect.y0,
                                    y1: rect.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                    c.site_designated_rect = MessageField::some(rect);
                    c.site_designated_orientation = EnumValue::from(Axis::AXIS_HORIZONTAL);
                    c.site_mating_ends = vec![
                        MatingEnd {
                            side: EnumValue::from(port::Edge::LEFT),
                            continuable: true,
                            ..Default::default()
                        },
                        MatingEnd {
                            side: EnumValue::from(port::Edge::RIGHT),
                            continuable: true,
                            ..Default::default()
                        },
                    ];
                }
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // Two side-by-side instances selected by one `contacts(stages, continues = True)`
    // form a valid multi-contact continued horizontal strap, not a lone-terminal strap.
    let exp = run_strap_case(
        "cells(\"XS XV\")",
        "union(site(port(\"XS.s\")), s, site(port(\"XV.s\")))",
    )
    .unwrap_or_else(|e| panic!("multi-contact continued strap must expand: {e:?}"));
    let graph = exp.graph.as_option().unwrap();
    let cont_sources: BTreeSet<&str> = graph
        .nodes
        .iter()
        .filter_map(|n| match &n.kind {
            Some(graph_rust_proto::ledare::routing::node::Kind::Pin(p)) if p.continues => {
                Some(p.source.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(cont_sources, BTreeSet::from(["stages.XS.s", "stages.XV.s"]));
    assert!(
        graph
            .segments
            .iter()
            .any(|seg| seg.name.starts_with("strap.vss.stages/") && seg.layer == "m1"),
        "expected m1 bridge segment for strap `s`, got: {:?}",
        graph.segments
    );

    // A single contact selected by `contacts(stages, continues = True)` is a genuine
    // lone-terminal strap and must still be refused.
    let err = run_strap_case("cell(part(\"XS\"))", "s")
        .expect_err("lone-terminal strap with continues = True must fail")
        .join("\n");
    assert!(
        err.contains("lone-terminal strap"),
        "expected lone-terminal refusal, got: {err}"
    );
}

#[test]
fn vertical_continued_strap_pairs_branched_sites_by_designated_strip() {
    use buffa::{EnumValue, MessageField};
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;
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

    let doc = r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), s),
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
                r_top := cell(part("XS")),
                r_bot := cell(part("XV")),
            ],
            straps = [
                s := strap(
                    net("vss"),
                    contacts(r_top, continues = True),
                    contacts(r_bot, continues = True),
                    layer = "m3",
                ),
            ],
        ),
    ],
)
"#;
    let document = read(doc, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk.clone());
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows =
        stick_expansion_testing::placed(declarations, &circuit_pkg, &pdk_desc, &fixture_cells)
            .unwrap();

    // Give each row two aligned, disjoint vertical m3 continuation strips (`left` at x=200..600,
    // `right` at x=1400..1800), with `r_bot`'s `left` site carrying an L-shaped horizontal branch
    // extending underneath `right` (x=200..1600), so its whole-site bounding box overlaps `right`.
    for (row_name, device, y0, y1, branched_left) in [
        ("r_top", "XS", 2000, 3000, false),
        ("r_bot", "XV", 0, 1000, true),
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
            .expect("vss contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));

        for (site_key, strip_x0, strip_x1, has_branch) in [
            ("left", 200, 600, branched_left),
            ("right", 1400, 1800, false),
        ] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.kind = EnumValue::from(ContactKind::TERMINAL);
            c.checked_site = true;
            let strip = ProtoRect {
                x0: strip_x0,
                y0,
                x1: strip_x1,
                y1,
                ..Default::default()
            };
            let bbox = if has_branch {
                ProtoRect {
                    x0: strip_x0,
                    y0,
                    x1: 1600,
                    y1,
                    ..Default::default()
                }
            } else {
                strip.clone()
            };
            if let Some(s) = c.shape.as_option_mut() {
                s.layer = "m3".into();
                s.rect = MessageField::some(bbox.clone());
            }
            c.region = MessageField::some(bbox);
            c.site_region = MessageField::some(if has_branch {
                CanonicalRegion {
                    slabs: vec![
                        RegionSlab {
                            x0: strip_x0,
                            x1: strip_x1,
                            y_intervals: vec![YInterval {
                                y0,
                                y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                        RegionSlab {
                            x0: strip_x1,
                            x1: 1600,
                            y_intervals: vec![YInterval {
                                y0,
                                y1: y0 + 200,
                                ..Default::default()
                            }],
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }
            } else {
                CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0: strip_x0,
                        x1: strip_x1,
                        y_intervals: vec![YInterval {
                            y0,
                            y1,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                }
            });
            c.site_designated_rect = MessageField::some(strip);
            c.site_designated_orientation = EnumValue::from(Axis::AXIS_VERTICAL);
            c.site_mating_ends = vec![
                MatingEnd {
                    side: EnumValue::from(port::Edge::TOP),
                    continuable: true,
                    ..Default::default()
                },
                MatingEnd {
                    side: EnumValue::from(port::Edge::BOTTOM),
                    continuable: true,
                    ..Default::default()
                },
            ];
            row.contacts.push(c);
        }
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .unwrap_or_else(|e| panic!("branched vertical continued strap must expand: {e:?}"));
    let graph = exp.graph.as_option().unwrap();
    let strap_segs: BTreeSet<&str> = graph
        .segments
        .iter()
        .filter(|s| s.layer == "m3" && s.name.starts_with("strap."))
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(
        strap_segs.len(),
        2,
        "expected exactly two disjoint vertical continuation pieces (left and right), got: \
         {strap_segs:?}"
    );
    assert!(
        strap_segs
            .iter()
            .any(|n| n.contains(".s.left") && !n.contains(".s.right")),
        "expected left-to-left vertical continuation: {strap_segs:?}"
    );
    assert!(
        strap_segs
            .iter()
            .any(|n| n.contains(".s.right") && !n.contains(".s.left")),
        "expected right-to-right vertical continuation: {strap_segs:?}"
    );
}
