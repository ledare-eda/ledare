// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the interface's tests share: a script's errors as text, and the DAC's
//! inputs with a checked physical interface on each child.

use std::collections::BTreeMap;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Geometry, Library, Rect as ProtoRect, cell};
use cell_tree::Tree;
use child_cells::{Child, ChildBinding, Children};
use declarations_rust_proto::ledare::procedural::{InstanceBinding, SchematicBindings};
use physical_interface_rust_proto::ledare::{
    Axis, CanonicalRegion, ConnectForm, ConnectRequirement, DesignatedConductor, InterfaceIdentity,
    InterfacePin, InterfacePort, Landmark, MatingEnd, PhysicalInterface, RegionSlab, Requirement,
    RequirementOrigin, YInterval, requirement, requirement_origin,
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
    let latch_lib = base.cells()[0].clone();
    let half_lib = base.cells()[1].clone();
    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());
    let landmark = |coordinate_quarter_nm: i64| {
        vec![Landmark {
            name: landmark_name.into(),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            coordinate_quarter_nm,
            ..Default::default()
        }]
    };

    let mut latch_ports = Vec::new();
    let mut latch_requirements = Vec::new();
    for (net, pins) in pins_by_net(&latch_lib) {
        let (layer, r) = &pins[0];
        if net != "vdd" {
            latch_ports.push(unnamed_pin_port(net, layer, r));
        } else if let Some(key) = sole_named_vdd_key {
            let pins = vec![pin(key, layer, rect_region(r))];
            latch_ports.push(named_pins_port(net, pins));
        } else {
            latch_requirements.push(connect_left_and_right(&net));
            let pins = split_vdd_pins(layer, r, nonrect_vdd, designate_nonrect_strip);
            latch_ports.push(named_pins_port(net, pins));
        }
    }
    let latch = PhysicalInterface {
        outline: MessageField::some(drawn_bounds(&latch_lib)),
        landmarks: landmark(1600),
        ports: latch_ports,
        requirements: latch_requirements,
        ..Default::default()
    };
    let half = PhysicalInterface {
        outline: MessageField::some(drawn_bounds(&half_lib)),
        landmarks: landmark(800),
        ports: unnamed_pin_ports(&half_lib),
        ..Default::default()
    };
    base.with_bindings(dac_bindings("dac", "half_primary"))
        .with_children(Children::new([
            checked_child("comparator", "//pkg:latch", &latch_lib, &pdk_digest, latch),
            checked_child("half_primary", "//pkg:half", &half_lib, &pdk_digest, half),
        ]))
}

/// The comparator's `vdd` in three pins side by side, the optional `probe`
/// between `left` and `right`. Where `nonrect` is set, `left` is an L, its
/// upright designated where `designate` is.
fn split_vdd_pins(layer: &str, r: &ProtoRect, nonrect: bool, designate: bool) -> Vec<InterfacePin> {
    let mid_x = (r.x0 + r.x1) / 2;
    let left = if nonrect {
        // Explicit L-shaped nonrectangular region (2 slabs of different y spans).
        let designated = designate.then(|| DesignatedConductor {
            orientation: EnumValue::from(Axis::AXIS_VERTICAL),
            x0: r.x0,
            y0: r.y0,
            x1: r.x0 + 60,
            y1: r.y1,
            mating_ends: vec![MatingEnd {
                side: EnumValue::from(circuit_rust_proto::ledare::port::Edge::TOP),
                continuable: true,
                ..Default::default()
            }],
            ..Default::default()
        });
        InterfacePin {
            straight_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
            designated: designated.into(),
            ..pin(
                "left",
                layer,
                region(&[
                    (r.x0, r.y0, r.x0 + 60, r.y1),
                    (r.x0 + 60, r.y0, mid_x - 20, r.y0 + 60),
                ]),
            )
        }
    } else {
        pin("left", layer, region(&[(r.x0, r.y0, mid_x - 20, r.y1)]))
    };
    vec![
        left,
        pin("right", layer, region(&[(mid_x + 20, r.y0, r.x1, r.y1)])),
        InterfacePin {
            optional_pin: true,
            ..pin(
                "probe",
                layer,
                region(&[(mid_x - 10, r.y0, mid_x + 10, r.y1)]),
            )
        },
    ]
}

