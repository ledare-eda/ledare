// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests of `correspondence(...)` and `image(...)` between checked access
//! sites, whose exact shapes must be each other's images.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, InterfaceIdentity, InterfacePort,
    PhysicalInterface, RegionSlab, Requirement, RequirementOrigin, Site, YInterval, requirement,
    requirement_origin,
};

use super::testing::{checked_dac_inputs, err_text};
use crate::run;
use crate::testing::{dac_inputs, program};

#[test]
fn procedural_correspondence_and_image_reject_unequal_checked_site_dimensions() {
    // `XP` and `XN` are identical mirrored DAC halves, while `XC` (comparator)
    // has distinct checked site geometry on the same layer: pairing `XC.vss`
    // with `XP.vss` under `half_turn` must be rejected by BOTH `correspondence`
    // and `image`, while pairing `XP.vss` with `XN.vss` succeeds.
    let bad_corr = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XC\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         correspondence(\"rot\", [(a, b)], kind = \"half_turn\", about = (a, b))\n",
    );
    let err = err_text(&bad_corr, &checked_dac_inputs(&bad_corr, false));
    assert!(
        err.contains("aren't each other's images"),
        "correspondence(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_corr = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XN\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         vb = via(\"vb\", bottom = \"m1\", top = \"m2\", at = b)\n\
         correspondence(\"rot\", [(a, b), (va, vb)], kind = \"half_turn\", about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_corr, false)).unwrap_or_else(|e| {
        panic!("equal checked site dimensions must pass correspondence: {e:?}")
    });

    let bad_img = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XC\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    let err = err_text(&bad_img, &checked_dac_inputs(&bad_img, false));
    assert!(
        err.contains("aren't each other's images"),
        "image(half_turn) must reject unequal checked site dimensions:\n{err}"
    );

    let ok_img = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         a = terminal(\"ta\", source = placed.instance(\"XP\").port(\"vss\").site())\n\
         b = terminal(\"tb\", source = placed.instance(\"XN\").port(\"vss\").site())\n\
         va = via(\"va\", bottom = \"m1\", top = \"m2\", at = a)\n\
         image(\"rot\", [a, va], kind = \"half_turn\", attach = {a: b}, about = (a, b))\n",
    );
    run(&checked_dac_inputs(&ok_img, false))
        .unwrap_or_else(|e| panic!("equal checked site dimensions must pass image: {e:?}"));
}

