// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the tests of several pieces draw and publish.

use buffa::{EnumValue, Message, MessageField};
use cell_box::bbox;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Rect as CellRect, Shape, cell};
use cell_tree::Tree;
use circuit_rust_proto::ledare::port;
use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, Axis, ConnectForm, ConnectRequirement, DesignatedConductor, Guarantee,
    InterfaceIdentity, InterfacePin, InterfacePort, Landmark, MatingEnd, MatingOfferGuarantee,
    PhysicalInterface, PortGroup, PublishedPositionGuarantee, Requirement, RequirementOrigin,
    guarantee, requirement, requirement_origin,
};

use crate::{
    FORMAT_VERSION, Region, SEMANTICS_VERSION, proto_rect, sha256_hex, top_cell_fingerprint,
};

pub(crate) fn all_eight_orientations(dx: i64, dy: i64) -> [Transform; 8] {
    [
        Transform::checked(dx, dy, 0, false).unwrap(),
        Transform::checked(dx, dy, 90, false).unwrap(),
        Transform::checked(dx, dy, 180, false).unwrap(),
        Transform::checked(dx, dy, 270, false).unwrap(),
        Transform::checked(dx, dy, 0, true).unwrap(),
        Transform::checked(dx, dy, 90, true).unwrap(),
        Transform::checked(dx, dy, 180, true).unwrap(),
        Transform::checked(dx, dy, 270, true).unwrap(),
    ]
}

pub(crate) fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

pub(crate) fn proto_rect_of(
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
) -> MessageField<CellRect, buffa::Inline<CellRect>> {
    MessageField::some(CellRect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    })
}

pub(crate) fn make_drawn_tree(top: &str, pdk: &str, width: i64) -> Tree {
    let lib = Library {
        cells: vec![Cell {
            name: top.to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![Shape {
                    layer: "m1".to_string(),
                    net: "y".to_string(),
                    rect: proto_rect_of(0, 0, width, 1000),
                    ..Default::default()
                }],
                pins: vec![Pin {
                    net: "y".to_string(),
                    layer: "m1".to_string(),
                    rect: proto_rect_of(0, 0, width, 1000),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: top.to_string(),
        pdk: pdk.to_string(),
        ..Default::default()
    };
    let bytes = lib.encode_to_vec();
    Tree::read(bytes).expect("valid tree")
}

pub(crate) fn make_checked_interface(tree: &Tree, target_label: &str) -> PhysicalInterface {
    let fp = top_cell_fingerprint(tree).expect("fingerprint");
    let bounds = bbox(tree).expect("bbox");
    let reg = Region::from_rects([bounds]).expect("region");
    PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            target_label: target_label.to_string(),
            pdk: tree.library().pdk.clone(),
            pdk_rules_digest: sha256_hex(b"pdk-rules-v1"),
            circuit_digest: sha256_hex(b"circuit-v1"),
            top_cell: tree.library().top.clone(),
            cell_fingerprint: fp,
            declarations_digest: sha256_hex(b"decls-v1"),
            child_interfaces: vec![],
            unchecked: false,
            ..Default::default()
        }),
        outline: MessageField::some(proto_rect(bounds)),
        port_groups: vec![PortGroup {
            name: "sig".to_string(),
            ports: vec!["y".to_string()],
            ..Default::default()
        }],
        landmarks: vec![Landmark {
            name: "mid".to_string(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            coordinate_quarter_nm: 2 * (bounds.x0 + bounds.x1),
            ..Default::default()
        }],
        ports: vec![InterfacePort {
            name: "y".to_string(),
            group: "sig".to_string(),
            can_leave_open: false,
            single_unnamed_pin: false,
            pins: vec![InterfacePin {
                key: "top".to_string(),
                layer: "m1".to_string(),
                region: MessageField::some(reg.to_proto()),
                straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                designated: MessageField::some(DesignatedConductor {
                    orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    x0: bounds.x0,
                    y0: bounds.y0,
                    x1: bounds.x1,
                    y1: bounds.y1,
                    mating_ends: vec![MatingEnd {
                        side: EnumValue::from(port::Edge::TOP),
                        continuable: true,
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                optional_pin: false,
                origins: vec![],
                ..Default::default()
            }],
            ..Default::default()
        }],
        guarantees: vec![
            Guarantee {
                kind: Some(guarantee::Kind::Abutment(Box::new(AbutmentGuarantee {
                    edges: vec![
                        EnumValue::from(port::Edge::LEFT),
                        EnumValue::from(port::Edge::RIGHT),
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::PublishedPosition(Box::new(
                    PublishedPositionGuarantee {
                        landmark: "mid".to_string(),
                        axis: EnumValue::from(Axis::AXIS_VERTICAL),
                        coordinate_nm: (bounds.x0 + bounds.x1) / 2,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: "y".to_string(),
                        pin_key: "top".to_string(),
                        side: EnumValue::from(port::Edge::TOP),
                        continuable: true,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        requirements: vec![Requirement {
            port: "y".to_string(),
            origin: MessageField::some(RequirementOrigin {
                source: Some(requirement_origin::Source::Own(Box::default())),
                ..Default::default()
            }),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                pin_keys: vec!["top".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}