/// The DAC's inputs of `text` with port group `"supply"` on `latch` (`vdd`,
/// `vss`) and checked child interfaces for `XC`, `XP`, `XN`.
pub(super) fn grouped_checked_inputs(text: &str) -> crate::Inputs {
    let mut pkg = crate::testing::dac();
    for m in &mut pkg.modules {
        if m.name == "latch" {
            let mut supply_ports = Vec::new();
            let mut rest = Vec::new();
            for mut p in std::mem::take(&mut m.ports) {
                if p.name == "vdd" || p.name == "vss" {
                    p.group = "supply".into();
                    supply_ports.push(p);
                } else {
                    rest.push(p);
                }
            }
            supply_ports.sort_by(|a, b| a.name.cmp(&b.name)); // vdd then vss
            m.ports.extend(supply_ports);
            m.ports.extend(rest);
        }
    }
    let base = crate::testing::dac_inputs_of(text, pkg);
    let latch_lib = base.cells()[0].clone();
    let half_lib = base.cells()[1].clone();
    let pdk_digest = physical_interface::sha256_hex(&base.tech().pdk().encode_to_vec());
    let with_landmark = |lib: &Library, ports: Vec<InterfacePort>| {
        let outline = drawn_bounds(lib);
        PhysicalInterface {
            landmarks: vec![Landmark {
                name: "signal".into(),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                coordinate_quarter_nm: (outline.y0 + outline.y1) * 2,
                ..Default::default()
            }],
            outline: MessageField::some(outline),
            ports,
            ..Default::default()
        }
    };
    let latch_ports = pins_by_net(&latch_lib)
        .into_iter()
        .map(|(net, pins)| {
            let (layer, r) = &pins[0];
            if net != "vdd" {
                return unnamed_pin_port(net, layer, r);
            }
            let mid = (r.x0 + r.x1) / 2;
            let pins = vec![
                pin("left", layer, region(&[(r.x0, r.y0, mid - 20, r.y1)])),
                pin("right", layer, region(&[(mid + 20, r.y0, r.x1, r.y1)])),
            ];
            named_pins_port(net, pins)
        })
        .collect();
    let latch = PhysicalInterface {
        requirements: vec![connect_left_and_right("vdd")],
        ..with_landmark(&latch_lib, latch_ports)
    };
    let half = with_landmark(&half_lib, unnamed_pin_ports(&half_lib));
    base.with_bindings(dac_bindings("", "half"))
        .with_children(Children::new([
            checked_child(
                "comparator",
                "@@//test:latch",
                &latch_lib,
                &pdk_digest,
                latch,
            ),
            checked_child("half", "@@//test:half", &half_lib, &pdk_digest, half),
        ]))
        .without_port_pin_check()
}

/// The schematic's bindings of the DAC's comparator and its two halves, whose
/// child is the field `half_field`.
pub(super) fn dac_bindings(module: &str, half_field: &str) -> SchematicBindings {
    let instance = |name: &str, child_field: &str| InstanceBinding {
        name: name.into(),
        child_field: child_field.into(),
        ..Default::default()
    };
    SchematicBindings {
        module: module.into(),
        instances: vec![
            instance("XC", "comparator"),
            instance("XP", half_field),
            instance("XN", half_field),
        ],
        ..Default::default()
    }
}

/// The child `field`, of the target `target`, that drew `lib`, with `iface`,
/// whose versions and identity this writes.
pub(super) fn checked_child(
    field: &str,
    target: &str,
    lib: &Library,
    pdk_digest: &str,
    iface: PhysicalInterface,
) -> Child {
    let bytes = lib.encode_to_vec();
    let tree = Tree::read(bytes.clone()).expect("tree");
    let fp = physical_interface::top_cell_fingerprint(&tree).expect("fp");
    let iface = PhysicalInterface {
        format_version: physical_interface::FORMAT_VERSION,
        semantics_version: physical_interface::SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: target.into(),
            top_cell: lib.top.clone(),
            pdk: lib.pdk.clone(),
            pdk_rules_digest: pdk_digest.into(),
            cell_fingerprint: fp,
            declarations_digest: format!("decl-{field}"),
            unchecked: false,
            ..Default::default()
        }),
        ..iface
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
}