#[test]
fn nonrectangular_u_shape_symmetry_accepts_split_crossbar_and_rejects_missing_leg() {
    let build_u_inputs = |src: &str,
                          right_missing_leg: bool,
                          right_split_crossbar: bool|
     -> crate::Inputs {
        let base = dac_inputs(src);
        let latch_lib = base.cells()[0].clone();
        let half_lib = base.cells()[1].clone();
        let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());

        let build_child = |field: &str, target: &str, lib: &Library, custom_vdd: bool| -> Child {
            let bytes = lib.encode_to_vec();
            let tree = Tree::read(bytes.clone()).expect("tree");
            let fp = physical_interface::top_cell_fingerprint(&tree).expect("fp");
            let geom = lib
                .cells
                .iter()
                .find(|c| c.name == lib.top)
                .and_then(|c| match &c.body {
                    Some(cell::Body::Geometry(g)) => Some(g),
                    _ => None,
                })
                .expect("top geom");
            let mut by_net: std::collections::BTreeMap<String, Vec<(&str, ProtoRect)>> =
                std::collections::BTreeMap::new();
            for p in &geom.pins {
                let r = p.rect.as_option().unwrap();
                by_net
                    .entry(p.net.clone())
                    .or_default()
                    .push((p.layer.as_str(), r.clone()));
            }
            let mut x0 = i64::MAX;
            let mut y0 = i64::MAX;
            let mut x1 = i64::MIN;
            let mut y1 = i64::MIN;
            for rect in geom
                .shapes
                .iter()
                .filter_map(|s| s.rect.as_option())
                .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
            {
                x0 = x0.min(rect.x0);
                y0 = y0.min(rect.y0);
                x1 = x1.max(rect.x1);
                y1 = y1.max(rect.y1);
            }
            let outline = ProtoRect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            };
            let mut ports = Vec::new();
            let mut requirements = Vec::new();
            for (net, pins) in by_net {
                let (layer, r) = &pins[0];
                if custom_vdd && net == "vdd" {
                    requirements.push(Requirement {
                        port: "vdd".into(),
                        origin: MessageField::some(RequirementOrigin {
                            source: Some(requirement_origin::Source::Own(Box::default())),
                            ..Default::default()
                        }),
                        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                            site_keys: vec!["left".into(), "right".into()],
                            ..Default::default()
                        }))),
                        ..Default::default()
                    });
                    let mid_x = ((r.x0 + r.x1) / 2 / 10) * 10;
                    let w = 300;
                    let t = 50;
                    let y_lo = r.y0;
                    let y_hi = (r.y0 + 200).min(r.y1);
                    let lx0 = mid_x - 400;
                    let lx1 = lx0 + w;
                    let rx0 = mid_x + 100;
                    let rx1 = rx0 + w;
                    let left_u = CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: lx0,
                                x1: lx0 + t,
                                y_intervals: vec![YInterval {
                                    y0: y_lo,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: lx0 + t,
                                x1: lx1 - t,
                                y_intervals: vec![YInterval {
                                    y0: y_hi - t,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: lx1 - t,
                                x1: lx1,
                                y_intervals: vec![YInterval {
                                    y0: y_lo,
                                    y1: y_hi,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    };
                    let right_reg = if right_missing_leg {
                        CanonicalRegion {
                            slabs: vec![
                                RegionSlab {
                                    x0: rx0,
                                    x1: rx0 + t,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + t,
                                    x1: rx1,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }
                    } else if right_split_crossbar {
                        CanonicalRegion {
                            slabs: vec![
                                RegionSlab {
                                    x0: rx0,
                                    x1: rx0 + t,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + t,
                                    x1: rx0 + w / 2,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx0 + w / 2,
                                    x1: rx1 - t,
                                    y_intervals: vec![YInterval {
                                        y0: y_hi - t,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                                RegionSlab {
                                    x0: rx1 - t,
                                    x1: rx1,
                                    y_intervals: vec![YInterval {
                                        y0: y_lo,
                                        y1: y_hi,
                                        ..Default::default()
                                    }],
                                    ..Default::default()
                                },
                            ],
                            ..Default::default()
                        }
                    } else {
                        left_u.clone()
                    };
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: false,
                        sites: vec![
                            Site {
                                key: "left".into(),
                                layer: (*layer).into(),
                                region: MessageField::some(left_u),
                                straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                                ..Default::default()
                            },
                            Site {
                                key: "right".into(),
                                layer: (*layer).into(),
                                region: MessageField::some(right_reg),
                                straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    });
                } else {
                    let reg = CanonicalRegion {
                        slabs: vec![RegionSlab {
                            x0: r.x0,
                            x1: r.x1,
                            y_intervals: vec![YInterval {
                                y0: r.y0,
                                y1: r.y1,
                                ..Default::default()
                            }],
                            ..Default::default()
                        }],
                        ..Default::default()
                    };
                    ports.push(InterfacePort {
                        name: net,
                        single_unnamed_site: true,
                        sites: vec![Site {
                            key: String::new(),
                            layer: (*layer).into(),
                            region: MessageField::some(reg),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        }],
                        ..Default::default()
                    });
                }
            }
            let iface = PhysicalInterface {
                format_version: physical_interface::FORMAT_VERSION,
                semantics_version: physical_interface::SEMANTICS_VERSION,
                identity: MessageField::some(InterfaceIdentity {
                    target_label: target.into(),
                    top_cell: lib.top.clone(),
                    pdk: lib.pdk.clone(),
                    pdk_rules_digest: pdk_digest.clone(),
                    cell_fingerprint: fp,
                    declarations_digest: format!("decl-{field}"),
                    unchecked: false,
                    ..Default::default()
                }),
                outline: MessageField::some(outline),
                ports,
                requirements,
                ..Default::default()
            };
            let expected = physical_interface::expected_identity_of(&iface).expect("expected");
            Child::with_binding(
                lib.clone(),
                bytes,
                format!("{target}'s layout"),
                ChildBinding {
                    field: field.into(),
                    target_label: target.into(),
                    interface: Some(iface),
                    expected: Some(expected),
                },
            )
        };

        let bindings = SchematicBindings {
            module: "dac".into(),
            instances: vec![
                InstanceBinding {
                    name: "XC".into(),
                    child_field: "comparator".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XP".into(),
                    child_field: "half_primary".into(),
                    ..Default::default()
                },
                InstanceBinding {
                    name: "XN".into(),
                    child_field: "half_primary".into(),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        base.with_bindings(bindings).with_children(Children::new([
            build_child("comparator", "//pkg:latch", &latch_lib, true),
            build_child("half_primary", "//pkg:half", &half_lib, false),
        ]))
    };

    // 1. `correspondence(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let corr_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         tl = terminal(\"tl\", source = placed.instance(\"XC\").port(\"vdd\").site(\"left\"))\n\
         tr = terminal(\"tr\", source = placed.instance(\"XC\").port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         vr = via(\"vr\", bottom = \"m1\", top = \"m2\", at = tr)\n\
         correspondence(\"u_sym\", [(tl, tr), (vl, vr)], kind = \"mirror_x\", about = (tl, tr))\n",
    );
    run(&build_u_inputs(&corr_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U symmetry must pass: {e:?}"));
    let corr_err = err_text(&corr_src, &build_u_inputs(&corr_src, true, false));
    assert!(
        corr_err.contains("aren't each other's images") || corr_err.contains("exact"),
        "missing-leg L-shape with identical bbox must be rejected by correspondence:\n{corr_err}"
    );

    // 2. `image(...)`: split-crossbar U-shape passes; missing-leg L-shape fails.
    let img_src = program(
        "comp = cells(\"comparator\", \"XC\")\n\
         arrays = cells(\"arrays\", \"XP | XN\", mirrored = [\"XP\"])\n\
         placed = place_rows([comp, arrays], gaps = [exact_gap(\"comparator\", \"arrays\", 0)])\n\
         tl = terminal(\"tl\", source = placed.instance(\"XC\").port(\"vdd\").site(\"left\"))\n\
         tr = terminal(\"tr\", source = placed.instance(\"XC\").port(\"vdd\").site(\"right\"))\n\
         vl = via(\"vl\", bottom = \"m1\", top = \"m2\", at = tl)\n\
         image(\"u_img\", [vl], kind = \"mirror_x\", attach = {tl: tr}, about = (tl, tr))\n",
    );
    run(&build_u_inputs(&img_src, false, true))
        .unwrap_or_else(|e| panic!("split-crossbar U image must pass: {e:?}"));
    let img_err = err_text(&img_src, &build_u_inputs(&img_src, true, false));
    assert!(
        img_err.contains("aren't each other's images") && img_err.contains("checked access sites"),
        "missing-leg L-shape with identical bbox must be rejected by image:\n{img_err}"
    );
}
