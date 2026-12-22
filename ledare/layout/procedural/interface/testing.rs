// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the interface's tests share: a script's errors as text, and the DAC's
//! inputs with a checked physical interface on each child.

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor, InterfaceIdentity,
    InterfacePort, Landmark, PhysicalInterface, RegionSlab, Requirement, RequirementOrigin, Site,
    YInterval, requirement, requirement_origin,
};

use crate::run;
use crate::testing::dac_inputs;

pub(super) fn err_text(text: &str, inp: &crate::Inputs) -> String {
    match run(inp) {
        Ok(_) => panic!("expected script to fail:\n{text}"),
        Err(diags) => diags
            .iter()
            .map(|d| d.render(crate::testing::NAME, text))
            .collect::<Vec<_>>()
            .join("\n"),
    }
}

pub(super) fn checked_dac_inputs(text: &str, nonrect_vdd: bool) -> crate::Inputs {
    checked_dac_inputs_full(text, nonrect_vdd, false, false)
}

pub(super) fn checked_dac_inputs_with_options(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
) -> crate::Inputs {
    checked_dac_inputs_full(text, nonrect_vdd, designate_nonrect_strip, false)
}

pub(super) fn checked_dac_inputs_full(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd: bool,
) -> crate::Inputs {
    checked_dac_inputs_with_key(
        text,
        nonrect_vdd,
        designate_nonrect_strip,
        sole_named_vdd.then_some("bus"),
        "sig_mid",
    )
}

pub(super) fn checked_dac_inputs_with_key(
    text: &str,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd_key: Option<&str>,
    landmark_name: &str,
) -> crate::Inputs {
    checked_dac_inputs_on_full(
        dac_inputs(text),
        nonrect_vdd,
        designate_nonrect_strip,
        sole_named_vdd_key,
        landmark_name,
    )
}

pub(super) fn checked_dac_inputs_on(
    base: crate::Inputs,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
) -> crate::Inputs {
    checked_dac_inputs_on_full(base, nonrect_vdd, designate_nonrect_strip, None, "sig_mid")
}

fn checked_dac_inputs_on_full(
    base: crate::Inputs,
    nonrect_vdd: bool,
    designate_nonrect_strip: bool,
    sole_named_vdd_key: Option<&str>,
    landmark_name: &str,
) -> crate::Inputs {
    let sole_named_vdd = sole_named_vdd_key.is_some();
    let latch_lib = base.cells()[0].clone();
    let half_lib = base.cells()[1].clone();
    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());

    let build_checked = |field: &str,
                         target: &str,
                         lib: &Library,
                         multi_vdd: bool,
                         nonrect: bool,
                         landmark_y_qnm: i64|
     -> Child {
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
        let rect_region = |x0: i64, y0: i64, x1: i64, y1: i64| CanonicalRegion {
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
        };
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
            if multi_vdd && sole_named_vdd && net == "vdd" {
                let (layer, r) = &pins[0];
                let reg = rect_region(r.x0, r.y0, r.x1, r.y1);
                ports.push(InterfacePort {
                    name: net,
                    single_unnamed_site: false,
                    sites: vec![Site {
                        key: sole_named_vdd_key.unwrap_or("bus").into(),
                        layer: (*layer).into(),
                        region: MessageField::some(reg),
                        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                        ..Default::default()
                    }],
                    ..Default::default()
                });
            } else if multi_vdd && net == "vdd" {
                let (layer, r) = &pins[0];
                let mid_x = (r.x0 + r.x1) / 2;
                let left_reg = rect_region(r.x0, r.y0, mid_x - 20, r.y1);
                let right_reg = rect_region(mid_x + 20, r.y0, r.x1, r.y1);
                let probe_reg = rect_region(mid_x - 10, r.y0, mid_x + 10, r.y1);
                let l_site_reg = if nonrect {
                    // Explicit L-shaped nonrectangular region (2 slabs of different y spans).
                    CanonicalRegion {
                        slabs: vec![
                            RegionSlab {
                                x0: r.x0,
                                x1: r.x0 + 60,
                                y_intervals: vec![YInterval {
                                    y0: r.y0,
                                    y1: r.y1,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                            RegionSlab {
                                x0: r.x0 + 60,
                                x1: mid_x - 20,
                                y_intervals: vec![YInterval {
                                    y0: r.y0,
                                    y1: r.y0 + 60,
                                    ..Default::default()
                                }],
                                ..Default::default()
                            },
                        ],
                        ..Default::default()
                    }
                } else {
                    left_reg
                };
                let left_designated = if nonrect && designate_nonrect_strip {
                    let slab0 = &l_site_reg.slabs[0];
                    let yint = &slab0.y_intervals[0];
                    MessageField::some(DesignatedConductor {
                        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                        x0: slab0.x0,
                        y0: yint.y0,
                        x1: slab0.x1,
                        y1: yint.y1,
                        mating_ends: vec![physical_interface_rust_proto::ledare::MatingEnd {
                            side: EnumValue::from(circuit_rust_proto::ledare::port::Edge::TOP),
                            continuable: true,
                            ..Default::default()
                        }],
                        ..Default::default()
                    })
                } else {
                    MessageField::none()
                };
                ports.push(InterfacePort {
                    name: net.clone(),
                    single_unnamed_site: false,
                    sites: vec![
                        Site {
                            key: "left".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(l_site_reg),
                            straight_orientation: EnumValue::from(if nonrect {
                                Axis::AXIS_UNSPECIFIED
                            } else {
                                Axis::AXIS_HORIZONTAL
                            }),
                            designated: left_designated,
                            optional_site: false,
                            ..Default::default()
                        },
                        Site {
                            key: "right".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(right_reg),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            optional_site: false,
                            ..Default::default()
                        },
                        Site {
                            key: "probe".into(),
                            layer: (*layer).into(),
                            region: MessageField::some(probe_reg),
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            optional_site: true,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                });
                requirements.push(Requirement {
                    port: net.clone(),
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
            } else {
                let (layer, r) = &pins[0];
                let reg = rect_region(r.x0, r.y0, r.x1, r.y1);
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
            landmarks: vec![Landmark {
                name: landmark_name.into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: landmark_y_qnm,
                ..Default::default()
            }],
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
        build_checked(
            "comparator",
            "//pkg:latch",
            &latch_lib,
            true,
            nonrect_vdd,
            1600,
        ),
        build_checked("half_primary", "//pkg:half", &half_lib, false, false, 800),
    ]))
}