/// What the top cell of `lib` draws.
pub(super) fn top_geometry(lib: &Library) -> &Geometry {
    lib.cells
        .iter()
        .find(|c| c.name == lib.top)
        .and_then(|c| match &c.body {
            Some(cell::Body::Geometry(g)) => Some(g.as_ref()),
            _ => None,
        })
        .expect("top geom")
}

/// The pins of the top cell of `lib`, by net, each its layer and rectangle.
pub(super) fn pins_by_net(lib: &Library) -> BTreeMap<String, Vec<(&str, ProtoRect)>> {
    let mut by_net: BTreeMap<String, Vec<(&str, ProtoRect)>> = BTreeMap::new();
    for p in &top_geometry(lib).pins {
        let r = p.rect.as_option().unwrap();
        by_net
            .entry(p.net.clone())
            .or_default()
            .push((p.layer.as_str(), r.clone()));
    }
    by_net
}

/// The bounds of the shapes and pins of the top cell of `lib`.
pub(super) fn drawn_bounds(lib: &Library) -> ProtoRect {
    let geom = top_geometry(lib);
    let mut bounds = ProtoRect {
        x0: i64::MAX,
        y0: i64::MAX,
        x1: i64::MIN,
        y1: i64::MIN,
        ..Default::default()
    };
    for rect in geom
        .shapes
        .iter()
        .filter_map(|s| s.rect.as_option())
        .chain(geom.pins.iter().filter_map(|p| p.rect.as_option()))
    {
        bounds.x0 = bounds.x0.min(rect.x0);
        bounds.y0 = bounds.y0.min(rect.y0);
        bounds.x1 = bounds.x1.max(rect.x1);
        bounds.y1 = bounds.y1.max(rect.y1);
    }
    bounds
}

/// The region of `slabs`, left to right, each `(x0, y0, x1, y1)`.
pub(super) fn region(slabs: &[(i64, i64, i64, i64)]) -> CanonicalRegion {
    CanonicalRegion {
        slabs: slabs
            .iter()
            .map(|&(x0, y0, x1, y1)| RegionSlab {
                x0,
                x1,
                y_intervals: vec![YInterval {
                    y0,
                    y1,
                    ..Default::default()
                }],
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

fn rect_region(r: &ProtoRect) -> CanonicalRegion {
    region(&[(r.x0, r.y0, r.x1, r.y1)])
}

/// A horizontal pin, `key` "" for a port's single unnamed one.
pub(super) fn pin(key: &str, layer: &str, region: CanonicalRegion) -> InterfacePin {
    InterfacePin {
        key: key.into(),
        layer: layer.into(),
        region: MessageField::some(region),
        straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
        ..Default::default()
    }
}

pub(super) fn named_pins_port(net: String, pins: Vec<InterfacePin>) -> InterfacePort {
    InterfacePort {
        name: net,
        single_unnamed_pin: false,
        pins,
        ..Default::default()
    }
}

/// The port `net` whose single unnamed pin is `r`.
pub(super) fn unnamed_pin_port(net: String, layer: &str, r: &ProtoRect) -> InterfacePort {
    InterfacePort {
        name: net,
        single_unnamed_pin: true,
        pins: vec![pin("", layer, rect_region(r))],
        ..Default::default()
    }
}

/// A port for each net of the top cell of `lib`, on the net's first pin.
pub(super) fn unnamed_pin_ports(lib: &Library) -> Vec<InterfacePort> {
    pins_by_net(lib)
        .into_iter()
        .map(|(net, pins)| {
            let (layer, r) = &pins[0];
            unnamed_pin_port(net, layer, r)
        })
        .collect()
}

/// The child's own requirement that its parent connect the pins `left` and
/// `right` of `port`.
pub(super) fn connect_left_and_right(port: &str) -> Requirement {
    Requirement {
        port: port.into(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
            pin_keys: vec!["left".into(), "right".into()],
            ..Default::default()
        }))),
        ..Default::default()
    }
}
