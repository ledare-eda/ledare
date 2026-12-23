// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Tests of when two sites are each other's images by their canonical
//! regions, and of a checked site without a valid one.

use std::sync::Arc;

use buffa::Message;
use cell_rust_proto::ledare::Library;
use circuit_rust_proto::ledare::Package;
use pdk_rust_proto::ledare::Pdk as PdkDescriptor;
use placed_rust_proto::ledare::rows::Rows;
use stick_frontend::{
    DescriptorPool, DynamicMessage, Facts, Pdk, PdkLayers, Schema, evaluate, read, resolve,
    switches,
};

use super::*;
use crate::expand::fixtures::{MESSAGE, runfile};

fn proto_rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn u_region(x0: i64, y0: i64, inverted: bool, split_crossbar: bool) -> physical_interface::Region {
    // Width 1000, height 500, thickness 100.
    let w = 1000;
    let h = 500;
    let t = 100;
    let bar_y0 = if inverted { y0 + h - t } else { y0 };
    let bar_y1 = bar_y0 + t;
    let mut rects = vec![(x0, y0, x0 + t, y0 + h), (x0 + w - t, y0, x0 + w, y0 + h)];
    if split_crossbar {
        rects.push((x0, bar_y0, x0 + 450, bar_y1));
        rects.push((x0 + 450, bar_y0, x0 + w, bar_y1));
    } else {
        rects.push((x0, bar_y0, x0 + w, bar_y1));
    }
    let mut acc = physical_interface::Region::empty();
    for (a, b, c, d) in rects {
        let piece = physical_interface::Region::from_bounds(a, b, c, d).expect("piece");
        acc = acc.union(&piece);
    }
    acc
}

fn l_missing_leg(x0: i64, y0: i64, inverted: bool) -> physical_interface::Region {
    // Same 1000×500 bounding box as `u_region`, missing the right vertical leg.
    let w = 1000;
    let h = 500;
    let t = 100;
    let bar_y0 = if inverted { y0 + h - t } else { y0 };
    let bar_y1 = bar_y0 + t;
    let left = physical_interface::Region::from_bounds(x0, y0, x0 + t, y0 + h).expect("left");
    let bar = physical_interface::Region::from_bounds(x0, bar_y0, x0 + w, bar_y1).expect("bar");
    left.union(&bar)
}

#[test]
fn exact_region_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
    // MirrorX about x = 0: left U at [-1500, -500] × [0, 500], right U at [500, 1500] × [0, 500].
    let w_left = proto_rect(-1500, 0, -500, 500);
    let w_right = proto_rect(500, 0, 1500, 500);
    let u_left = u_region(-1500, 0, true, false);
    let u_right_split = u_region(500, 0, true, true);
    let l_right_missing = l_missing_leg(500, 0, true);
    let mx = Mirror {
        centre: Some(0),
        level: true,
        kind: SymmetryKind::MirrorX,
    };
    assert!(images(
        &w_left,
        Some(&u_left),
        "m3",
        &w_right,
        Some(&u_right_split),
        "m3",
        mx,
    ));
    assert!(!images(
        &w_left,
        Some(&u_left),
        "m3",
        &w_right,
        Some(&l_right_missing),
        "m3",
        mx,
    ));

    // MirrorY: bottom upright U at [0, 1000] × [0, 500], top inverted U at [0, 1000] × [1200, 1700].
    let w_bot = proto_rect(0, 0, 1000, 500);
    let w_top = proto_rect(0, 1200, 1000, 1700);
    let u_bot = u_region(0, 0, false, false);
    let u_top_split = u_region(0, 1200, true, true);
    let u_top_unflipped = u_region(0, 1200, false, false);
    let l_top_missing = l_missing_leg(0, 1200, true);
    let my = Mirror {
        centre: None,
        level: false,
        kind: SymmetryKind::MirrorY,
    };
    assert!(images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&u_top_split),
        "m3",
        my,
    ));
    assert!(!images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&u_top_unflipped),
        "m3",
        my,
    ));
    assert!(!images(
        &w_bot,
        Some(&u_bot),
        "m3",
        &w_top,
        Some(&l_top_missing),
        "m3",
        my,
    ));

    // HalfTurn about x = 0: bottom-left upright U at [-1500, -500] × [0, 500],
    // top-right inverted U at [500, 1500] × [1200, 1700].
    let w_bl = proto_rect(-1500, 0, -500, 500);
    let w_tr = proto_rect(500, 1200, 1500, 1700);
    let u_bl = u_region(-1500, 0, false, false);
    let u_tr_split = u_region(500, 1200, true, true);
    let l_tr_missing = l_missing_leg(500, 1200, true);
    let ht = Mirror {
        centre: Some(0),
        level: false,
        kind: SymmetryKind::HalfTurn,
    };
    assert!(images(
        &w_bl,
        Some(&u_bl),
        "m3",
        &w_tr,
        Some(&u_tr_split),
        "m3",
        ht,
    ));
    assert!(!images(
        &w_bl,
        Some(&u_bl),
        "m3",
        &w_tr,
        Some(&l_tr_missing),
        "m3",
        ht,
    ));
}

