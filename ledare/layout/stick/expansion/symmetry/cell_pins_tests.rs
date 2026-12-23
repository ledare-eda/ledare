// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of stacked and exported pins of rows of cells under a statement:
//! which pair, and which are listed without an image, at what place.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::object::Role;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use crate::expand::fixtures::{MESSAGE, expanded, runfile};

#[test]
fn mirror_y_stacked_pins_with_unknown_vertical_centre_are_listed_unpaired_never_refused() {
    // Regressions for Findings 1 & 2: under `mirror_y`, the vertical centre is
    // unknown at expansion (Stick's `mirror_y` takes no contact-pair `about`).
    // Stacked pins sharing `(layer, x)` must NOT be paired by order and bucket
    // size mismatches (2-vs-1) must NOT be refused; all candidates in the
    // bucket are listed in `Expanded.unpaired` with why.
    use buffa::MessageField;
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use placed_rust_proto::ledare::rows::{Contact, Object, contact};

    let make_rect = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let make_contact = |name: &str, net: &str, layer: &str, y0: i64, y1: i64| Contact {
        name: name.into(),
        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
        shape: MessageField::some(ProtoShape {
            layer: layer.into(),
            net: net.into(),
            rect: MessageField::some(make_rect(100, y0, 300, y1)),
            ..Default::default()
        }),
        ..Default::default()
    };
    let make_support = |row: &str, name: &str, y0: i64, y1: i64| Object {
        name: format!("native.{name}"),
        row: row.into(),
        role: buffa::EnumValue::from(Role::SUPPORT),
        rect: MessageField::some(make_rect(100, y0, 300, y1)),
        ..Default::default()
    };

    let diagram = "layout(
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
                mirror_y(),
            ],
        ),
    ],
)
";
    let run_with_pin_ys = |upper_ys: &[(i64, i64)], lower_ys: &[(i64, i64)]| {
        let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            found.into_iter().map(|d| d.message).collect()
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
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(diagram, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", diagram).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();
        rows.objects.retain(|o| {
            !(o.role.as_known() == Some(Role::SUPPORT)
                && (o.name.contains(".X7.l") || o.name.contains(".X9.l")))
        });
        for row in &mut rows.rows {
            if row.name == "upper" {
                row.contacts.retain(|c| c.name != "upper.X7.l");
                for (k, &(y0, y1)) in upper_ys.iter().enumerate() {
                    let cname = format!("upper.X7.l.{k}");
                    row.contacts
                        .push(make_contact(&cname, "outp", "m3", y0, y1));
                    rows.objects.push(make_support("upper", &cname, y0, y1));
                }
            } else if row.name == "lower" {
                row.contacts.retain(|c| c.name != "lower.X9.l");
                for (k, &(y0, y1)) in lower_ys.iter().enumerate() {
                    let cname = format!("lower.X9.l.{k}");
                    row.contacts
                        .push(make_contact(&cname, "outp", "m3", y0, y1));
                    rows.objects.push(make_support("lower", &cname, y0, y1));
                }
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing).map_err(messages)
    };

    // 1. Stacked 2-vs-2 (`[70,72]/[80,82]` vs `[28,30]/[38,40]`) under
    //    `mirror_y` (unknown vertical centre): nothing paired by order, all
    //    four listed in `Expanded.unpaired` with why.
    let ok = run_with_pin_ys(&[(70, 72), (80, 82)], &[(28, 30), (38, 40)])
        .expect("stacked mirror_y pins must pass and list unpaired rather than refuse");
    let outp_pairs: Vec<(&str, &str)> = ok
        .cell_pin_pairs
        .iter()
        .flat_map(|g| g.pins.iter())
        .filter(|p| p.first.contains(".l.") || p.second.contains(".l."))
        .map(|p| (p.first.as_str(), p.second.as_str()))
        .collect();
    assert!(
        outp_pairs.is_empty(),
        "mirror_y with unknown y centre must not guess stacked pairs, got {outp_pairs:?}"
    );
    let listed: Vec<(&str, &str)> = ok
        .unpaired
        .iter()
        .filter(|u| u.contact.contains(".l."))
        .map(|u| (u.contact.as_str(), u.reason.as_str()))
        .collect();
    assert_eq!(
        listed.iter().map(|(c, _)| *c).collect::<Vec<_>>(),
        vec![
            "upper.X7.l.0",
            "upper.X7.l.1",
            "lower.X9.l.0",
            "lower.X9.l.1",
        ],
        "both sides' stacked pins must be listed in Expanded.unpaired"
    );
    assert!(
        listed.iter().all(|(_, r)| r
            .contains("mirror_y's vertical centre is unknown at expansion")
            && !r.contains("`about`")),
        "mirror_y reason must say vertical centre is unknown without suggesting contact-pair about: {listed:?}"
    );

    // 2. 2-vs-1 stacked pins with no single-cut statements: MUST PASS (never
    //    refused) and list all three pins in `Expanded.unpaired`.
    let ok_2v1 = run_with_pin_ys(&[(2100, 2200), (2800, 2900)], &[(100, 200)])
        .expect("2-vs-1 stacked pins must pass and list unpaired, never refuse");
    assert!(
        ok_2v1
            .cell_pin_pairs
            .iter()
            .flat_map(|g| g.pins.iter())
            .all(|p| !p.first.contains(".l.") && !p.second.contains(".l.")),
        "unknown y centre must not pair 2-vs-1 stacked pins"
    );
    let listed_2v1: Vec<&str> = ok_2v1
        .unpaired
        .iter()
        .filter(|u| u.contact.contains(".l."))
        .map(|u| u.contact.as_str())
        .collect();
    assert_eq!(
        listed_2v1,
        vec!["upper.X7.l.0", "upper.X7.l.1", "lower.X9.l.0"]
    );
}

#[test]
fn half_turn_stacked_pins_match_exact_written_about_and_list_unpaired() {
    // Regressions for Findings 1 & 2 under `half_turn`:
    // - With a written `about` on these same two rows, `half_turn` knows the
    //   exact lowering-invariant vertical centre independent of row bounds:
    //   (a) unequal row bounds pair reflected stacked pins one-to-one;
    //   (b) `[70,72]/[80,82]` vs `[28,30]/[38,40]` about y=50 pairs ONLY
    //       `[70,72] <-> [28,30]` and lists `[80,82]` and `[38,40]` unpaired;
    //   (c) 2-vs-1 pairs the exact mirror pair and lists the 1 leftover.
    // - Without a written `about`, nothing is paired by order and all stacked
    //   candidates are listed in `Expanded.unpaired`, noting that `about` gives
    //   the vertical centre.
    use buffa::MessageField;
    use cell_rust_proto::ledare::{Rect as ProtoRect, Shape as ProtoShape};
    use placed_rust_proto::ledare::rows::{Contact, Object, contact};

    let make_rect = |x0: i64, y0: i64, x1: i64, y1: i64| ProtoRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    };
    let run_half_turn = |with_about: bool,
                         unequal_bounds: bool,
                         about_ys: Option<((i64, i64), (i64, i64))>,
                         upper_ys: &[(i64, i64)],
                         lower_ys: &[(i64, i64)]| {
        let sym = if with_about {
            "half_turn(columns = {a: b}, about = [contact_set(upper, net(\"mid\")), contact_set(lower, net(\"mid\"))])"
        } else {
            "half_turn(columns = {a: b})"
        };
        let diagram = format!(
            "layout(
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
                    above = [t_up := track(wire(net(\"mid\"), [contacts(upper), a], layer = \"m4\"))],
                ),
                lower := cell(
                    part(\"XW\"),
                    turned = 180,
                    below = [
                        t_low := track(wire(net(\"mid\"), [contacts(lower), b], layer = \"m4\")),
                    ],
                ),
            ],
            symmetry = [
                {sym},
            ],
        ),
    ],
)
"
        );
        let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
            found.into_iter().map(|d| d.message).collect()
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
        let schema = Schema::new(&pool, MESSAGE, std::slice::from_ref(&pdk)).unwrap();
        let document = read(&diagram, &schema).unwrap();
        let parameters = DynamicMessage::new_by_name(pool.clone(), MESSAGE).unwrap();
        let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
        let switches = switches(&document, &parameters, pdk);
        let variant = resolve(&document, &switches, &values, &facts).unwrap();
        let declarations = crate::declarations(&variant, "test.stk", &diagram).unwrap();
        let mut rows = stick_expansion_testing::placed(
            declarations,
            &Package::decode_from_slice(&circuit).unwrap(),
            &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
            &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
        )
        .unwrap();

        if unequal_bounds {
            for obj in &mut rows.objects {
                if obj.role.as_known() == Some(Role::BOUND) {
                    if obj.row == "upper" {
                        obj.rect = MessageField::some(make_rect(0, 2000, 1000, 3500));
                    } else if obj.row == "lower" {
                        obj.rect = MessageField::some(make_rect(0, 0, 1000, 1000));
                    }
                }
            }
        }
        if let Some(((uy0, uy1), (ly0, ly1))) = about_ys {
            for row in &mut rows.rows {
                for c in &mut row.contacts {
                    if let Some(s) = c.shape.as_option_mut()
                        && s.net == "mid"
                        && let Some(r) = s.rect.as_option_mut()
                    {
                        if row.name == "upper" {
                            r.y0 = uy0;
                            r.y1 = uy1;
                        } else if row.name == "lower" {
                            r.y0 = ly0;
                            r.y1 = ly1;
                        }
                    }
                }
            }
        }

        let find_contact = |row_name: &str, cname: &str| -> (String, String, i64, i64) {
            let row = rows.rows.iter().find(|r| r.name == row_name).unwrap();
            let c = row.contacts.iter().find(|c| c.name == cname).unwrap();
            let s = c.shape.as_option().unwrap();
            let r = s.rect.as_option().unwrap();
            (s.net.clone(), s.layer.clone(), r.x0, r.x1)
        };
        let (up_net, up_layer, up_x0, up_x1) = find_contact("upper", "upper.XV.d");
        let (lo_net, lo_layer, lo_x0, lo_x1) = find_contact("lower", "lower.XW.d");
        assert_eq!(up_layer, lo_layer);

        rows.objects.retain(|o| {
            !(o.role.as_known() == Some(Role::SUPPORT)
                && (o.name == "native.upper.XV.d" || o.name == "native.lower.XW.d"))
        });
        for row in &mut rows.rows {
            if row.name == "upper" {
                row.contacts.retain(|c| c.name != "upper.XV.d");
                for (k, &(y0, y1)) in upper_ys.iter().enumerate() {
                    let cname = format!("upper.XV.d.{k}");
                    row.contacts.push(Contact {
                        name: cname.clone(),
                        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
                        shape: MessageField::some(ProtoShape {
                            layer: up_layer.clone(),
                            net: up_net.clone(),
                            rect: MessageField::some(make_rect(up_x0, y0, up_x1, y1)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    });
                    rows.objects.push(Object {
                        name: format!("native.{cname}"),
                        row: "upper".into(),
                        role: buffa::EnumValue::from(Role::SUPPORT),
                        rect: MessageField::some(make_rect(up_x0, y0, up_x1, y1)),
                        ..Default::default()
                    });
                }
            } else if row.name == "lower" {
                row.contacts.retain(|c| c.name != "lower.XW.d");
                for (k, &(y0, y1)) in lower_ys.iter().enumerate() {
                    let cname = format!("lower.XW.d.{k}");
                    row.contacts.push(Contact {
                        name: cname.clone(),
                        kind: buffa::EnumValue::from(contact::Kind::TERMINAL),
                        shape: MessageField::some(ProtoShape {
                            layer: lo_layer.clone(),
                            net: lo_net.clone(),
                            rect: MessageField::some(make_rect(lo_x0, y0, lo_x1, y1)),
                            ..Default::default()
                        }),
                        ..Default::default()
                    });
                    rows.objects.push(Object {
                        name: format!("native.{cname}"),
                        row: "lower".into(),
                        role: buffa::EnumValue::from(Role::SUPPORT),
                        rect: MessageField::some(make_rect(lo_x0, y0, lo_x1, y1)),
                        ..Default::default()
                    });
                }
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
            .map_err(messages)
            .expect("half_turn stacked pin expansion must succeed")
    };
    let d_pairs = |exp: &expansion_rust_proto::ledare::stick::Expanded| -> Vec<(String, String)> {
        exp.cell_pin_pairs
            .iter()
            .flat_map(|g| g.pins.iter())
            .filter(|p| p.first.contains(".d.") || p.second.contains(".d."))
            .map(|p| (p.first.clone(), p.second.clone()))
            .collect()
    };
    let d_unpaired =
        |exp: &expansion_rust_proto::ledare::stick::Expanded| -> Vec<(String, String)> {
            exp.unpaired
                .iter()
                .filter(|u| u.contact.contains(".d."))
                .map(|u| (u.contact.clone(), u.reason.clone()))
                .collect()
        };

    // 1. Unequal row bounds (height 1500 vs 1000) with explicit `about` on
    //    these two rows (about midpoint y=1500, four_y=6000): exact reflections
    //    pair one-to-one with zero unpaired pins.
    let exp_unequal = run_half_turn(
        true,
        true,
        Some(((2450, 2550), (450, 550))),
        &[(2100, 2200), (2800, 2900)],
        &[(100, 200), (800, 900)],
    );
    assert_eq!(
        d_pairs(&exp_unequal),
        vec![
            ("upper.XV.d.0".into(), "lower.XW.d.1".into()),
            ("upper.XV.d.1".into(), "lower.XW.d.0".into()),
        ],
        "unequal row bounds with written about must pair exact reflected pins"
    );
    assert!(
        d_unpaired(&exp_unequal).is_empty(),
        "all pins have exact reflections"
    );

    // 2. Reviewer's `[70,72]/[80,82]` vs `[28,30]/[38,40]` about y=50
    //    (`about` contacts at `[60,60]` and `[40,40]`, four_y=200): MUST pair
    //    ONLY `[70,72] <-> [28,30]` (never `[70,72] <-> [38,40]`), listing
    //    `[80,82]` (`upper.XV.d.1`) and `[38,40]` (`lower.XW.d.1`) unpaired.
    let exp_reviewer = run_half_turn(
        true,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30), (38, 40)],
    );
    assert_eq!(
        d_pairs(&exp_reviewer),
        vec![("upper.XV.d.0".into(), "lower.XW.d.0".into())],
        "must pair only the true reflection [70,72] <-> [28,30]"
    );
    assert_eq!(
        d_unpaired(&exp_reviewer),
        vec![
            ("upper.XV.d.1".into(), String::new()),
            ("lower.XW.d.1".into(), String::new()),
        ],
        "non-reflecting pins [80,82] and [38,40] must be listed in Expanded.unpaired"
    );

    // 3. 2-vs-1 stacked pins with written `about` (no single-cut statements):
    //    pairs the exact reflected pin and lists only the 1 leftover pin.
    let exp_2v1 = run_half_turn(
        true,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30)],
    );
    assert_eq!(
        d_pairs(&exp_2v1),
        vec![("upper.XV.d.0".into(), "lower.XW.d.0".into())],
        "2-vs-1 with known centre must pair the exact reflected pin"
    );
    assert_eq!(
        d_unpaired(&exp_2v1),
        vec![("upper.XV.d.1".into(), String::new())],
        "2-vs-1 must list only the leftover pin in Expanded.unpaired"
    );

    // 4. Reviewer's `[70,72]/[80,82]` vs `[28,30]/[38,40]` WITHOUT written
    //    `about`: vertical centre unknown at expansion -> nothing paired, all
    //    four listed in `Expanded.unpaired` with why and mentioning `about`.
    let exp_no_about = run_half_turn(
        false,
        false,
        Some(((60, 60), (40, 40))),
        &[(70, 72), (80, 82)],
        &[(28, 30), (38, 40)],
    );
    assert!(
        d_pairs(&exp_no_about).is_empty(),
        "half_turn without written about must not guess stacked pairs by order"
    );
    let listed = d_unpaired(&exp_no_about);
    assert_eq!(
        listed.iter().map(|(c, _)| c.as_str()).collect::<Vec<_>>(),
        vec![
            "upper.XV.d.0",
            "upper.XV.d.1",
            "lower.XW.d.0",
            "lower.XW.d.1",
        ]
    );
    assert!(
        listed.iter().all(|(_, r)| r
            .contains("half_turn's vertical centre is unknown at expansion")
            && r.contains("write `about` with contacts on these two rows")),
        "expected unknown y-centre reason mentioning written about, got: {listed:?}"
    );
}

#[test]
fn authored_child_site_exports_participate_in_unpaired_symmetry_checks() {
    // Equivalent to `cells_passed_within.stk`, written with explicit `interface` child-site
    // exports instead of `pass_through`: `mirror_x` within [lone, other] must list the
    // unpaired child pins instead of failing with a fatal "mirror_x pairs no node" refusal.
    let doc = r#"layout(
    interface = interface(
        exports = [
            expose(port("inp"), site(port("X7.p"))),
            expose(port("inn"), site(port("X7.q"))),
            expose(port("outp"), site(port("X9.l"))),
            expose(port("outn"), site(port("X9.r"))),
            expose(port("bias"), site(port("XT.c"))),
            expose(port("mid"), p_mid),
            expose(port("vdd"), p_vdd),
            expose(port("vss"), p_vss),
        ],
    ),
    frames = [
        frame(
            columns = [
                left_end(lone, other, axis),
                right_end(lone, other, axis),
                p_mid := column(net("mid"), to = ["top", "bottom"]),
                p_vdd := column(net("vdd"), to = ["top", "bottom"]),
                p_vss := column(net("vss"), to = ["top", "bottom"]),
            ],
            rows = [
                lone := cell(part("X7")),
                other := cell(part("X9")),
                axis := cell(part("XT")),
            ],
            symmetry = [
                mirror_x(nets = {net("inp"): net("inn"), net("outp"): net("outn")}, within = [lone, other]),
            ],
        ),
    ],
)
"#;
    let out = expanded(doc).unwrap_or_else(|e| {
        panic!(
            "authored child-site exports must list unpaired pins, not refuse idle mirror_x: {e:?}"
        )
    });
    assert!(
        !out.unpaired.is_empty(),
        "expected unpaired child-site pins listed for mirror_x, got empty"
    );
    assert!(
        out.unpaired
            .iter()
            .any(|u| u.contact.contains("X7.") || u.contact.contains("X9.")),
        "expected unpaired pins from X7/X9, got: {:?}",
        out.unpaired
    );
}

#[test]
fn authored_stacked_unpaired_sites_point_to_their_own_site_expressions() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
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
            expose(
                port("vss"),
                sites = {
                    "xs_n": site(port("XS.s"), key = "north"),
                    "xs_s": site(port("XS.s"), key = "south"),
                    "xv_n": site(port("XV.s"), key = "north"),
                    "xv_s": site(port("XV.s"), key = "south"),
                },
            ),
        ],
        requires_from_parent = [
            connect(port("vss"), all_sites = True),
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

    // Give both XS and XV two vertically stacked vss sites ("north" and "south") sharing x = 1000..1200.
    for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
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
        for (site_key, dy) in [("north", 800i64), ("south", 0i64)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{site_key}");
            c.site_key = site_key.into();
            c.checked_site = true;
            c.site_region =
                MessageField::some(physical_interface_rust_proto::ledare::CanonicalRegion {
                    slabs: vec![physical_interface_rust_proto::ledare::RegionSlab {
                        x0: 1000,
                        x1: 1200,
                        y_intervals: vec![physical_interface_rust_proto::ledare::YInterval {
                            y0: y_base + dy,
                            y1: y_base + dy + 400,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0: 1000,
                    y0: y_base + dy,
                    x1: 1200,
                    y1: y_base + dy + 400,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("stacked two-site mirror_y expands and lists four unpaired sites");
    let mirror_pos = doc.find("mirror_y()").expect("mirror_y span") as u32;
    assert_eq!(
        exp.unpaired.len(),
        4,
        "expected 4 unpaired sites: {:?}",
        exp.unpaired
    );
    for (contact_suffix, snippet) in [
        ("XS.s.north", r#"site(port("XS.s"), key = "north")"#),
        ("XS.s.south", r#"site(port("XS.s"), key = "south")"#),
        ("XV.s.north", r#"site(port("XV.s"), key = "north")"#),
        ("XV.s.south", r#"site(port("XV.s"), key = "south")"#),
    ] {
        let u = exp
            .unpaired
            .iter()
            .find(|u| u.contact.ends_with(contact_suffix))
            .unwrap_or_else(|| {
                panic!(
                    "missing unpaired entry for {contact_suffix}: {:?}",
                    exp.unpaired
                )
            });
        let want_start = doc.find(snippet).expect("snippet") as u32;
        let want_end = want_start + snippet.len() as u32;
        assert_ne!(
            u.start, mirror_pos,
            "{contact_suffix} must not point to mirror_y()"
        );
        assert_eq!(
            (u.start, u.end),
            (want_start, want_end),
            "{contact_suffix} must point to its own `{snippet}` expression"
        );
    }
}

#[test]
fn explicitly_exported_optional_sites_participate_in_symmetry_pairing_and_unpaired() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
    let make_doc = |vss_port: &str, connect_clause: &str| {
        format!(
            r#"layout(
    interface = interface(
        exports = [
            expose(port("bias"), p_bias),
            expose(port("inn"), p_inn),
            expose(port("inp"), p_inp),
            expose(port("mid"), p_mid),
            expose(port("outn"), p_outn),
            expose(port("outp"), p_outp),
            expose(port("vdd"), p_vdd),
            {vss_port}
        ],
        {connect_clause}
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
            symmetry = [
                mirror_y(),
            ],
        ),
    ],
)
"#
        )
    };
    let run_case = |doc: &str| {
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

        // Give both XS and XV a default `left` site (x = 100..300) AND an optional
        // `bus` site (x = 600..1400) whose vertical positions reflect under mirror_y.
        for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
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
            for (site_key, x0, x1, optional) in [
                ("left", 100i64, 300i64, false),
                ("bus", 600i64, 1400i64, true),
            ] {
                let mut c = base.clone();
                c.name = format!("{row_name}.{device}.s.{site_key}");
                c.site_key = site_key.into();
                c.checked_site = true;
                c.optional_site = optional;
                c.site_region = MessageField::some(CanonicalRegion {
                    slabs: vec![RegionSlab {
                        x0,
                        x1,
                        y_intervals: vec![YInterval {
                            y0: y_base,
                            y1: y_base + 400,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    ..Default::default()
                });
                if let Some(s) = c.shape.as_option_mut() {
                    s.rect = MessageField::some(ProtoRect {
                        x0,
                        y0: y_base,
                        x1,
                        y1: y_base + 400,
                        ..Default::default()
                    });
                }
                row.contacts.push(c);
            }
        }
        crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
            .map_err(messages)
            .expect("expansion succeeds")
    };

    // 1. Exporting BOTH optional `bus` sites pairs them in `cell_pin_pairs` with zero unpaired.
    let both_doc = make_doc(
        r#"expose(port("vss"), sites = {"top_bus": site(port("XS.s"), key = "bus"), "bot_bus": site(port("XV.s"), key = "bus")}),"#,
        r#"requires_from_parent = [connect(port("vss"), all_sites = True)],"#,
    );
    let exp_both = run_case(&both_doc);
    assert!(
        exp_both.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|p| {
                (p.first == "r_top.XS.s.bus" && p.second == "r_bot.XV.s.bus")
                    || (p.first == "r_bot.XV.s.bus" && p.second == "r_top.XS.s.bus")
            })
        }),
        "explicitly exported optional `bus` sites must appear in cell_pin_pairs: {:?}",
        exp_both.cell_pin_pairs
    );
    assert!(
        exp_both.unpaired.is_empty(),
        "mirrored optional `bus` sites must have zero unpaired: {:?}",
        exp_both.unpaired
    );

    // 2. Exporting ONLY `XS.s.bus` (without exporting or wiring `XV.s.bus`) must report
    //    `r_top.XS.s.bus` as unpaired rather than suppressing it via unused optional `XV.s.bus`.
    let one_doc = make_doc(
        r#"expose(port("vss"), site(port("XS.s"), key = "bus")),"#,
        "",
    );
    let exp_one = run_case(&one_doc);
    assert!(
        exp_one
            .unpaired
            .iter()
            .any(|u| u.contact == "r_top.XS.s.bus"),
        "sole exported optional `bus` site must be reported unpaired: {:?}",
        exp_one.unpaired
    );
}

#[test]
fn stacked_contact_set_part_exports_report_each_parts_own_span() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;

    let messages = |found: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        found.into_iter().map(|d| d.message).collect()
    };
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
            expose(
                port("vss"),
                sites = {
                    "top_in": inner(contact_set(left(r_top), net("vss"))),
                    "top_out": outer(contact_set(left(r_top), net("vss"))),
                    "bot_in": inner(contact_set(left(r_bot), net("vss"))),
                    "bot_out": outer(contact_set(left(r_bot), net("vss"))),
                },
            ),
        ],
        requires_from_parent = [
            connect(port("vss"), all_sites = True),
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
                r_top := cells("XS | XU", mirrored = [part("XU")]),
                r_bot := cells("XV | XW", mirrored = [part("XW")]),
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

    // Give left-half XS (in r_top) and XV (in r_bot) two vertically stacked vss contacts
    // sharing the exact same x interval (-1200..-1000) so `outer` selects contact 0 (first)
    // and `inner` selects contact 1 (second, nearest axis x = 0).
    for (row_name, device, y_base) in [("r_top", "XS", 4000i64), ("r_bot", "XV", 1000i64)] {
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
        for (idx, dy) in [(0usize, 0i64), (1usize, 800i64)] {
            let mut c = base.clone();
            c.name = format!("{row_name}.{device}.s.{idx}");
            if let Some(s) = c.shape.as_option_mut() {
                s.rect = MessageField::some(ProtoRect {
                    x0: -1200,
                    y0: y_base + dy,
                    x1: -1000,
                    y1: y_base + dy + 400,
                    ..Default::default()
                });
            }
            row.contacts.push(c);
        }
    }

    let exp = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("stacked contact_set parts expand and report unpaired pins");
    for (contact_name, snippet) in [
        (
            "r_top.XS.s.0",
            r#"outer(contact_set(left(r_top), net("vss")))"#,
        ),
        (
            "r_top.XS.s.1",
            r#"inner(contact_set(left(r_top), net("vss")))"#,
        ),
        (
            "r_bot.XV.s.0",
            r#"outer(contact_set(left(r_bot), net("vss")))"#,
        ),
        (
            "r_bot.XV.s.1",
            r#"inner(contact_set(left(r_bot), net("vss")))"#,
        ),
    ] {
        let u = exp
            .unpaired
            .iter()
            .find(|u| u.contact == contact_name)
            .unwrap_or_else(|| {
                panic!(
                    "missing unpaired entry for {contact_name}: {:?}",
                    exp.unpaired
                )
            });
        let want_start = doc.find(snippet).expect("snippet") as u32;
        let want_end = want_start + snippet.len() as u32;
        assert_eq!(
            (u.start, u.end),
            (want_start, want_end),
            "{contact_name} must point to `{snippet}`, not another part"
        );
    }
}
