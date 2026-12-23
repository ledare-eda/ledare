// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of joins that take some of a set's pins (`only`, `without`,
//! `key`), through whole expansions: their wires, cuts, orders and
//! meets, a column `centred_on` them, and their images.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, closed, expanded, made, runfile, stages};

#[test]
fn pin_filter_splits_cuts_and_no_end_pads_on_unmirrored_cell_row() {
    // Unmirrored `stages := cells("X1 X2")`: `mid` has `X1.y` (two shapes .0,
    // .1) and `X2.a`. Splitting `without = [port("X2.a")]` and `only = [port("X2.a")],
    // cuts = "one"` with `no_end_pads(at = [x2])` must keep all three vias in
    // the wire while stating single-cut and releasing end pads ONLY on
    // `stages.X2.a.via`.
    let text = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    above = [
                        t := track(
                            wire(
                                net(\"mid\"),
                                contacts(stages, without = [port(\"X2.a\")]),
                                x2 := contacts(stages, only = [port(\"X2.a\")], cuts = \"one\"),
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        no_end_pads(at = [x2], why = \"release only X2.a's via\"),
    ],
)
";
    let exp = expanded(text).expect("split filtered joins expand");
    closed(&exp);
    let m = made(&exp);
    assert_eq!(
        m.vias.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(),
        [
            "t.mid/stages.X1.y.0.via",
            "t.mid/stages.X1.y.1.via",
            "t.mid/stages.X2.a.via",
        ]
    );
    let stmts: Vec<String> = exp
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("single cuts") && s.contains("t.mid/stages.X2.a.via")),
        "expected single cuts on X2.a alone, got {stmts:?}"
    );
    assert!(
        !stmts.iter().any(|s| s.contains("stages.X1.y")),
        "X1.y vias must not be named by single cuts or no end pads: {stmts:?}"
    );
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("no end pads") && s.contains("t.mid/stages.X2.a.via")),
        "expected no end pads on X2.a alone, got {stmts:?}"
    );
}

#[test]
fn pin_filter_supports_subset_wires_column_between_split_joins_over_left_to_right_and_passives() {
    // 1. Two separate subset wires on one track (testing distinct wire names
    //    and multi-shape `X1.y` selection).
    let two_wires = stages(
        "                    above = [\n\
         \x20                       t := track(\n\
         \x20                           wire(net(\"mid\"), contacts(stages, only = [port(\"X1.y\")]), layer = \"m4\"),\n\
         \x20                           wire(net(\"mid\"), contacts(stages, only = [port(\"X2.a\")]), layer = \"m4\"),\n\
         \x20                       ),\n\
         \x20                   ],\n",
    );
    let exp = expanded(&two_wires).expect("two filtered wires on one track expand");
    closed(&exp);
    let m = made(&exp);
    assert_eq!(
        m.vias.iter().map(|v| v.0.as_str()).collect::<Vec<_>>(),
        [
            "t.mid.stages.only.X1.y/stages.X1.y.0.via",
            "t.mid.stages.only.X1.y/stages.X1.y.1.via",
            "t.mid.stages.only.X2.a/stages.X2.a.via",
        ]
    );

    // 2. Column placed between two split filtered joins + `left_to_right` against a
    //    filtered `contact_set` + flush column on m3 with filtered `centred_on`.
    let column_between = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                mid_col := column(net(\"mid\"), layer = \"m5\", to = \"top\"),
                flush_col := column(
                    net(\"mid\"),
                    centred_on = contact_set(stages, net(\"mid\"), only = [port(\"X2.a\")]),
                    layer = \"m4\",
                    to = \"top\",
                ),
                right_end(stages),
            ],
            rows = [
                stages := cells(
                    \"X1 X2\",
                    above = [
                        t := track(
                            wire(
                                net(\"mid\"),
                                contacts(stages, only = [port(\"X1.y\")]),
                                mid_col,
                                [contacts(stages, only = [port(\"X2.a\")]), flush_col],
                                layer = \"m4\",
                            ),
                        ),
                    ],
                ),
            ],
        ),
    ],
    statements = [
        left_to_right(mid_col, contact_set(stages, net(\"mid\"), only = [port(\"X2.a\")])),
    ],
)
";
    let exp =
        expanded(column_between).expect("split joins with column and filtered over/left_to_right");
    closed(&exp);
    let graph = exp.graph.as_option().expect("graph");
    assert!(
        graph
            .orders
            .iter()
            .any(|o| o.label.contains("only = [port(\"X2.a\")]")
                && o.items.iter().any(|i| i == "native.stages.X2.a")),
        "expected left_to_right order targeting X2.a support alone"
    );
    assert!(
        !graph
            .orders
            .iter()
            .any(|o| o.label.contains("only = [port(\"X2.a\")]")
                && o.items.iter().any(|i| i.contains("X1.y"))),
        "left_to_right on only=[\"X2.a\"] must not emit order against X1.y"
    );

    // 3. Passive row (`resistors("R1 R2")`) on shared net `"mid"` (`R1.b`, `R2.a`).
    let passive = "layout(
    frames = [
        frame(
            columns = [
                left_end(chain, body),
                right_end(chain, body),
            ],
            rows = [
                chain := resistors(\"R1 R2\", body := rail(net(\"vss\")), tap = \"down\"),
            ],
            straps = [
                strap(
                    net(\"mid\"),
                    contacts(chain, without = [term(\"R2.a\")]),
                    contacts(chain, only = [term(\"R2.a\")], cuts = \"one\"),
                    layer = \"m2\",
                ),
            ],
        ),
    ],
)
";
    let exp = expanded(passive).expect("filtered resistor strap expands");
    closed(&exp);
    let stmts: Vec<String> = exp
        .statements
        .iter()
        .map(expanded_text::statement_text)
        .collect();
    assert!(
        stmts
            .iter()
            .any(|s| s.contains("single cuts") && s.contains("chain.R2.a.via")),
        "expected single cuts on R2.a alone: {stmts:?}"
    );
    assert!(
        !stmts.iter().any(|s| s.contains("chain.R1.b")),
        "R1.b must not be forced single_cuts: {stmts:?}"
    );
}

#[test]
fn pin_filter_flows_to_meet_and_line_up_and_over_images() {
    // 1. `meet` and `line_up` carry `filter` into declarations and `Expanded.meets`.
    let text = "layout(
    frames = [
        frame(
            columns = [left_end(upper, lower, third), right_end(upper, lower, third)],
            rows = [
                upper := cells(\"X1 X2\"),
                lower := cell(part(\"XP\"), turned = 180),
                third := cell(part(\"XN\")),
            ],
        ),
    ],
    statements = [
        exact_gap(upper, lower, 0),
        meet(
            contact_set(upper, net(\"vss\"), only = [port(\"X2.vss\")]),
            contact_set(lower, net(\"vss\")),
        ),
        line_up(
            contact_set(upper, net(\"vdd\"), without = [port(\"X1.vdd\")]),
            contact_set(third, net(\"vdd\")),
        ),
    ],
)
";
    let exp = expanded(text).expect("filtered meet and line_up expand");
    let [meeting] = &exp.meets[..] else {
        panic!("expected one meeting: {:?}", exp.meets);
    };
    assert_eq!(meeting.a, ["upper.X2.vss"]);
    assert_eq!(meeting.b, ["lower.XP.vss"]);

    // 2. Under `mirror_x`, matching `centred_on` pin filters (`X1.vss` outer left
    //    and `X2.vss` outer right) pass, while mismatched pins (`X1.vss` outer
    //    left and `XN.vss` inner right) are refused by expansion's
    //    `over_images`.
    let mirror_over = |right_pin: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                left_end(pair),
                c_left := column(
                    net(\"vss\"),
                    centred_on = contact_set(left(pair), net(\"vss\"), only = [port(\"X1.vss\")]),
                    layer = \"m5\",
                    to = \"top\",
                ),
                c_right := column(
                    net(\"vss\"),
                    centred_on = contact_set(right(pair), net(\"vss\"), only = [port(\"{right_pin}\")]),
                    layer = \"m5\",
                    to = \"top\",
                ),
                right_end(pair),
            ],
            rows = [
                t := track(
                    wire(
                        net(\"vss\"),
                        [contacts(left(pair)), c_left],
                        [contacts(right(pair)), c_right],
                        layer = \"m4\",
                    ),
                ),
                pair := cells(\"X1 XP | XN X2\", mirrored = [part(\"X1\"), part(\"XP\")]),
            ],
            symmetry = [
                mirror_x(
                    columns = {{c_left: c_right}},
                ),
            ],
        ),
    ],
)
"
        )
    };
    assert!(
        expanded(&mirror_over("X2.vss")).is_ok(),
        "outer left X1.vss and outer right X2.vss are images under mirror_x"
    );
    let err = expanded(&mirror_over("XN.vss")).unwrap_err();
    assert!(
        err.iter()
            .any(|d| d.contains("don't stand at each other's mirror places")),
        "expected over_images refusal under mirror_x, got {err:?}"
    );

    // 3. Filtered passive row (`resistors`) with asymmetric terminal selection
    //    across `mirror_x` lists the unmatched terminal in `Expanded.unpaired`
    //    instead of silently dropping it.
    let mirrored_resistors = |mid_joins: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [
                outp_col := column(net(\"outp\"), to = \"top\"),
                mid_left := column(net(\"mid\"), to = \"top\"),
                left_end(pair, body),
                right_end(pair, body),
                mid_right := column(net(\"mid\"), to = \"top\"),
                outn_col := column(net(\"outn\"), to = \"top\"),
            ],
            rows = [
                pair := resistors(
                    \"R1 | R3\",
                    body := rail(net(\"vss\")),
                    tap = \"down\",
                    turned = {{part(\"R1\"): 90, part(\"R3\"): 270}},
                ),
            ],
            straps = [
                strap(net(\"outp\"), outp_col, contacts(pair), layer = \"m2\"),
                strap(net(\"mid\"), mid_left, {mid_joins}, mid_right, layer = \"m2\"),
                strap(net(\"outn\"), contacts(pair), outn_col, layer = \"m2\"),
            ],
            symmetry = [
                mirror_x(
                    nets = schematic(),
                    columns = {{mid_left: mid_right}},
                ),
            ],
        ),
    ],
)
"
        )
    };
    // When both mirror-image terminals (`R1.b` and `R3.b`) are taken via
    // separate filtered joins, nothing is unpaired.
    let matched_res = expanded(&mirrored_resistors(
        "contacts(pair, only = [term(\"R1.b\")]), contacts(pair, only = [term(\"R3.b\")])",
    ))
    .expect("matched filtered resistors expand");
    assert!(
        matched_res.unpaired.is_empty(),
        "matched filtered resistor pair must have no unpaired pins: {:?}",
        matched_res.unpaired
    );
    // When only `R1.b` is taken on the wire, its via has no mirror partner and
    // is listed in `Expanded.unpaired`.
    let asym_res = expanded(&mirrored_resistors(
        "contacts(pair, only = [term(\"R1.b\")])",
    ))
    .expect("unpaired filtered resistor expands");
    let unpaired_contacts: Vec<&str> = asym_res
        .unpaired
        .iter()
        .map(|u| u.contact.as_str())
        .collect();
    assert!(
        unpaired_contacts.contains(&"pair.R1.b"),
        "expected pair.R1.b listed in Expanded.unpaired, got {unpaired_contacts:?}"
    );

    // 4. Filtered strap on a mirrored `cells` row matches only the pins the
    //    strap actually took, not untaken pins of the row.
    let mirrored_cell_strap = |right_pin: &str| {
        format!(
            "layout(
    frames = [
        frame(
            columns = [left_end(pair), right_end(pair)],
            rows = [
                pair := cells(\"X1 XP | XN X2\", mirrored = [part(\"X1\"), part(\"XP\")]),
            ],
            straps = [
                strap(
                    net(\"vss\"),
                    contacts(left(pair), only = [port(\"X1.vss\")]),
                    contacts(right(pair), only = [port(\"{right_pin}\")]),
                    layer = \"m4\",
                ),
            ],
            symmetry = [
                mirror_x(),
            ],
        ),
    ],
)
"
        )
    };
    let matched_strap =
        expanded(&mirrored_cell_strap("X2.vss")).expect("matched filtered cell strap expands");
    assert!(
        matched_strap.unpaired.is_empty(),
        "matched filtered cell strap must have no unpaired pins: {:?}",
        matched_strap.unpaired
    );
    let mismatched_strap =
        expanded(&mirrored_cell_strap("XN.vss")).expect("mismatched filtered cell strap expands");
    let strap_unpaired: Vec<&str> = mismatched_strap
        .unpaired
        .iter()
        .map(|u| u.contact.as_str())
        .collect();
    assert!(
        strap_unpaired.contains(&"pair.X1.vss") && strap_unpaired.contains(&"pair.XN.vss"),
        "expected both pair.X1.vss and pair.XN.vss in Expanded.unpaired, got {strap_unpaired:?}"
    );
}

#[test]
fn unfiltered_over_accepts_full_site_filtered_brackets_and_refuses_incomplete_site_brackets() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let run_case = |strap_items: &str| {
        let doc = format!(
            r#"layout(
    frames = [
        frame(
            columns = [
                left_end(stage),
                vss_col := column(
                    net("vss"),
                    layer = "m5",
                    centred_on = contact_set(stage, net("vss")),
                    to = "top",
                ),
                right_end(stage),
            ],
            rows = [
                stage := cell(part("XS")),
            ],
            straps = [
                strap(net("vss"), {strap_items}, layer = "m4"),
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
        let document = read(&doc, &schema).map_err(messages)?;
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).map_err(messages)?;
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
            .find(|r| r.name == "stage")
            .expect("stage row");
        let base = row
            .contacts
            .iter()
            .find(|c| c.device == "XS" && c.terminal == "s")
            .cloned()
            .expect("base s contact");
        let y0 = base.shape.as_option().unwrap().rect.as_option().unwrap().y0;
        let y1 = base.shape.as_option().unwrap().rect.as_option().unwrap().y1;
        row.contacts
            .retain(|c| !(c.device == "XS" && c.terminal == "s"));
        for (site_key, x0, x1, optional_site) in [
            ("left", -1200i64, -800i64, false),
            ("right", 800i64, 1200i64, false),
            ("bus", 1600i64, 2000i64, true),
        ] {
            let mut c = base.clone();
            c.name = format!("stage.XS.s.{site_key}");
            c.site_key = site_key.to_string();
            c.optional_site = optional_site;
            c.checked_site = true;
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
            c.site_region = MessageField::some(CanonicalRegion {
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
        crate::expand(&variant, &rows, &facts).map_err(messages)
    };

    // Naming both default pins satisfies unfiltered `centred_on`.
    run_case(
        r#"[contacts(stage, only = [pin(port("XS.s"), key = "left"), pin(port("XS.s"), key = "right")]), vss_col]"#,
    )
    .unwrap_or_else(|e| panic!("naming all default pins must pass: {e:?}"));

    // Dropping one default pin via keyed `without` must be refused by unfiltered `centred_on`.
    let errs =
        run_case(r#"[contacts(stage, without = [pin(port("XS.s"), key = "right")]), vss_col]"#)
            .expect_err("dropping a default pin from brackets under unfiltered over must fail");
    assert!(
        errs.iter()
            .any(|e| e.contains("stage.XS.s.right") && e.contains("don't take")),
        "expected refusal naming missing stage.XS.s.right, got: {errs:?}"
    );

    // An optional-site join outside the brackets on the same run must not cause
    // frontend checks to reject an unfiltered `centred_on` whose default pins are all
    // inside the brackets.
    run_case(r#"[contacts(stage), vss_col], contacts(stage, key = "bus")"#).unwrap_or_else(|e| {
        panic!(
            "unfiltered default contacts inside brackets + optional pin outside must pass: \
                 {e:?}"
        )
    });
}