#[test]
fn nonrectangular_sites_require_exact_region_reflection_under_symmetry() {
    use buffa::MessageField;
    use cell_rust_proto::ledare::Rect as ProtoRect;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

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
            expose(port("vss"), sites = {"top_vss": site(port("XS.s")), "bot_vss": site(port("XV.s"))}),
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
    let base_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    let make_l = |y_base: i64, arm_at_top: bool| -> CanonicalRegion {
        let (arm_y0, arm_y1) = if arm_at_top {
            (y_base + 1200, y_base + 1600)
        } else {
            (y_base, y_base + 400)
        };
        CanonicalRegion {
            slabs: vec![
                RegionSlab {
                    x0: 1000,
                    x1: 1200,
                    y_intervals: vec![YInterval {
                        y0: y_base,
                        y1: y_base + 1600,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                RegionSlab {
                    x0: 1200,
                    x1: 1600,
                    y_intervals: vec![YInterval {
                        y0: arm_y0,
                        y1: arm_y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }
    };
    let set_l_site = |rows: &mut Rows, device: &str, y_base: i64, arm_at_top: bool| {
        let c = rows
            .rows
            .iter_mut()
            .flat_map(|r| r.contacts.iter_mut())
            .find(|c| c.device == device && c.terminal == "s")
            .unwrap_or_else(|| panic!("missing {device}.s"));
        c.checked_site = true;
        c.site_region = MessageField::some(make_l(y_base, arm_at_top));
        if let Some(s) = c.shape.as_option_mut() {
            s.rect = MessageField::some(ProtoRect {
                x0: 1000,
                y0: y_base,
                x1: 1600,
                y1: y_base + 1600,
                ..Default::default()
            });
        }
    };

    // 1. Two upright L-shapes (both horizontal arms at the bottom) are NOT vertical mirror images:
    //    `mirror_y` must not pair them and must list both as unpaired at their `site(...)` spans.
    let mut upright_rows = base_rows.clone();
    set_l_site(&mut upright_rows, "XS", 4000, false);
    set_l_site(&mut upright_rows, "XV", 1000, false);
    let exp_upright = crate::expand_freeing(&variant, &upright_rows, &facts, &crate::Free::Nothing)
        .map_err(messages)
        .expect("upright L expansion succeeds and lists unpaired pins");
    let has_s_pair = |exp: &expansion_rust_proto::ledare::stick::Expanded| {
        exp.cell_pin_pairs.iter().any(|cp| {
            cp.pins.iter().any(|pair| {
                (pair.first.contains("XS.s") && pair.second.contains("XV.s"))
                    || (pair.first.contains("XV.s") && pair.second.contains("XS.s"))
            })
        })
    };
    assert!(
        !has_s_pair(&exp_upright),
        "upright L-shapes must not pair under mirror_y: {:?}",
        exp_upright.cell_pin_pairs
    );
    assert_eq!(
        exp_upright.unpaired.len(),
        2,
        "both upright L-shapes must be reported unpaired: {:?}",
        exp_upright.unpaired
    );
    let xs_span_start = doc.find(r#"site(port("XS.s"))"#).expect("XS span") as u32;
    let xv_span_start = doc.find(r#"site(port("XV.s"))"#).expect("XV span") as u32;
    for u in &exp_upright.unpaired {
        if u.contact.contains("XS") {
            assert_eq!(
                u.start, xs_span_start,
                "XS unpaired span must point to site(port(\"XS.s\"))"
            );
        } else {
            assert_eq!(
                u.start, xv_span_start,
                "XV unpaired span must point to site(port(\"XV.s\"))"
            );
        }
    }

    // 2. Flipping the top L-shape vertically (arm at top, bottom L arm at bottom) makes them
    //    exact mirror_y reflections: they pair cleanly with zero unpaired pins.
    let mut mirrored_rows = base_rows;
    set_l_site(&mut mirrored_rows, "XS", 4000, true);
    set_l_site(&mut mirrored_rows, "XV", 1000, false);
    let exp_mirrored =
        crate::expand_freeing(&variant, &mirrored_rows, &facts, &crate::Free::Nothing)
            .map_err(messages)
            .expect("mirrored L expansion succeeds");
    assert!(
        has_s_pair(&exp_mirrored),
        "mirrored L-shapes must pair under mirror_y: {:?}",
        exp_mirrored.cell_pin_pairs
    );
    assert!(
        exp_mirrored.unpaired.is_empty(),
        "mirrored L-shapes must have zero unpaired pins: {:?}",
        exp_mirrored.unpaired
    );
}

#[test]
fn checked_site_without_valid_site_region_refused_in_symmetry_expansion() {
    use buffa::MessageField;
    use physical_interface_rust_proto::ledare::{CanonicalRegion, RegionSlab, YInterval};

    let messages = |ds: Vec<stick_frontend::Diagnostic>| -> Vec<String> {
        ds.into_iter().map(|d| d.message).collect()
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
    let parameters = DynamicMessage::new_by_name(pool, MESSAGE).unwrap();
    let doc = "layout(
    frames = [
        frame(
            columns = [
                left_end(stages),
                right_end(stages),
            ],
            rows = [
                stages := cells(\"X1 | X2\", mirrored = [part(\"X1\")]),
            ],
        ),
    ],
)
";
    let document = read(doc, &schema).unwrap();
    let values = evaluate(&document, &parameters, pdk.clone()).unwrap();
    let sw = switches(&document, &parameters, pdk);
    let variant = resolve(&document, &sw, &values, &facts).unwrap();
    let declarations = crate::declarations(&variant, "test.stk", doc).unwrap();
    let base_rows = stick_expansion_testing::placed(
        declarations,
        &Package::decode_from_slice(&circuit).unwrap(),
        &PdkDescriptor::decode_from_slice(&runfile("GF180MCUD")).unwrap(),
        &Library::decode_from_slice(&runfile("FIXTURE_CELLS")).unwrap(),
    )
    .unwrap();

    for (label, bad_region, expected) in [
        (
            "missing",
            MessageField::none(),
            "missing its canonical site_region",
        ),
        (
            "empty",
            MessageField::some(CanonicalRegion::default()),
            "empty canonical site_region",
        ),
        (
            "malformed",
            MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0: 400,
                    x1: 200,
                    y_intervals: vec![YInterval {
                        y0: 0,
                        y1: 500,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            "malformed canonical site_region",
        ),
    ] {
        let mut rows = base_rows.clone();
        for row in &mut rows.rows {
            for c in &mut row.contacts {
                if c.terminal == "vss" {
                    c.checked_site = true;
                    c.site_region = bad_region.clone();
                }
            }
        }
        let errs = crate::expand_freeing(&variant, &rows, &facts, &crate::Free::Nothing)
            .map_err(messages)
            .expect_err(&format!(
                "{label}: checked site must refuse invalid site_region"
            ));
        assert!(
            errs.iter().any(|e| e.contains(expected)),
            "{label}: expected `{expected}`, got {errs:?}"
        );
    }
}
