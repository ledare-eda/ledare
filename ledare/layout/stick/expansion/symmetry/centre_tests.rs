// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of a statement's centre: a written `about`'s, and the one found
//! among its candidate sets.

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
fn track_only_mirror_y_columns_without_row_axis_uses_free_about_fallback() {
    // In a frame whose rows have no `|`, a track-only `mirror_y(within = ...)`
    // pairing only columns has `free = [Y]` and still gets a valid native pin
    // pair in `about` so `graph_rows.rs` accepts it.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(upper, lower, ground),
                right_end(upper, lower, ground),
                on_c := column(net(\"outn\"), to = \"top\"),
                op_c := column(net(\"outp\"), to = \"bottom\"),
            ],
            rows = [
                upper := row(\"M1\", sd = \"down\"),
                t_up := track(wire(net(\"outn\"), contacts(upper), on_c)),
                t_dn := track(wire(net(\"outp\"), contacts(lower), op_c)),
                lower := row(\"M2\", sd = \"up\"),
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
    let found = expanded(text).unwrap();
    closed(&found);
    let corr = &found.graph.as_option().unwrap().correspondences[0];
    assert_eq!(
        corr.free.iter().map(|a| a.as_known()).collect::<Vec<_>>(),
        vec![Some(
            graph_rust_proto::ledare::routing::correspondence::Axis::Y
        )]
    );
    let about = corr.about.as_option().expect("non-empty about");
    assert!(
        !about.first.is_empty() && !about.second.is_empty(),
        "{about:?}"
    );
}

#[test]
fn half_turn_about_honors_keyed_and_site_filters() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |straps: &str, sym: &str| {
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
                {sym}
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
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).map_err(messages)?;
        let declarations = crate::declarations(&variant, "test.stk", &doc).map_err(messages)?;
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        // Give XS (left half) and XU (right half, mirrored about x = 0) two default
        // checked sites ("left", "right") and one optional site ("bus") on port `s`.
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
                    ("right", 400i64, 600i64, false),
                    ("left", 2000i64, 2200i64, false),
                    ("bus", 1000i64, 1400i64, true),
                ],
            ),
        ] {
            let base = row
                .contacts
                .iter()
                .find(|c| c.device == device && c.terminal == "s")
                .expect("s contact")
                .clone();
            row.contacts
                .retain(|c| !(c.device == device && c.terminal == "s"));
            for (site_key, x0, x1, optional) in specs {
                let mut c = base.clone();
                c.name = format!("pair.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
                            y0: 100,
                            y1: 500,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                if let Some(s) = c.shape.as_option_mut() {
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0: 100,
                        x1,
                        y1: 500,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // 1. Keyed `without = [site(pin("XS.s"), key = "left")]` excludes `XS.s.left` so `about`
    //    picks `XS.s.right` paired with `XU.s.right` (the inner mirrored pair).
    let exp = run_case(
        r#"strap(net("vss"), contacts(pair), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), net("vss"), without = [site(pin("XS.s"), key = "left")]),
                contact_set(right(pair), net("vss"), without = [site(pin("XU.s"), key = "left")]),
            ],
        ),"#,
    )
    .unwrap_or_else(|e| panic!("keyed `without` in half_turn(about=...) should succeed: {e:?}"));
    let about = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("half_turn correspondence about");
    assert_eq!(about.first, "pair.XS.s.right");
    assert_eq!(about.second, "pair.XU.s.right");

    // 2. Unknown site key in `half_turn(about=...)` is refused.
    let errs = run_case(
        r#"strap(net("vss"), contacts(pair), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), net("vss"), without = [site(pin("XS.s"), key = "bogus")]),
                contact_set(right(pair), net("vss"), without = [site(pin("XU.s"), key = "left")]),
            ],
        ),"#,
    )
    .expect_err("unknown site key in half_turn(about=...) must fail");
    assert!(
        errs.iter().any(|m| m.contains("bogus")),
        "expected unknown-site diagnostic mentioning `bogus`, got: {errs:?}"
    );

    // 3. `only_sites = ["bus"]` in `half_turn(about=...)` selects the optional site.
    let exp_opt = run_case(
        r#"strap(net("vss"), contacts(pair, only_sites = ["bus"]), layer = "m4"),"#,
        r#"half_turn(
            about = [
                contact_set(left(pair), net("vss"), only_sites = ["bus"]),
                contact_set(right(pair), net("vss"), only_sites = ["bus"]),
            ],
        ),"#,
    )
    .unwrap_or_else(|e| panic!("only_sites in half_turn(about=...) should succeed: {e:?}"));
    let about_opt = exp_opt
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("optional site half_turn about");
    assert_eq!(about_opt.first, "pair.XS.s.bus");
    assert_eq!(about_opt.second, "pair.XU.s.bus");
}

#[test]
fn whole_row_optional_site_strap_pairs_and_establishes_centre() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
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
                strap(net("vss"), contacts(pair, only_sites = ["bus"]), layer = "m4"),
            ],
            symmetry = [
                mirror_x(),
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
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give XS and XU an unjoined default site ("left") and a symmetric optional site
    // ("bus"). Because only the optional site is joined, it must both appear in the
    // mirror_x correspondence / cell_pin_pairs and establish the automatic centre.
    let row = rows
        .rows
        .iter_mut()
        .find(|r| r.name == "pair")
        .expect("pair row");
    for (device, default_x, opt_x) in [
        ("XS", (-2200i64, -2000i64), (-1400i64, -1000i64)),
        ("XU", (2000i64, 2200i64), (1000i64, 1400i64)),
    ] {
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == device && c.terminal == "s")
            .expect("s contact")
            .clone();
        row.contacts
            .retain(|c| !(c.device == device && c.terminal == "s"));
        for (site_key, (x0, x1), optional) in [("left", default_x, false), ("bus", opt_x, true)] {
            let mut c = base.clone();
            c.name = format!("pair.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.optional_site = optional;
            c.site_region = MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0,
                    x1,
                    y_intervals: vec![YInterval {
                        y0: 100,
                        y1: 500,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            });
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0,
                    y0: 100,
                    x1,
                    y1: 500,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("whole-row optional-site strap must pair under mirror_x and find centre");
    let corr = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .first()
        .expect("mirror_x correspondence");
    let about = corr
        .about
        .as_option()
        .expect("automatic centre from optional sites");
    assert_eq!(about.first, "pair.XS.s.bus");
    assert_eq!(about.second, "pair.XU.s.bus");
    assert!(
        !corr.pairs.is_empty(),
        "mirror_x correspondence must pair the optional-site vias"
    );
    assert!(
        exp.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|p| {
                (p.first == "pair.XS.s.bus" && p.second == "pair.XU.s.bus")
                    || (p.first == "pair.XU.s.bus" && p.second == "pair.XS.s.bus")
            })
        }),
        "cell_pin_pairs must include the mirrored optional bus sites: {:?}",
        exp.cell_pin_pairs
    );
}

#[test]
fn mirror_y_optional_site_centre_ignores_unjoined_same_width_default_site() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let doc = r#"layout(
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
                    contacts(r_top, only_sites = ["bus"]),
                    contacts(r_bot, only_sites = ["bus"]),
                    layer = "m4",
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
    let document = read(doc, &schema).unwrap();
    let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let switches = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &switches, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let mut rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    // Give both XS (r_top) and XV (r_bot) vertically stacked, identically sized
    // `normal` (default, unjoined) and `bus` (optional, joined) sites on `s`.
    // Automatic `mirror_y()` centre discovery must skip unjoined `normal` and
    // pair `r_top.XS.s.bus` with `r_bot.XV.s.bus`.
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
        for (site_key, (y0, y1), optional) in [("normal", normal_y, false), ("bus", bus_y, true)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.optional_site = optional;
            c.site_region = MessageField::some(CanonicalRegion {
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

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("mirror_y must find centre from joined optional bus sites");
    let about = exp
        .graph
        .as_option()
        .expect("graph")
        .correspondences
        .iter()
        .find_map(|c| c.about.as_option())
        .expect("mirror_y correspondence about");
    assert_eq!(about.first, "r_top.XS.s.bus");
    assert_eq!(about.second, "r_bot.XV.s.bus");
}
