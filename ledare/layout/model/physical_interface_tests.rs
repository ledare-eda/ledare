// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use super::*;
use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{
    Cell, ExternalGds, Geometry, Library, Pin, Rect as CellRect, Shape, cell,
};
use geometry::{Rect, Transform};
use physical_interface_rust_proto::ledare::{
    AbutmentGuarantee, CanonicalRegion, ChildInterfaceDigest, ChildRequirementOrigin,
    ConnectRequirement, Guarantee, Landmark, MatingEnd, MatingOfferGuarantee, PortGroup,
    PublishedPositionGuarantee, RegionSlab, Requirement, RequirementOrigin, SiteOrigin,
    YInterval as YIntervalPb,
};

fn all_eight_orientations(dx: i64, dy: i64) -> [Transform; 8] {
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

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn proto_rect_of(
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

fn make_drawn_tree(top: &str, pdk: &str, width: i64) -> Tree {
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

fn make_checked_interface(tree: &Tree, target_label: &str) -> PhysicalInterface {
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
            single_unnamed_site: false,
            sites: vec![Site {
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
                optional_site: false,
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
                        site_key: "top".to_string(),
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
                site_keys: vec!["top".to_string()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn region_empty_and_single_rect_basics() {
    let empty = Region::empty();
    assert!(empty.is_empty());
    assert!(!empty.is_rectangle());
    assert_eq!(empty.single_rect(), None);
    assert_eq!(empty.bounds(), None);
    assert!(!empty.contains_point(0, 0));
    assert!(!empty.contains_rect(&rect(0, 0, 10, 10)));

    // Rejects empty input rects.
    assert!(matches!(
        Region::from_rects([rect(10, 0, 10, 5)]),
        Err(RegionError::EmptyRect(_))
    ));
    assert!(matches!(
        Region::from_rects([rect(0, 5, 10, 5)]),
        Err(RegionError::EmptyRect(_))
    ));

    // Coalescing horizontal vs vertical split of one rectangle yields a single rectangle.
    let horiz_split = Region::from_rects([rect(0, 0, 100, 40), rect(0, 40, 100, 100)]).unwrap();
    let vert_split = Region::from_rects([rect(0, 0, 60, 100), rect(60, 0, 100, 100)]).unwrap();
    let overlap_split = Region::from_rects([
        rect(0, 0, 70, 60),
        rect(30, 0, 100, 60),
        rect(0, 40, 100, 100),
    ])
    .unwrap();
    assert_eq!(horiz_split, vert_split);
    assert_eq!(vert_split, overlap_split);
    assert!(horiz_split.is_rectangle());
    assert_eq!(horiz_split.single_rect(), Some(rect(0, 0, 100, 100)));
    assert_eq!(horiz_split.bounds(), Some(rect(0, 0, 100, 100)));
    assert_eq!(horiz_split.slabs().len(), 1);
}

#[test]
fn region_subdivision_invariance_for_l_u_plus_notched_and_holed_across_all_8_orientations() {
    // Pairs of equivalent (horizontal-biased vs vertical-biased) subdivisions.
    let cases: [(&str, Vec<Rect>, Vec<Rect>); 5] = [
        (
            "L-shape",
            vec![rect(0, 0, 10, 30), rect(10, 0, 30, 10)],
            vec![rect(0, 0, 30, 10), rect(0, 10, 10, 30)],
        ),
        (
            "U-shape",
            vec![rect(0, 0, 10, 30), rect(20, 0, 30, 30), rect(10, 0, 20, 10)],
            vec![
                rect(0, 0, 30, 10),
                rect(0, 10, 10, 30),
                rect(20, 10, 30, 30),
            ],
        ),
        (
            "plus-shape",
            vec![rect(10, 0, 20, 30), rect(0, 10, 30, 20)],
            vec![
                rect(0, 10, 10, 20),
                rect(10, 0, 20, 10),
                rect(10, 10, 20, 20),
                rect(10, 20, 20, 30),
                rect(20, 10, 30, 20),
            ],
        ),
        (
            "notched-rect",
            vec![
                rect(0, 0, 40, 20),
                rect(0, 20, 15, 30),
                rect(25, 20, 40, 30),
            ],
            vec![rect(0, 0, 15, 30), rect(15, 0, 25, 20), rect(25, 0, 40, 30)],
        ),
        (
            "holed-ring",
            vec![
                rect(0, 0, 10, 30),
                rect(20, 0, 30, 30),
                rect(10, 0, 20, 10),
                rect(10, 20, 20, 30),
            ],
            vec![
                rect(0, 0, 30, 10),
                rect(0, 20, 30, 30),
                rect(0, 10, 10, 20),
                rect(20, 10, 30, 20),
            ],
        ),
    ];

    for (name, a_rects, b_rects) in cases {
        let a = Region::from_rects(a_rects.clone()).unwrap();
        let b = Region::from_rects(b_rects.clone()).unwrap();
        assert_eq!(a, b, "{name}: canonical slabs differ");
        assert!(
            !a.is_rectangle(),
            "{name}: should not be a single rectangle"
        );
        assert_eq!(a.single_rect(), None, "{name}");

        // Strict proto round-trip preserves canonical representation.
        let proto = a.to_proto();
        assert_eq!(Region::from_proto_strict(&proto).unwrap(), a, "{name}");

        // Transform equivalence across all 8 orthogonal orientations.
        for t in all_eight_orientations(125, -340) {
            let ta = a.transform(&t).unwrap();
            let tb = b.transform(&t).unwrap();
            assert_eq!(ta, tb, "{name} under {t:?}");
            // Transforming back by inverse restores the exact region.
            let inv = t.inverse();
            assert_eq!(ta.transform(&inv).unwrap(), a, "{name} inverse under {t:?}");
        }
    }
}

#[test]
fn region_containment_handles_holes_notches_and_shared_slab_boundaries() {
    // 30x30 square with 10x10 center hole [10, 20] x [10, 20].
    let ring = Region::from_rects([
        rect(0, 0, 30, 10),
        rect(0, 20, 30, 30),
        rect(0, 10, 10, 20),
        rect(20, 10, 30, 20),
    ])
    .unwrap();

    // Hole interior is excluded; boundary points are included.
    assert!(!ring.contains_point(15, 15));
    assert!(ring.contains_point(10, 15));
    assert!(ring.contains_point(20, 15));
    assert!(ring.contains_point(15, 10));
    assert!(ring.contains_point(15, 20));
    assert!(ring.contains_point(0, 0));
    assert!(ring.contains_point(30, 30));
    assert!(!ring.contains_point(-1, 0));

    // Spanning rectangle along bottom arm is contained; spanning across hole is not.
    assert!(ring.contains_rect(&rect(2, 2, 28, 8)));
    assert!(ring.contains_rect(&rect(0, 0, 30, 10)));
    assert!(ring.contains_rect(&rect(0, 0, 10, 30)));
    assert!(!ring.contains_rect(&rect(5, 5, 25, 25)));
    assert!(!ring.contains_rect(&rect(10, 10, 20, 20)));
    assert!(!ring.contains_rect(&rect(8, 12, 12, 18)));
    // Degenerate rect returns false.
    assert!(!ring.contains_rect(&rect(5, 5, 5, 8)));

    // Union of two disjoint arms + bridge closes into a U.
    let left = Region::from_rects([rect(0, 0, 10, 30)]).unwrap();
    let right = Region::from_rects([rect(20, 0, 30, 30)]).unwrap();
    let bridge = Region::from_rects([rect(10, 0, 20, 10)]).unwrap();
    let u = left.union(&right).union(&bridge);
    assert!(u.contains_point(10, 25)); // shared slab boundary on left arm
    assert!(!u.contains_point(15, 25)); // empty middle of U
    assert!(u.contains_rect(&rect(0, 0, 30, 10)));
    assert!(!u.contains_rect(&rect(0, 0, 30, 15)));
}

#[test]
fn region_proto_strict_rejects_uncoalesced_and_normalized_fixes_it() {
    let uncoalesced = CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 0,
                x1: 10,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 20,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 10,
                x1: 20,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 20,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    assert!(matches!(
        Region::from_proto_strict(&uncoalesced),
        Err(RegionError::NonCanonical(_))
    ));
    let normalized = Region::from_proto_normalized(&uncoalesced).unwrap();
    assert_eq!(normalized.single_rect(), Some(rect(0, 0, 20, 20)));
}

#[test]
fn canonical_public_bytes_excludes_only_target_label_and_normalizes_regions() {
    let tree = make_drawn_tree("inv_1234", "gf180mcuD", 500);
    let iface_a = make_checked_interface(&tree, "@@//pkg_a:inv");
    let mut iface_b = make_checked_interface(&tree, "@@//pkg_b:inv_alias");

    // Split iface_b's site region into two uncoalesced slabs (same coverage).
    iface_b.ports[0].sites[0].region = MessageField::some(CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 0,
                x1: 200,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 200,
                x1: 500,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 1000,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    });

    // Public bytes ignore target_label and normalize equivalent subdivisions.
    assert_eq!(
        canonical_public_bytes(&iface_a).unwrap(),
        canonical_public_bytes(&iface_b).unwrap()
    );
    assert!(same_public_interface(&iface_a, &iface_b).unwrap());
    // Full interface_digest STILL distinguishes different target labels.
    assert_ne!(interface_digest(&iface_a), interface_digest(&iface_b));

    // Same target_label with equivalent subdivision produces IDENTICAL interface_digest.
    let mut iface_a_split = iface_b.clone();
    iface_a_split.identity.as_option_mut().unwrap().target_label = "@@//pkg_a:inv".to_string();
    assert_eq!(interface_digest(&iface_a), interface_digest(&iface_a_split));

    // Changing policy (ONE_OF vs ALL_OF) changes BOTH canonical_public_bytes and digest.
    let mut policy_changed = iface_a.clone();
    if let Some(requirement::Kind::Connect(c)) = &mut policy_changed.requirements[0].kind {
        c.form = EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF);
    }
    assert_ne!(
        canonical_public_bytes(&iface_a).unwrap(),
        canonical_public_bytes(&policy_changed).unwrap()
    );
    assert_ne!(
        interface_digest(&iface_a),
        interface_digest(&policy_changed)
    );

    // Changing origins changes canonical_public_bytes.
    let mut origin_changed = iface_a.clone();
    origin_changed.ports[0].sites[0].origins.push(SiteOrigin {
        instance: "X1".to_string(),
        port: "y".to_string(),
        site_key: "top".to_string(),
        ..Default::default()
    });
    assert_ne!(
        canonical_public_bytes(&iface_a).unwrap(),
        canonical_public_bytes(&origin_changed).unwrap()
    );

    // Changing child_interfaces changes canonical_public_bytes.
    let mut child_changed = iface_a.clone();
    child_changed
        .identity
        .as_option_mut()
        .unwrap()
        .child_interfaces
        .push(ChildInterfaceDigest {
            field: "stage".to_string(),
            target_label: "@@//blocks/inv:inv".to_string(),
            interface_digest: sha256_hex(b"child-v1"),
            ..Default::default()
        });
    assert_ne!(
        canonical_public_bytes(&iface_a).unwrap(),
        canonical_public_bytes(&child_changed).unwrap()
    );

    // Changing requirement origin (own vs child) changes canonical_public_bytes.
    let mut req_origin_changed = iface_a.clone();
    req_origin_changed.requirements[0].origin = MessageField::some(RequirementOrigin {
        source: Some(requirement_origin::Source::Child(Box::new(
            ChildRequirementOrigin {
                instance: "X1".to_string(),
                child_port: "y".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    assert_ne!(
        canonical_public_bytes(&iface_a).unwrap(),
        canonical_public_bytes(&req_origin_changed).unwrap()
    );
}

#[test]
fn validate_child_interface_catches_all_mismatches_and_swapped_policies() {
    let tree = make_drawn_tree("inv_1234", "gf180mcuD", 500);
    let iface = make_checked_interface(&tree, "@@//blocks/inv:inv");
    let expected = expected_identity_of(&iface).unwrap();

    // Valid checked pair passes (both with None and with matching pdk_rules_digest).
    let pdk_digest = iface.identity.as_option().unwrap().pdk_rules_digest.clone();
    validate_child_interface(&iface, &tree, &expected, None).expect("valid checked child");
    validate_child_interface(&iface, &tree, &expected, Some(&pdk_digest))
        .expect("valid checked child with matching pdk_rules_digest");

    // Stale PDK rules digest compared against caller's active PDK descriptor is caught!
    let other_pdk_digest = sha256_hex(b"pdk-rules-other");
    assert!(matches!(
        validate_child_interface(&iface, &tree, &expected, Some(&other_pdk_digest)),
        Err(InterfaceError::IdentityMismatch(_))
    ));
    let mut empty_pdk_digest = iface.clone();
    empty_pdk_digest
        .identity
        .as_option_mut()
        .unwrap()
        .pdk_rules_digest
        .clear();
    let empty_pdk_expected = expected_identity_of(&empty_pdk_digest).unwrap();
    assert!(matches!(
        validate_child_interface(
            &empty_pdk_digest,
            &tree,
            &empty_pdk_expected,
            Some(&pdk_digest)
        ),
        Err(InterfaceError::IdentityMismatch(_))
    ));

    // Swapped policy on identical geometry (same cell fingerprint, different policy) is caught!
    let mut swapped_policy = iface.clone();
    if let Some(requirement::Kind::Connect(c)) = &mut swapped_policy.requirements[0].kind {
        c.form = EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF);
    }
    let err = validate_child_interface(&swapped_policy, &tree, &expected, None).unwrap_err();
    assert!(matches!(err, InterfaceError::IdentityMismatch(_)), "{err}");

    // Stale PDK rules descriptor (different pdk_rules_digest) is caught!
    let mut stale_pdk = iface.clone();
    stale_pdk.identity.as_option_mut().unwrap().pdk_rules_digest = sha256_hex(b"pdk-rules-v2");
    assert!(matches!(
        validate_child_interface(&stale_pdk, &tree, &expected, None),
        Err(InterfaceError::IdentityMismatch(_))
    ));

    // Stale cell library (different geometry -> different cell fingerprint) is caught!
    let other_tree = make_drawn_tree("inv_1234", "gf180mcuD", 600);
    assert!(matches!(
        validate_child_interface(&iface, &other_tree, &expected, None),
        Err(InterfaceError::IdentityMismatch(_))
    ));

    // Wrong PDK on tree is caught!
    let sky_tree = make_drawn_tree("inv_1234", "sky130A", 500);
    assert!(matches!(
        validate_child_interface(&iface, &sky_tree, &expected, None),
        Err(InterfaceError::IdentityMismatch(_))
    ));

    // Unchecked interface is explicitly refused!
    let mut unchecked = iface.clone();
    unchecked.identity.as_option_mut().unwrap().unchecked = true;
    let unchecked_expected = expected_identity_of(&unchecked).unwrap();
    assert!(matches!(
        validate_child_interface(&unchecked, &tree, &unchecked_expected, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));

    // Unsupported format or semantics version is refused!
    let mut bad_fmt = iface.clone();
    bad_fmt.format_version = 99;
    assert!(matches!(
        validate_child_interface(&bad_fmt, &tree, &expected, None),
        Err(InterfaceError::UnsupportedFormatVersion { found: 99, .. })
    ));
    let mut bad_sem = iface.clone();
    bad_sem.semantics_version = 42;
    assert!(matches!(
        validate_child_interface(&bad_sem, &tree, &expected, None),
        Err(InterfaceError::UnsupportedSemanticsVersion { found: 42, .. })
    ));
}

#[test]
fn project_external_gds_preserves_pins_and_is_refused_by_checked_gates() {
    let raw_gds = b"FAKE_GDS_STREAM_PAYLOAD_V1".to_vec();
    let lib = Library {
        cells: vec![Cell {
            name: "ext_macro".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: raw_gds.clone(),
                cell: "ext_macro".to_string(),
                pins: vec![
                    Pin {
                        net: "vdd".to_string(),
                        layer: "m3".to_string(),
                        rect: proto_rect_of(0, 900, 1000, 1000),
                        ..Default::default()
                    },
                    Pin {
                        net: "vdd".to_string(),
                        layer: "m2".to_string(),
                        rect: proto_rect_of(0, 0, 200, 100),
                        ..Default::default()
                    },
                    Pin {
                        net: "out".to_string(),
                        layer: "m2".to_string(),
                        rect: proto_rect_of(800, 400, 1000, 600),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        top: "ext_macro".to_string(),
        pdk: "gf180mcuD".to_string(),
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).expect("external tree");

    // Verify cell_box::pins exposes ExternalGds.pins directly.
    assert_eq!(cell_box::pins(&tree, 0).len(), 3);
    assert_eq!(cell_box::external_gds_pins(&tree, 0).unwrap().len(), 3);

    let (iface, report) =
        project_external_gds(&tree, "@@//ext:macro", "gf180mcuD").expect("projected");
    let id = iface.identity.as_option().unwrap();
    assert!(id.unchecked);
    assert_eq!(id.target_label, "@@//ext:macro");
    // Mismatched PDK must be rejected consistently across Rust and Python callers.
    let err = project_external_gds(&tree, "@@//ext:macro", "sky130A")
        .expect_err("external GDS projection on mismatched PDK must fail");
    assert!(
        matches!(err, InterfaceError::IdentityMismatch(_))
            && err.to_string().contains("gf180mcuD")
            && err.to_string().contains("sky130A"),
        "unexpected error: {err}"
    );
    assert_eq!(id.pdk, "gf180mcuD");
    assert_eq!(id.top_cell, "ext_macro");
    assert_eq!(id.cell_fingerprint, top_cell_fingerprint(&tree).unwrap());
    let ext_id = id.external_gds.as_option().unwrap();
    assert_eq!(ext_id.gds_cell, "ext_macro");
    assert_eq!(ext_id.gds_digest, sha256_hex(&raw_gds));

    // Preserves outline and all 3 declared pins across both nets and layers.
    let outline = iface.outline.as_option().unwrap();
    assert_eq!(
        (outline.x0, outline.y0, outline.x1, outline.y1),
        (0, 0, 1000, 1000)
    );
    assert_eq!(iface.ports.len(), 2);
    assert_eq!(iface.ports[0].name, "vdd");
    assert!(!iface.ports[0].single_unnamed_site);
    assert_eq!(iface.ports[0].sites.len(), 2);
    assert_eq!(iface.ports[0].sites[0].layer, "m3");
    assert_eq!(iface.ports[0].sites[1].layer, "m2");
    assert_eq!(iface.ports[1].name, "out");
    assert!(iface.ports[1].single_unnamed_site);
    assert_eq!(iface.ports[1].sites.len(), 1);
    assert_eq!(iface.ports[1].sites[0].layer, "m2");

    // Report is unchecked and failed, and binds candidate_digest.
    assert!(!report.checked);
    assert!(!report.passed);
    assert_eq!(report.candidate_digest, interface_digest(&iface));

    // BOTH validate_child_interface AND validate_for_publication refuse it!
    let expected = expected_identity_of(&iface).unwrap();
    let pdk_digest = sha256_hex(b"pdk-rules-v1");
    assert!(matches!(
        validate_child_interface(&iface, &tree, &expected, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));
    assert!(matches!(
        validate_for_publication(&iface, &report, &tree, &pdk_digest, Some(&expected)),
        Err(InterfaceError::UncheckedInterface { .. })
    ));

    // Tampering `identity.unchecked = false` on an ExternalGds projection (with a
    // matching recomputed expectation) MUST STILL be rejected by BOTH
    // validate_child_interface and validate_for_publication!
    let mut tampered = iface.clone();
    tampered.identity.as_option_mut().unwrap().unchecked = false;
    tampered.identity.as_option_mut().unwrap().pdk_rules_digest = pdk_digest.clone();
    let tampered_expected = expected_identity_of(&tampered).unwrap();
    assert!(matches!(
        validate_child_interface(&tampered, &tree, &tampered_expected, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));

    // Even stripping identity.external_gds while keeping the ExternalGds tree is refused!
    let mut stripped_ext = tampered.clone();
    stripped_ext.identity.as_option_mut().unwrap().external_gds = MessageField::none();
    let stripped_expected = expected_identity_of(&stripped_ext).unwrap();
    assert!(matches!(
        validate_child_interface(&stripped_ext, &tree, &stripped_expected, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));

    // And attaching identity.external_gds to a Geometry tree with unchecked=false is refused!
    let geom_tree = make_drawn_tree("ext_macro", "gf180mcuD", 500);
    let mut geom_with_ext_id = make_checked_interface(&geom_tree, "@@//ext:macro");
    geom_with_ext_id
        .identity
        .as_option_mut()
        .unwrap()
        .external_gds = MessageField::some(ExternalGdsIdentity {
        gds_cell: "ext_macro".to_string(),
        gds_digest: sha256_hex(&raw_gds),
        ..Default::default()
    });
    let geom_ext_expected = expected_identity_of(&geom_with_ext_id).unwrap();
    assert!(matches!(
        validate_child_interface(&geom_with_ext_id, &geom_tree, &geom_ext_expected, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));
}

#[test]
fn validate_for_publication_enforces_checked_gate_candidate_digest_and_pdk_rules() {
    let tree = make_drawn_tree("inv_pub", "gf180mcuD", 500);
    let iface = make_checked_interface(&tree, "@@//blocks/inv:inv");
    let pdk_digest = iface.identity.as_option().unwrap().pdk_rules_digest.clone();
    let expected = expected_identity_of(&iface).unwrap();

    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: iface.identity.clone(),
        passed: true,
        checked: true,
        candidate_digest: interface_digest(&iface),
        summary: "ok".to_string(),
        ..Default::default()
    };

    // Valid checked candidate + matching report publishes cleanly.
    let published = validate_for_publication(&iface, &report, &tree, &pdk_digest, Some(&expected))
        .expect("valid publication");
    assert_eq!(interface_digest(&published), interface_digest(&iface));

    // Mutating ANY field (e.g. can_leave_open) after emission breaks candidate_digest!
    let mut mutated = iface.clone();
    mutated.ports[0].can_leave_open = !mutated.ports[0].can_leave_open;
    assert!(matches!(
        validate_for_publication(&mutated, &report, &tree, &pdk_digest, None),
        Err(InterfaceError::ReportRejected(_))
    ));

    // Contradictory report (passed=true while an entry is VIOLATED or UNCHECKED) is rejected.
    let mut contradictory = report.clone();
    contradictory.entries.push(InterfaceCheckEntry {
        key: "boundary:outline".to_string(),
        kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_DECLARATION),
        status: EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        ..Default::default()
    });
    assert!(matches!(
        validate_for_publication(&iface, &contradictory, &tree, &pdk_digest, None),
        Err(InterfaceError::ReportRejected(_))
    ));

    // Missing candidate_digest is rejected.
    let mut no_digest_report = report.clone();
    no_digest_report.candidate_digest.clear();
    assert!(matches!(
        validate_for_publication(&iface, &no_digest_report, &tree, &pdk_digest, None),
        Err(InterfaceError::ReportRejected(_))
    ));

    // Mismatched PDK rules digest for the same PDK name is rejected.
    let other_pdk_digest = sha256_hex(b"other-gf180mcuD-rules");
    assert!(matches!(
        validate_for_publication(&iface, &report, &tree, &other_pdk_digest, None),
        Err(InterfaceError::IdentityMismatch(_))
    ));

    // Legacy unchecked report (checked=false, passed=false, unchecked=true) is unconditionally refused!
    let mut legacy_cand = iface.clone();
    legacy_cand.identity.as_option_mut().unwrap().unchecked = true;
    let legacy_report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: legacy_cand.identity.clone(),
        passed: false,
        checked: false,
        candidate_digest: interface_digest(&legacy_cand),
        summary: "legacy".to_string(),
        ..Default::default()
    };
    assert!(matches!(
        validate_for_publication(&legacy_cand, &legacy_report, &tree, &pdk_digest, None),
        Err(InterfaceError::UncheckedInterface { .. })
    ));

    // Failed checked report (checked=true, passed=false) is refused.
    let mut failed_report = report.clone();
    failed_report.passed = false;
    assert!(matches!(
        validate_for_publication(&iface, &failed_report, &tree, &pdk_digest, None),
        Err(InterfaceError::ReportRejected(_))
    ));
}

#[test]
fn placed_child_instances_recurses_only_through_subcells_and_handles_external_gds() {
    use cell_rust_proto::ledare::Placement;

    // 1. ExternalGds top cell does not panic and reports zero placed instances.
    let ext_top_lib = Library {
        top: "ext_top".to_string(),
        pdk: "sky130A".to_string(),
        cells: vec![Cell {
            name: "ext_top".to_string(),
            body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                gds: b"EXT".to_vec(),
                cell: "ext_top".to_string(),
                pins: vec![Pin {
                    net: "y".to_string(),
                    layer: "m1".to_string(),
                    rect: proto_rect_of(0, 0, 100, 100),
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let ext_top_tree = Tree::read(ext_top_lib.encode_to_vec()).unwrap();
    let ext_prints = tree_fingerprints(&ext_top_tree).unwrap();
    let ext_scan = placed_child_instances(&ext_top_tree, &ext_prints);
    assert!(ext_scan.instances.is_empty());
    assert!(ext_scan.duplicates.is_empty());

    // 2. Parent places:
    //    - `X1` -> `leaf` (which itself places grandchild `XG` -> `grandchild`),
    //    - `XE` -> `ext_child` (`ExternalGds`),
    //    - `S1` -> `sub_a` (`subcell = true`, placing `X2` -> `leaf`).
    // Grandchild `XG` must NOT appear in parent's direct placed instances, while
    // `X1`, `X2`, and `XE` must appear with their subtree fingerprints.
    let hier_lib = Library {
        top: "parent".to_string(),
        pdk: "sky130A".to_string(),
        cells: vec![
            Cell {
                name: "grandchild".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![Shape {
                        layer: "m1".to_string(),
                        net: "y".to_string(),
                        rect: proto_rect_of(0, 0, 50, 50),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "leaf".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    shapes: vec![Shape {
                        layer: "m1".to_string(),
                        net: "y".to_string(),
                        rect: proto_rect_of(0, 0, 100, 100),
                        ..Default::default()
                    }],
                    placements: vec![Placement {
                        name: "XG".to_string(),
                        cell: "grandchild".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "ext_child".to_string(),
                body: Some(cell::Body::ExternalGds(Box::new(ExternalGds {
                    gds: b"EXT_CHILD".to_vec(),
                    cell: "ext_child".to_string(),
                    pins: vec![Pin {
                        net: "y".to_string(),
                        layer: "m1".to_string(),
                        rect: proto_rect_of(0, 0, 100, 100),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "sub_a".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    subcell: true,
                    placements: vec![Placement {
                        name: "X2".to_string(),
                        cell: "leaf".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "parent".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![
                        Placement {
                            name: "X1".to_string(),
                            cell: "leaf".to_string(),
                            ..Default::default()
                        },
                        Placement {
                            name: "XE".to_string(),
                            cell: "ext_child".to_string(),
                            x: 1000,
                            ..Default::default()
                        },
                        Placement {
                            name: "S1".to_string(),
                            cell: "sub_a".to_string(),
                            x: 2000,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let hier_tree = Tree::read(hier_lib.encode_to_vec()).unwrap();
    let prints = tree_fingerprints(&hier_tree).unwrap();
    let scan = placed_child_instances(&hier_tree, &prints);
    assert!(scan.duplicates.is_empty());
    let keys: Vec<&str> = scan.instances.keys().map(String::as_str).collect();
    assert_eq!(keys, vec!["X1", "X2", "XE"]);
    assert_eq!(scan.instances["X1"].cell_name, "leaf");
    assert_eq!(scan.instances["X2"].cell_name, "leaf");
    assert_eq!(
        scan.instances["X1"].cell_fingerprint,
        scan.instances["X2"].cell_fingerprint
    );
    assert_eq!(scan.instances["XE"].cell_name, "ext_child");
    assert!(!scan.instances["XE"].cell_fingerprint.is_empty());
}

#[test]
fn validate_pdk_descriptor_checks_name_and_returns_canonical_digest() {
    let gf = Pdk {
        name: "gf180mcuD".to_string(),
        grid_nm: 5,
        ..Default::default()
    };
    let gf_bytes = gf.encode_to_vec();
    let digest = validate_pdk_descriptor(&gf_bytes, "gf180mcuD").expect("valid PDK descriptor");
    assert_eq!(digest, sha256_hex(&gf_bytes));

    // Mismatched PDK name (e.g. SKY130 descriptor presented as GF180) is rejected.
    let sky = Pdk {
        name: "sky130A".to_string(),
        grid_nm: 5,
        ..Default::default()
    };
    let err = validate_pdk_descriptor(&sky.encode_to_vec(), "gf180mcuD").unwrap_err();
    assert!(matches!(err, InterfaceError::IdentityMismatch(_)), "{err}");

    // Empty expected PDK name is rejected.
    assert!(matches!(
        validate_pdk_descriptor(&gf_bytes, ""),
        Err(InterfaceError::Malformed(_))
    ));

    // Undecodable descriptor bytes are rejected.
    assert!(matches!(
        validate_pdk_descriptor(&[0xff, 0xff, 0xff], "gf180mcuD"),
        Err(InterfaceError::Malformed(_))
    ));
}

#[test]
fn validate_structure_enforces_multi_site_connection_policy_coverage_and_non_redundancy() {
    use physical_interface_rust_proto::ledare::WholeForwardRequirement;

    let tree = make_drawn_tree("multi_site", "gf180mcuD", 500);
    let bounds = bbox(&tree).expect("bbox");
    let reg = Region::from_rects([bounds]).expect("region").to_proto();

    let make_site = |key: &str, optional_site: bool| {
        let (x0, x1) = match key {
            "" | "sole" | "a" | "active" => (0, 100),
            "b" | "opt" | "extra" => (100, 200),
            "c" => (200, 300),
            _ => (300, 400),
        };
        let slice = Region::from_rects([Rect::new(x0, bounds.y0, x1, bounds.y1)])
            .expect("site slice")
            .to_proto();
        Site {
            key: key.to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(slice),
            optional_site,
            ..Default::default()
        }
    };
    let make_connect = |form: ConnectForm, keys: &[&str]| Requirement {
        port: "y".to_string(),
        origin: MessageField::some(RequirementOrigin {
            source: Some(requirement_origin::Source::Own(Box::default())),
            ..Default::default()
        }),
        kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
            form: EnumValue::from(form),
            site_keys: keys.iter().map(|s| (*s).to_string()).collect(),
            ..Default::default()
        }))),
        ..Default::default()
    };
    let base_with_sites = |sites: Vec<Site>, requirements: Vec<Requirement>, unchecked: bool| {
        let mut iface = make_checked_interface(&tree, "@@//blocks/m:m");
        iface.identity.as_option_mut().unwrap().unchecked = unchecked;
        iface.guarantees.clear();
        iface.ports = vec![InterfacePort {
            name: "y".to_string(),
            group: "sig".to_string(),
            single_unnamed_site: sites.len() == 1 && sites[0].key.is_empty(),
            sites,
            ..Default::default()
        }];
        iface.requirements = requirements;
        iface
    };

    // 1. Single-site port with zero requirements passes (defaults to single connection).
    let single_no_req = base_with_sites(vec![make_site("sole", false)], vec![], false);
    validate_structure(&single_no_req).expect("single-site port without requirements");
    let single_unnamed_no_req = base_with_sites(vec![make_site("", false)], vec![], false);
    validate_structure(&single_unnamed_no_req).expect("single unnamed site without requirements");

    // 2. Single-site port with explicit all_of [sole] passes.
    let single_all_of = base_with_sites(
        vec![make_site("sole", false)],
        vec![make_connect(ConnectForm::CONNECT_FORM_ALL_OF, &["sole"])],
        false,
    );
    validate_structure(&single_all_of).expect("single-site port with all_of [sole]");

    // 3. Multi-site port with zero requirements fails when checked.
    let multi_no_req = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![],
        false,
    );
    let err = validate_structure(&multi_no_req).unwrap_err();
    assert!(matches!(err, InterfaceError::Malformed(_)), "{err}");

    // 4. Unchecked projection with multi-site port and zero requirements still passes.
    let multi_unchecked = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![],
        true,
    );
    validate_structure(&multi_unchecked).expect("unchecked multi-site port without requirements");

    // 5. Multi-site port leaving an active site uncovered fails.
    let uncovered = base_with_sites(
        vec![
            make_site("a", false),
            make_site("b", false),
            make_site("c", false),
        ],
        vec![make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b"])],
        false,
    );
    let err = validate_structure(&uncovered).unwrap_err();
    assert!(
        err.to_string().contains("uncovered") && err.to_string().contains("c"),
        "{err}"
    );

    // 6. Marking all sites optional fails (single-site and multi-site).
    let all_opt_single = base_with_sites(vec![make_site("a", true)], vec![], false);
    assert!(matches!(
        validate_structure(&all_opt_single),
        Err(InterfaceError::Malformed(_))
    ));
    let all_opt_multi = base_with_sites(
        vec![make_site("a", true), make_site("b", true)],
        vec![],
        false,
    );
    assert!(matches!(
        validate_structure(&all_opt_multi),
        Err(InterfaceError::Malformed(_))
    ));

    // 7. Naming an optional site in a ConnectRequirement fails.
    let req_opt = base_with_sites(
        vec![make_site("a", false), make_site("opt", true)],
        vec![make_connect(
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "opt"],
        )],
        false,
    );
    let err = validate_structure(&req_opt).unwrap_err();
    assert!(err.to_string().contains("optional site"), "{err}");

    // 8. Multi-site port with 1 active + 1 optional site covered by all_of [active] passes.
    let one_active_one_opt = base_with_sites(
        vec![make_site("active", false), make_site("extra", true)],
        vec![make_connect(ConnectForm::CONNECT_FORM_ALL_OF, &["active"])],
        false,
    );
    validate_structure(&one_active_one_opt).expect("1 active + 1 optional covered by all_of");

    // 9. Duplicate site key inside one ConnectRequirement fails.
    let dup_key = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![make_connect(
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b", "a"],
        )],
        false,
    );
    let err = validate_structure(&dup_key).unwrap_err();
    assert!(err.to_string().contains("duplicate site"), "{err}");

    // 10. Redundant choices fail:
    //     - all_of [a, b] + any_of [a, b]
    let red_all_any = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![
            make_connect(ConnectForm::CONNECT_FORM_ALL_OF, &["a", "b"]),
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b"]),
        ],
        false,
    );
    assert!(matches!(
        validate_structure(&red_all_any),
        Err(InterfaceError::Malformed(_))
    ));
    //     - any_of [a, b] + any_of [a, b, c]
    let red_superset = base_with_sites(
        vec![
            make_site("a", false),
            make_site("b", false),
            make_site("c", false),
        ],
        vec![
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b"]),
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b", "c"]),
        ],
        false,
    );
    assert!(matches!(
        validate_structure(&red_superset),
        Err(InterfaceError::Malformed(_))
    ));
    //     - duplicate any_of [a, b]
    let red_dup_any = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b"]),
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["b", "a"]),
        ],
        false,
    );
    assert!(matches!(
        validate_structure(&red_dup_any),
        Err(InterfaceError::Malformed(_))
    ));

    // 11. Overlapping non-redundant choices (any_of [a, b] + any_of [b, c]) pass!
    let overlap_ok = base_with_sites(
        vec![
            make_site("a", false),
            make_site("b", false),
            make_site("c", false),
        ],
        vec![
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["a", "b"]),
            make_connect(ConnectForm::CONNECT_FORM_ANY_OF, &["b", "c"]),
        ],
        false,
    );
    validate_structure(&overlap_ok).expect("overlapping non-redundant any_of choices");

    // 12. WholeForward on a multi-site port passes when direct SiteOrigins and
    //     site_keys declaration order match, and rejects missing origins,
    //     reordered site_keys, duplicate keys, and mixing with Connect.
    let mut wf_a = make_site("a", false);
    wf_a.origins.push(SiteOrigin {
        instance: "X1".to_string(),
        port: "y".to_string(),
        site_key: "a".to_string(),
        ..Default::default()
    });
    let mut wf_b = make_site("b", false);
    wf_b.origins.push(SiteOrigin {
        instance: "X1".to_string(),
        port: "y".to_string(),
        site_key: "b".to_string(),
        ..Default::default()
    });
    let wf_ok = base_with_sites(
        vec![wf_a.clone(), wf_b.clone()],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["a".to_string(), "b".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    validate_structure(&wf_ok).expect("whole_forward on multi-site port");

    let wf_missing_origin = base_with_sites(
        vec![make_site("a", false), wf_b.clone()],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["a".to_string(), "b".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    let err = validate_structure(&wf_missing_origin)
        .expect_err("whole_forward site omitting SiteOrigin must be rejected");
    assert!(err.to_string().contains("SiteOrigin"), "{err}");

    let wf_reordered_keys = base_with_sites(
        vec![wf_a.clone(), wf_b.clone()],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["b".to_string(), "a".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    let err = validate_structure(&wf_reordered_keys)
        .expect_err("whole_forward site_keys out of port declaration order must be rejected");
    assert!(err.to_string().contains("declaration order"), "{err}");

    let wf_dup = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["a".to_string(), "a".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    assert!(matches!(
        validate_structure(&wf_dup),
        Err(InterfaceError::Malformed(_))
    ));

    let wf_mixed = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![
            Requirement {
                port: "y".to_string(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X1".to_string(),
                        child_port: "y".to_string(),
                        site_keys: vec!["a".to_string(), "b".to_string()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            make_connect(ConnectForm::CONNECT_FORM_ALL_OF, &["a", "b"]),
        ],
        false,
    );
    assert!(matches!(
        validate_structure(&wf_mixed),
        Err(InterfaceError::Malformed(_))
    ));

    // 13. WholeForward must be non-empty, cover ALL sites of the port, and appear at most once per port.
    let wf_empty_keys = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec![],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    let err = validate_structure(&wf_empty_keys).unwrap_err();
    assert!(err.to_string().contains("no site_keys"), "{err}");

    let wf_partial = base_with_sites(
        vec![make_site("a", false), make_site("b", false)],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["a".to_string()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    let err = validate_structure(&wf_partial).unwrap_err();
    assert!(
        err.to_string().contains("does not cover all sites") && err.to_string().contains("b"),
        "{err}"
    );

    let wf_duplicate = base_with_sites(
        vec![wf_a, wf_b],
        vec![
            Requirement {
                port: "y".to_string(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X1".to_string(),
                        child_port: "y".to_string(),
                        site_keys: vec!["a".to_string(), "b".to_string()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Requirement {
                port: "y".to_string(),
                kind: Some(requirement::Kind::WholeForward(Box::new(
                    WholeForwardRequirement {
                        instance: "X2".to_string(),
                        child_port: "y".to_string(),
                        site_keys: vec!["a".to_string(), "b".to_string()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
        ],
        false,
    );
    let err = validate_structure(&wf_duplicate).unwrap_err();
    assert!(err.to_string().contains("duplicate whole_forward"), "{err}");

    // Single-unnamed-site port accepts WholeForward with [""] and direct SiteOrigin, and rejects empty site_keys.
    let mut wf_unnamed_site = make_site("", false);
    wf_unnamed_site.origins.push(SiteOrigin {
        instance: "X1".to_string(),
        port: "y".to_string(),
        site_key: String::new(),
        ..Default::default()
    });
    let wf_single_unnamed_ok = base_with_sites(
        vec![wf_unnamed_site],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec![String::new()],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    validate_structure(&wf_single_unnamed_ok)
        .expect("single unnamed site whole_forward with [\"\"]");

    let wf_single_unnamed_empty = base_with_sites(
        vec![make_site("", false)],
        vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec![],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        false,
    );
    assert!(matches!(
        validate_structure(&wf_single_unnamed_empty),
        Err(InterfaceError::Malformed(_))
    ));

    // 14. Checked ports must export at least one physical site even when can_leave_open is true.
    let mut empty_open_checked = base_with_sites(vec![], vec![], false);
    empty_open_checked.ports[0].can_leave_open = true;
    let err = validate_structure(&empty_open_checked).unwrap_err();
    assert!(
        err.to_string()
            .contains("must export at least one physical site"),
        "{err}"
    );

    // Unchecked projections still allow zero-site ports.
    let mut empty_open_unchecked = base_with_sites(vec![], vec![], true);
    empty_open_unchecked.ports[0].can_leave_open = true;
    validate_structure(&empty_open_unchecked).expect("unchecked zero-site port still allowed");

    // 15. Designated mating end that does not reach cell outline is rejected structurally.
    let mut non_reaching = base_with_sites(
        vec![Site {
            key: "left".to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(
                Region::from_rects([Rect::new(200, 0, 400, 200)])
                    .unwrap()
                    .to_proto(),
            ),
            designated: MessageField::some(DesignatedConductor {
                orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                x0: 200,
                y0: 0,
                x1: 400,
                y1: 200,
                mating_ends: vec![MatingEnd {
                    side: EnumValue::from(port::Edge::LEFT),
                    continuable: false,
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        }],
        vec![],
        false,
    );
    let err = validate_structure(&non_reaching).unwrap_err();
    assert!(
        err.to_string().contains("does not reach cell outline"),
        "{err}"
    );

    // 16. SiteOrigin missing instance or port is rejected structurally.
    non_reaching.ports[0].sites[0].designated = MessageField::none();
    non_reaching.ports[0].sites[0].origins.push(
        physical_interface_rust_proto::ledare::SiteOrigin {
            instance: String::new(),
            port: "y".to_string(),
            site_key: String::new(),
            ..Default::default()
        },
    );
    assert!(matches!(
        validate_structure(&non_reaching),
        Err(InterfaceError::Malformed(_))
    ));

    // 17. Unknown straight_orientation enum, contradictory straight_orientation vs
    // designated orientation, and straight_orientation on a non-rectangular region
    // are all rejected structurally.
    let mut bad_enum_orient = make_checked_interface(&tree, "@@//pkg:cell");
    bad_enum_orient.ports[0].sites[0].straight_orientation = EnumValue::from(78);
    let err = validate_structure(&bad_enum_orient).unwrap_err();
    assert!(
        err.to_string().contains("unknown straight_orientation"),
        "{err}"
    );

    let mut contradictory_orient = make_checked_interface(&tree, "@@//pkg:cell");
    contradictory_orient.ports[0].sites[0].straight_orientation =
        EnumValue::from(Axis::AXIS_HORIZONTAL);
    let err = validate_structure(&contradictory_orient).unwrap_err();
    assert!(
        err.to_string().contains("contradicts designated conductor"),
        "{err}"
    );

    let l_region = Region::from_rects([Rect::new(0, 0, 200, 100), Rect::new(0, 0, 100, 300)])
        .unwrap()
        .to_proto();
    let mut non_rect_straight = base_with_sites(
        vec![Site {
            key: "l_shape".to_string(),
            layer: "m1".to_string(),
            region: MessageField::some(l_region),
            straight_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
            ..Default::default()
        }],
        vec![],
        false,
    );
    let err = validate_structure(&non_rect_straight).unwrap_err();
    assert!(err.to_string().contains("non-rectangular region"), "{err}");
    non_rect_straight.ports[0].sites[0].straight_orientation =
        EnumValue::from(Axis::AXIS_UNSPECIFIED);
    validate_structure(&non_rect_straight).expect("unspecified orientation on L-shape allowed");

    // 18. Duplicate explicit MatingOffer guarantees on the same (port, site_key, side) are rejected.
    let mut dup_mating = make_checked_interface(&tree, "@@//pkg:cell");
    let cloned_offer = dup_mating.guarantees[2].clone();
    dup_mating.guarantees.push(cloned_offer);
    let err = validate_structure(&dup_mating).unwrap_err();
    assert!(
        err.to_string().contains("duplicate mating offer guarantee"),
        "{err}"
    );

    // 19. WholeForward rejects contradictory requirement origin and contradictory site origin.
    let mut wf_bad_req_origin = wf_single_unnamed_ok.clone();
    wf_bad_req_origin.requirements[0].origin = MessageField::some(RequirementOrigin {
        source: Some(requirement_origin::Source::Child(Box::new(
            physical_interface_rust_proto::ledare::ChildRequirementOrigin {
                instance: "X1".to_string(),
                child_port: "s".to_string(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    let err = validate_structure(&wf_bad_req_origin).unwrap_err();
    assert!(err.to_string().contains("origin names `X1.s`"), "{err}");

    let mut wf_bad_site_origin = wf_single_unnamed_ok.clone();
    wf_bad_site_origin.ports[0].sites[0].origins =
        vec![physical_interface_rust_proto::ledare::SiteOrigin {
            instance: "X1".to_string(),
            port: "s".to_string(),
            site_key: String::new(),
            ..Default::default()
        }];
    let err = validate_structure(&wf_bad_site_origin).unwrap_err();
    assert!(
        err.to_string().contains("contradictory origin `X1.s`"),
        "{err}"
    );

    // 20. Overlapping same-layer site interiors, disconnected site regions, and
    //     non-maximal (truncated) designated strips are rejected structurally.
    let overlapping = base_with_sites(
        vec![
            Site {
                key: "alpha".to_string(),
                layer: "m1".to_string(),
                region: MessageField::some(reg.clone()),
                ..Default::default()
            },
            Site {
                key: "beta".to_string(),
                layer: "m1".to_string(),
                region: MessageField::some(reg.clone()),
                ..Default::default()
            },
        ],
        vec![make_connect(
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["alpha", "beta"],
        )],
        false,
    );
    let err = validate_structure(&overlapping).unwrap_err();
    assert!(err.to_string().contains("intersecting interiors"), "{err}");

    let disconnected_reg =
        Region::from_rects([Rect::new(0, 0, 100, 150), Rect::new(0, 250, 100, 500)])
            .unwrap()
            .to_proto();
    let disconnected = base_with_sites(
        vec![Site {
            key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(disconnected_reg),
            ..Default::default()
        }],
        vec![],
        false,
    );
    let err = validate_structure(&disconnected).unwrap_err();
    assert!(err.to_string().contains("disconnected"), "{err}");

    let mut truncated_des = make_checked_interface(&tree, "@@//pkg:cell");
    truncated_des.ports[0].sites[0].designated = MessageField::some(DesignatedConductor {
        orientation: EnumValue::from(Axis::AXIS_VERTICAL),
        x0: bounds.x0,
        y0: bounds.y1 - 70,
        x1: bounds.x1,
        y1: bounds.y1,
        mating_ends: vec![MatingEnd {
            side: EnumValue::from(port::Edge::TOP),
            continuable: true,
            ..Default::default()
        }],
        ..Default::default()
    });
    let err = validate_structure(&truncated_des).unwrap_err();
    assert!(
        err.to_string()
            .contains("not the maximal continuous full-width strip"),
        "{err}"
    );
}

#[test]
fn region_connectedness_interior_disjointness_and_maximal_strip() {
    // Connected L-shape and U-shape vs disconnected intervals and corner-touching squares.
    let l_shape =
        Region::from_rects([Rect::new(0, 0, 200, 100), Rect::new(0, 0, 100, 300)]).unwrap();
    assert!(l_shape.is_connected());
    let u_shape = Region::from_rects([
        Rect::new(0, 0, 100, 300),
        Rect::new(100, 0, 200, 100),
        Rect::new(200, 0, 300, 300),
    ])
    .unwrap();
    assert!(u_shape.is_connected());
    let split_y =
        Region::from_rects([Rect::new(0, 0, 100, 100), Rect::new(0, 200, 100, 300)]).unwrap();
    assert!(!split_y.is_connected());
    let corner_touch =
        Region::from_rects([Rect::new(0, 0, 100, 100), Rect::new(100, 100, 200, 200)]).unwrap();
    assert!(!corner_touch.is_connected());
    assert!(!Region::empty().is_connected());

    // Edge-touching rectangles have disjoint interiors; overlapping ones intersect.
    let left = Region::from_rects([Rect::new(0, 0, 100, 200)]).unwrap();
    let right = Region::from_rects([Rect::new(100, 0, 200, 200)]).unwrap();
    let overlap = Region::from_rects([Rect::new(50, 0, 150, 200)]).unwrap();
    assert!(!left.overlaps_interior(&right));
    assert!(left.overlaps_interior(&overlap));

    // Maximal strip: extends along axis through wider pads and stops at notches.
    assert_eq!(
        l_shape.maximal_strip(Axis::AXIS_VERTICAL, &Rect::new(0, 200, 100, 300)),
        Some(Rect::new(0, 0, 100, 300))
    );
    assert_eq!(
        l_shape.maximal_strip(Axis::AXIS_HORIZONTAL, &Rect::new(100, 0, 200, 100)),
        Some(Rect::new(0, 0, 200, 100))
    );
    // Notch at [50, 100] x [0, 100] limits vertical [0, 100] strip to y=[100, 300].
    let notched =
        Region::from_rects([Rect::new(0, 0, 50, 300), Rect::new(50, 100, 100, 300)]).unwrap();
    assert_eq!(
        notched.maximal_strip(Axis::AXIS_VERTICAL, &Rect::new(0, 100, 100, 300)),
        Some(Rect::new(0, 100, 100, 300))
    );
    assert_eq!(
        notched.maximal_strip(Axis::AXIS_VERTICAL, &Rect::new(0, 200, 100, 300)),
        Some(Rect::new(0, 100, 100, 300))
    );
}

#[test]
fn region_contains_region_covers_l_shape_and_detects_missing_corner() {
    let l_shape =
        Region::from_rects([Rect::new(0, 0, 200, 100), Rect::new(0, 0, 100, 300)]).unwrap();
    let sub_rect = Region::from_rects([Rect::new(0, 0, 100, 250)]).unwrap();
    let full_box = Region::from_rects([Rect::new(0, 0, 200, 300)]).unwrap();
    assert!(l_shape.contains_region(&l_shape));
    assert!(l_shape.contains_region(&sub_rect));
    assert!(l_shape.contains_region(&Region::empty()));
    assert!(!l_shape.contains_region(&full_box));
    assert!(full_box.contains_region(&l_shape));
}

#[test]
fn validate_structure_rejects_cross_port_same_layer_overlapping_sites() {
    let tree = make_drawn_tree("leaf", "gf180mcuD", 400);
    let mut iface = make_checked_interface(&tree, "@@//blocks/leaf:leaf");
    let shared_region = iface.ports[0].sites[0].region.clone();
    iface.ports.push(InterfacePort {
        name: "g".to_string(),
        group: "sig".to_string(),
        can_leave_open: false,
        single_unnamed_site: true,
        sites: vec![Site {
            key: String::new(),
            layer: "m1".to_string(),
            region: shared_region,
            ..Default::default()
        }],
        ..Default::default()
    });
    iface.port_groups[0].ports.push("g".to_string());
    let err = validate_structure(&iface)
        .expect_err("sites on different ports overlapping on the same layer must be rejected");
    assert!(
        err.to_string().contains("intersecting interiors"),
        "unexpected error: {err}"
    );
}

#[test]
fn validate_drawing_bindings_accepts_consistent_bindings_and_rejects_mismatches() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Placement, Shape};
    use physical_interface_rust_proto::ledare::{
        FinishingProvenance, ForwardedCopy, LayerOwnership, PlacedInstanceBinding, RunContribution,
        SiteBacking, SitePoint, SourceHandle, SourceLocation, TerminalPiece,
    };

    let child_cell = Cell {
        name: "leaf_child".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![Shape {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 200, 200))),
                ..Default::default()
            }],
            pins: vec![Pin {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 200, 200))),
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let top_cell = Cell {
        name: "top_block".to_string(),
        body: Some(cell::Body::Geometry(Box::new(Geometry {
            shapes: vec![
                // 0: wire
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 1: overlapping contribution at identical coordinates
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 2: via cut
                Shape {
                    layer: "via1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                    scope: String::new(),
                    ..Default::default()
                },
                // 3: device terminal
                Shape {
                    layer: "diff".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
                    scope: "sub".to_string(),
                    ..Default::default()
                },
                // 4: finishing relaxed strip
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
                    relaxed_strip: true,
                    scope: String::new(),
                    ..Default::default()
                },
                // 5: forwarded copy shape
                Shape {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                    scope: "X1".to_string(),
                    ..Default::default()
                },
            ],
            pins: vec![
                Pin {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                    scope: String::new(),
                    ..Default::default()
                },
                Pin {
                    layer: "m1".to_string(),
                    net: "a".to_string(),
                    rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                    scope: "X1".to_string(),
                    ..Default::default()
                },
            ],
            placements: vec![Placement {
                name: "X1".to_string(),
                cell: "leaf_child".to_string(),
                x: 1000,
                y: 0,
                rotation: 90,
                mirror: true,
                ..Default::default()
            }],
            ..Default::default()
        }))),
        ..Default::default()
    };
    let lib = Library {
        top: "top_block".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![child_cell, top_cell],
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).unwrap();

    let valid = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "top_block".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        source_handles: vec![SourceHandle {
            handle: "wire_a".to_string(),
            kind: "wire".to_string(),
            scope: String::new(),
            location: MessageField::some(SourceLocation {
                file: "top.stk".to_string(),
                line: 3,
                column: 1,
                end_line: 3,
                end_column: 12,
                ..Default::default()
            }),
            along_handle: "t0".to_string(),
            orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
            ..Default::default()
        }],
        run_contributions: vec![
            RunContribution {
                contribution_id: "c0".to_string(),
                run_id: "r0".to_string(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 0,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c1".to_string(),
                run_id: "r0".to_string(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 1,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_PAD),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c2".to_string(),
                run_id: String::new(),
                scope: String::new(),
                layer: "via1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                shape_index: 2,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_VIA_CUT),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c3".to_string(),
                run_id: String::new(),
                scope: "sub".to_string(),
                layer: "diff".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
                shape_index: 3,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_TERMINAL),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c4".to_string(),
                run_id: String::new(),
                scope: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
                shape_index: 4,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_RELAXED_STRIP),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c5".to_string(),
                run_id: String::new(),
                scope: "X1".to_string(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
                shape_index: 5,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_FORWARDED_COPY),
                ..Default::default()
            },
        ],
        instances: vec![PlacedInstanceBinding {
            instance: "X1".to_string(),
            scope: String::new(),
            child_field: "leaf".to_string(),
            child_target_label: "@@//pkg:leaf".to_string(),
            child_top_cell: "leaf_child".to_string(),
            child_interface_digest: String::new(),
            x: 1000,
            y: 0,
            rotation: 90,
            mirror: true,
            ..Default::default()
        }],
        terminal_pieces: vec![TerminalPiece {
            piece_id: "sub/t0".to_string(),
            scope: "sub".to_string(),
            owner: "nmos".to_string(),
            terminal: "diff".to_string(),
            layer: "diff".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
            shape_index: 3,
            endpoints: vec!["M1.d".to_string()],
            ..Default::default()
        }],
        layer_ownership: vec![
            LayerOwnership {
                layer: "m1".to_string(),
                net: "a".to_string(),
                owner_id: "v0".to_string(),
                via_name: "v0".to_string(),
                scope: String::new(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 400, 200))),
                shape_index: 1,
                is_via_cut: false,
                is_via_pad: true,
                ..Default::default()
            },
            LayerOwnership {
                layer: "via1".to_string(),
                net: "a".to_string(),
                owner_id: "v0".to_string(),
                via_name: "v0".to_string(),
                scope: String::new(),
                rect: MessageField::some(proto_rect(Rect::new(50, 50, 150, 150))),
                shape_index: 2,
                is_via_cut: true,
                is_via_pad: false,
                ..Default::default()
            },
        ],
        forwarded_copies: vec![ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: String::new(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 200))),
            pin_index: 1,
            ..Default::default()
        }],
        finishing_provenance: vec![FinishingProvenance {
            kind: EnumValue::from(FinishingKind::FINISHING_RELAXED_STRIP),
            scope: String::new(),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 200, 400, 260))),
            shape_index: 4,
            owner_id: "t_a".to_string(),
            reason: "relaxed_line_width".to_string(),
            origin_shape_index: Some(0),
            origin_contribution_id: "c0".to_string(),
            ..Default::default()
        }],
        site_backings: vec![SiteBacking {
            port: "a".to_string(),
            site_key: String::new(),
            pin_indices: vec![0, 1],
            pin_shape_ordinals: vec![0, 1],
            shape_indices: vec![0, 1, 5],
            contribution_ids: vec!["c0".to_string(), "c1".to_string(), "c5".to_string()],
            representative_points: vec![SitePoint {
                layer: "m1".to_string(),
                x_nm: 200,
                y_nm: 100,
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    validate_drawing_bindings(&valid, &tree).expect("valid DrawingBindings must pass");

    // Negative cases:
    // 1. Out-of-bounds shape_index
    let mut bad = valid.clone();
    bad.run_contributions[0].shape_index = 99;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("out of bounds"), "{err}");

    // 2. Rect mismatch on shape_index
    let mut bad = valid.clone();
    bad.run_contributions[0].rect = MessageField::some(proto_rect(Rect::new(0, 0, 401, 200)));
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("rect"), "{err}");

    // 3. Layer mismatch on shape_index
    let mut bad = valid.clone();
    bad.terminal_pieces[0].layer = "m1".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("layer"), "{err}");

    // 4. Net mismatch on shape_index
    let mut bad = valid.clone();
    bad.finishing_provenance[0].net = "b".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("net"), "{err}");

    // 5. Scope mismatch on shape_index
    let mut bad = valid.clone();
    bad.terminal_pieces[0].scope = "wrong_scope".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("scope"), "{err}");

    // 6. Both is_via_cut and is_via_pad set
    let mut bad = valid.clone();
    bad.layer_ownership[0].is_via_cut = true;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("is_via_cut"), "{err}");

    // 7. Out-of-bounds pin_index in forwarded_copies
    let mut bad = valid.clone();
    bad.forwarded_copies[0].pin_index = 5;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("pin_index"), "{err}");

    // 8. Unknown contribution_id in site_backings
    let mut bad = valid.clone();
    bad.site_backings[0]
        .contribution_ids
        .push("missing".to_string());
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("unknown contribution_id"), "{err}");

    // 9. Duplicate contribution_id
    let mut bad = valid.clone();
    bad.run_contributions[1].contribution_id = "c0".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("duplicate contribution_id"),
        "{err}"
    );

    // 10. Placement mismatch on PlacedInstanceBinding
    let mut bad = valid.clone();
    bad.instances[0].rotation = 180;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("placement"), "{err}");

    // 11. Missing PlacedInstanceBinding
    let mut bad = valid.clone();
    bad.instances.clear();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("missing PlacedInstanceBinding"),
        "{err}"
    );

    // 12. Format version mismatch
    let mut bad = valid.clone();
    bad.format_version = 99;
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        matches!(err, InterfaceError::UnsupportedFormatVersion { .. }),
        "{err}"
    );

    // 13. Multiple distinct child_site_keys partitioning one forwarded pin rect
    // (each contained within pin.rect) pass validation.
    let mut multi_site = valid.clone();
    multi_site.forwarded_copies = vec![
        ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: "north".to_string(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 100, 1200, 200))),
            pin_index: 1,
            ..Default::default()
        },
        ForwardedCopy {
            scope: "X1".to_string(),
            instance: "X1".to_string(),
            child_port: "a".to_string(),
            child_site_key: "south".to_string(),
            parent_port: "a".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(1000, 0, 1200, 100))),
            pin_index: 1,
            ..Default::default()
        },
    ];
    validate_drawing_bindings(&multi_site, &tree)
        .expect("contained multi-site forwarded copies must pass");

    // 14. ForwardedCopy rect extending outside the referenced pin rect is rejected.
    let mut bad = multi_site.clone();
    bad.forwarded_copies[0].rect = MessageField::some(proto_rect(Rect::new(1000, 100, 1201, 200)));
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("not contained"), "{err}");

    // 15. Duplicate (pin_index, instance, child_port, child_site_key) is rejected.
    let mut bad = multi_site.clone();
    bad.forwarded_copies[1].child_site_key = "north".to_string();
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(
        err.to_string().contains("duplicate forwarded copy"),
        "{err}"
    );

    // 16. Duplicate (port, site_key) in site_backings is rejected.
    let mut bad = valid.clone();
    bad.site_backings.push(valid.site_backings[0].clone());
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("duplicate site_backing"), "{err}");

    // 17. Mixing empty site_key with multiple site_backings on one port is rejected.
    let mut bad = valid.clone();
    let mut second = valid.site_backings[0].clone();
    second.site_key = "pin_1".to_string();
    bad.site_backings.push(second);
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("empty site_key"), "{err}");

    // 18. Non-empty flattened_subcells is rejected (must be merged before validation).
    let mut bad = valid.clone();
    bad.flattened_subcells
        .push(physical_interface_rust_proto::ledare::FlattenedSubcell {
            instance: "sub".to_string(),
            subcell_name: "sub".to_string(),
            ..Default::default()
        });
    let err = validate_drawing_bindings(&bad, &tree).unwrap_err();
    assert!(err.to_string().contains("flattened_subcells"), "{err}");

    // 19. ForwardedCopy with valid exact nonrectangular L-shaped region passes;
    // mismatched bounds or non-canonical region fails.
    let l_fwd_region =
        Region::from_rects([Rect::new(1000, 0, 1080, 200), Rect::new(1080, 0, 1200, 80)]).unwrap();
    let mut with_l = valid.clone();
    with_l.forwarded_copies[0].region = MessageField::some(l_fwd_region.to_proto());
    validate_drawing_bindings(&with_l, &tree)
        .expect("exact L-shaped ForwardedCopy.region within pin rect must pass");

    let mut bad_bounds = with_l.clone();
    bad_bounds.forwarded_copies[0].rect =
        MessageField::some(proto_rect(Rect::new(1000, 0, 1190, 200)));
    let err = validate_drawing_bindings(&bad_bounds, &tree).unwrap_err();
    assert!(err.to_string().contains("region bounds"), "{err}");

    let mut bad_noncanon = with_l.clone();
    bad_noncanon.forwarded_copies[0].region = MessageField::some(CanonicalRegion {
        slabs: vec![
            RegionSlab {
                x0: 1000,
                x1: 1100,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 200,
                    ..Default::default()
                }],
                ..Default::default()
            },
            RegionSlab {
                x0: 1100,
                x1: 1200,
                y_intervals: vec![YIntervalPb {
                    y0: 0,
                    y1: 200,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    let err = validate_drawing_bindings(&bad_noncanon, &tree).unwrap_err();
    assert!(err.to_string().contains("invalid region"), "{err}");

    // 20. SiteBacking.region rejects representative points in an empty notch
    // outside the exact region even when inside the bounding box.
    let l_backing_region =
        Region::from_rects([Rect::new(0, 0, 100, 200), Rect::new(100, 0, 400, 60)]).unwrap();
    let mut with_backing_l = valid.clone();
    with_backing_l.site_backings[0].layer = "m1".to_string();
    with_backing_l.site_backings[0].region = MessageField::some(l_backing_region.to_proto());
    with_backing_l.site_backings[0].representative_points = vec![SitePoint {
        layer: "m1".to_string(),
        x_nm: 50,
        y_nm: 100,
        ..Default::default()
    }];
    validate_drawing_bindings(&with_backing_l, &tree)
        .expect("interior point inside L-shaped SiteBacking.region must pass");

    // Point (250, 150) lies inside bounding box (0,0)-(400,200) but in the empty notch.
    let mut bad_notch_pt = with_backing_l.clone();
    bad_notch_pt.site_backings[0].representative_points[0].x_nm = 250;
    bad_notch_pt.site_backings[0].representative_points[0].y_nm = 150;
    let err = validate_drawing_bindings(&bad_notch_pt, &tree).unwrap_err();
    assert!(
        err.to_string().contains("outside site backing region"),
        "{err}"
    );

    // Layer mismatch between representative point and SiteBacking.layer is rejected.
    let mut bad_pt_layer = with_backing_l.clone();
    bad_pt_layer.site_backings[0].representative_points[0].layer = "m2".to_string();
    let err = validate_drawing_bindings(&bad_pt_layer, &tree).unwrap_err();
    assert!(err.to_string().contains("site backing layer"), "{err}");

    // Mismatched pin_shape_ordinals (length or per-port ordinal) is rejected.
    let mut bad_ord_len = valid.clone();
    bad_ord_len.site_backings[0].pin_shape_ordinals = vec![0];
    let err = validate_drawing_bindings(&bad_ord_len, &tree).unwrap_err();
    assert!(err.to_string().contains("pin_shape_ordinals"), "{err}");

    let mut bad_ord_val = valid.clone();
    bad_ord_val.site_backings[0].pin_shape_ordinals = vec![1, 0];
    let err = validate_drawing_bindings(&bad_ord_val, &tree).unwrap_err();
    assert!(
        err.to_string().contains("expected per-port ordinal"),
        "{err}"
    );

    // 21. Unresolved subcell child_pin_index on a ForwardedCopy is rejected.
    let mut bad_child_pin = valid.clone();
    bad_child_pin.forwarded_copies[0].child_pin_index = Some(0);
    let err = validate_drawing_bindings(&bad_child_pin, &tree).unwrap_err();
    assert!(err.to_string().contains("child_pin_index"), "{err}");

    // 22. FinishingProvenance origin_shape_index and origin_contribution_id
    // validation: self-reference, out-of-bounds, unknown contribution, and
    // shape mismatch are all rejected.
    let mut bad_self_orig = valid.clone();
    bad_self_orig.finishing_provenance[0].origin_shape_index = Some(4);
    let err = validate_drawing_bindings(&bad_self_orig, &tree).unwrap_err();
    assert!(
        err.to_string().contains("cannot equal shape_index"),
        "{err}"
    );

    let mut bad_oob_orig = valid.clone();
    bad_oob_orig.finishing_provenance[0].origin_shape_index = Some(99);
    let err = validate_drawing_bindings(&bad_oob_orig, &tree).unwrap_err();
    assert!(err.to_string().contains("out of bounds"), "{err}");

    let mut bad_orig_cid = valid.clone();
    bad_orig_cid.finishing_provenance[0].origin_contribution_id = "missing_cid".to_string();
    let err = validate_drawing_bindings(&bad_orig_cid, &tree).unwrap_err();
    assert!(
        err.to_string().contains("unknown origin_contribution_id"),
        "{err}"
    );

    let mut bad_orig_mismatch = valid.clone();
    bad_orig_mismatch.finishing_provenance[0].origin_contribution_id = "c1".to_string();
    let err = validate_drawing_bindings(&bad_orig_mismatch, &tree).unwrap_err();
    assert!(err.to_string().contains("targets shape_index"), "{err}");
}

#[test]
fn region_intersect_overlap_and_interior_point_on_l_and_u_shapes() {
    // L-shape matching drawn's vss column cutout:
    // (3915, 40)-(4000, 3645) U (4000, 40)-(4195, 500)
    // Bounding box midpoint (4055, 1842) sits in the empty notch (4000, 500)-(4195, 3645).
    let l_shape =
        Region::from_rects([rect(3915, 40, 4000, 3645), rect(4000, 40, 4195, 500)]).unwrap();
    assert_eq!(l_shape.slabs().len(), 2);
    assert!(!l_shape.contains_point(4055, 1842));

    let (lx, ly) = l_shape.interior_point().expect("L interior point");
    assert!(
        l_shape.contains_point(lx, ly),
        "L interior_point ({lx}, {ly}) must lie inside L"
    );
    assert_ne!((lx, ly), (4055, 1842));
    assert_eq!((lx, ly), (3957, 1842));

    // Empty notch rectangle does NOT overlap L's open interior, while intersecting
    // either leg does. Touching only along an edge does NOT overlap interior.
    assert!(!l_shape.overlaps_interior_rect(&rect(4000, 500, 4195, 3645)));
    assert!(!l_shape.overlaps_interior_rect(&rect(4000, 500, 4100, 1000)));
    assert!(!l_shape.overlaps_interior_rect(&rect(4195, 40, 4300, 500)));
    assert!(l_shape.overlaps_interior_rect(&rect(3950, 1000, 4150, 2000)));
    assert!(l_shape.overlaps_interior_rect(&rect(4050, 100, 4150, 400)));

    // intersect_rect preserves exact 2-slab L-shape and passes strict canonical check.
    let full_clip = l_shape.intersect_rect(&rect(3915, 40, 4195, 3645));
    assert_eq!(full_clip, l_shape);
    assert_eq!(
        Region::from_proto_strict(&full_clip.to_proto()).unwrap(),
        l_shape
    );
    assert!(
        l_shape
            .intersect_rect(&rect(4000, 500, 4195, 3645))
            .is_empty()
    );

    let partial_clip = l_shape.intersect_rect(&rect(3950, 200, 4100, 1000));
    let expected_partial =
        Region::from_rects([rect(3950, 200, 4000, 1000), rect(4000, 200, 4100, 500)]).unwrap();
    assert_eq!(partial_clip, expected_partial);
    assert_eq!(
        Region::from_proto_strict(&partial_clip.to_proto()).unwrap(),
        expected_partial
    );

    // U-shape: left leg [0, 100]x[0, 500], bottom [100, 300]x[0, 100], right leg [300, 400]x[0, 500].
    // Bounding box midpoint (200, 250) lies strictly in the empty central notch!
    let u_shape = Region::from_rects([
        rect(0, 0, 100, 500),
        rect(100, 0, 300, 100),
        rect(300, 0, 400, 500),
    ])
    .unwrap();
    assert_eq!(u_shape.slabs().len(), 3);
    assert!(!u_shape.contains_point(200, 250));
    assert!(!u_shape.overlaps_interior_rect(&rect(100, 100, 300, 500)));
    assert!(u_shape.overlaps_interior_rect(&rect(150, 50, 250, 200)));

    let (ux, uy) = u_shape.interior_point().expect("U interior point");
    assert!(
        u_shape.contains_point(ux, uy),
        "U interior_point ({ux}, {uy}) must lie inside U"
    );
    assert_ne!((ux, uy), (200, 250));
    // Equal-area left and right legs break ties deterministically to the left leg.
    assert_eq!((ux, uy), (50, 250));

    // Region::intersect between two nonrectangular regions yields exact canonical slabs
    // and transforms cleanly under all 8 orthogonal orientations.
    let bar_cut = Region::from_rects([rect(50, 0, 350, 300), rect(0, 400, 400, 500)]).unwrap();
    let u_inter = u_shape.intersect(&bar_cut);
    let expected_u_inter = Region::from_rects([
        rect(50, 0, 100, 300),
        rect(100, 0, 300, 100),
        rect(300, 0, 350, 300),
        rect(0, 400, 100, 500),
        rect(300, 400, 400, 500),
    ])
    .unwrap();
    assert_eq!(u_inter, expected_u_inter);
    assert_eq!(
        Region::from_proto_strict(&u_inter.to_proto()).unwrap(),
        expected_u_inter
    );

    for tf in all_eight_orientations(1000, -500) {
        let moved_l = l_shape.transform(&tf).unwrap();
        let (mx, my) = moved_l.interior_point().unwrap();
        assert!(moved_l.contains_point(mx, my));
        let (tx, ty) = tf.point(lx, ly);
        assert!(moved_l.contains_point(tx, ty));
    }

    // Single rectangle preserves exact integer midpoint (x0 + (x1 - x0) / 2, y0 + (y1 - y0) / 2).
    let odd_rect = Region::from_rects([rect(-2540, -160, -2260, 1335)]).unwrap();
    assert_eq!(odd_rect.interior_point(), Some((-2400, 587)));
    assert_eq!(Region::empty().interior_point(), None);
}

#[test]
fn site_representative_point_for_pin_and_authored_parent_forwarded_site_keys() {
    use crate::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, site_representative_point_for_pin,
    };
    use buffa::Message;
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Shape, cell};
    use cell_tree::Tree;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, ForwardedCopy, InterfaceIdentity, InterfacePort, PhysicalInterface, Site,
        SiteBacking, SiteOrigin, SitePoint,
    };

    // 1. Wide L-shape with slab boundary at 4100 nm covers the full pin's
    // midpoint (4055, 1842), so `site_representative_point_for_pin` preserves
    // (4055, 1842) rather than shifting to the largest slab's midpoint (4007, 1842).
    let full_pin = rect(3915, 40, 4195, 3645);
    let wide_l =
        Region::from_rects([rect(3915, 40, 4100, 3645), rect(4100, 40, 4195, 500)]).unwrap();
    let wide_pt = site_representative_point_for_pin("m3", &wide_l, &full_pin).expect("wide L pt");
    assert_eq!((wide_pt.x_nm, wide_pt.y_nm), (4055, 1842));

    // Narrow L-shape with slab boundary at 4000 nm leaves (4055, 1842) in the
    // empty notch, so `site_representative_point_for_pin` falls back to interior (3957, 1842).
    let narrow_l =
        Region::from_rects([rect(3915, 40, 4000, 3645), rect(4000, 40, 4195, 500)]).unwrap();
    let narrow_pt =
        site_representative_point_for_pin("m3", &narrow_l, &full_pin).expect("narrow L pt");
    assert_eq!((narrow_pt.x_nm, narrow_pt.y_nm), (3957, 1842));
    assert!(narrow_l.contains_point(narrow_pt.x_nm, narrow_pt.y_nm));

    // 2. Checked parent declaring `vss` sites `left` (origin X1.vss) and
    // `right` (origin X2.vss) binds those authored `parent_site_key`s onto
    // `forwarded_copies` as well as `site_backings`.
    let r_left = rect(-4195, 200, -3915, 3805);
    let r_right = rect(3915, 200, 4195, 3805);
    let proto_r = |r: Rect| {
        MessageField::some(cell_rust_proto::ledare::Rect {
            x0: r.x0,
            y0: r.y0,
            x1: r.x1,
            y1: r.y1,
            ..Default::default()
        })
    };
    let lib = Library {
        top: "parent".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "parent".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    Shape {
                        layer: "m3".to_string(),
                        net: "vss".to_string(),
                        rect: proto_r(r_left),
                        scope: "X1".to_string(),
                        ..Default::default()
                    },
                    Shape {
                        layer: "m3".to_string(),
                        net: "vss".to_string(),
                        rect: proto_r(r_right),
                        scope: "X2".to_string(),
                        ..Default::default()
                    },
                ],
                pins: vec![
                    Pin {
                        layer: "m3".to_string(),
                        net: "vss".to_string(),
                        rect: proto_r(r_left),
                        scope: "X1".to_string(),
                        ..Default::default()
                    },
                    Pin {
                        layer: "m3".to_string(),
                        net: "vss".to_string(),
                        rect: proto_r(r_right),
                        scope: "X2".to_string(),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let lib_bytes = lib.encode_to_vec();
    let tree = Tree::of(lib, lib_bytes).expect("parent tree");

    let left_reg = Region::from_rects([r_left]).unwrap();
    let right_reg = Region::from_rects([r_right]).unwrap();
    let raw_db = DrawingBindings {
        format_version: 1,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "parent".to_string(),
            pdk: "gf180mcuD".to_string(),
            ..Default::default()
        }),
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".to_string(),
                instance: "X1".to_string(),
                child_port: "vss".to_string(),
                child_site_key: String::new(),
                parent_port: "vss".to_string(),
                parent_site_key: String::new(),
                layer: "m3".to_string(),
                rect: proto_r(r_left),
                region: MessageField::some(left_reg.to_proto()),
                pin_index: 0,
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X2".to_string(),
                instance: "X2".to_string(),
                child_port: "vss".to_string(),
                child_site_key: String::new(),
                parent_port: "vss".to_string(),
                parent_site_key: String::new(),
                layer: "m3".to_string(),
                rect: proto_r(r_right),
                region: MessageField::some(right_reg.to_proto()),
                pin_index: 1,
                ..Default::default()
            },
        ],
        site_backings: vec![
            SiteBacking {
                port: "vss".to_string(),
                site_key: "pin_0".to_string(),
                pin_indices: vec![0],
                pin_shape_ordinals: vec![0],
                shape_indices: vec![0],
                layer: "m3".to_string(),
                region: MessageField::some(left_reg.to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: -4055,
                    y_nm: 2002,
                    ..Default::default()
                }],
                ..Default::default()
            },
            SiteBacking {
                port: "vss".to_string(),
                site_key: "pin_1".to_string(),
                pin_indices: vec![1],
                pin_shape_ordinals: vec![1],
                shape_indices: vec![1],
                layer: "m3".to_string(),
                region: MessageField::some(right_reg.to_proto()),
                representative_points: vec![SitePoint {
                    layer: "m3".to_string(),
                    x_nm: 4055,
                    y_nm: 2002,
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let authored = PhysicalInterface {
        ports: vec![InterfacePort {
            name: "vss".to_string(),
            sites: vec![
                Site {
                    key: "left".to_string(),
                    layer: "m3".to_string(),
                    region: MessageField::some(left_reg.to_proto()),
                    origins: vec![SiteOrigin {
                        instance: "X1".to_string(),
                        port: "vss".to_string(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                Site {
                    key: "right".to_string(),
                    layer: "m3".to_string(),
                    region: MessageField::some(right_reg.to_proto()),
                    origins: vec![SiteOrigin {
                        instance: "X2".to_string(),
                        port: "vss".to_string(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let bound = bind_authored_sites_to_drawing_bindings(&raw_db, &authored, &tree);
    validate_drawing_bindings(&bound, &tree).expect("bound parent bindings must validate");
    assert_eq!(
        bound
            .site_backings
            .iter()
            .map(|sb| sb.site_key.as_str())
            .collect::<Vec<_>>(),
        vec!["left", "right"]
    );
    assert_eq!(
        bound
            .forwarded_copies
            .iter()
            .map(|fc| (fc.instance.as_str(), fc.parent_site_key.as_str()))
            .collect::<Vec<_>>(),
        vec![("X1", "left"), ("X2", "right")]
    );
}

#[test]
fn merge_drawing_bindings_backfills_native_origins_for_leaf_and_namespaced_subcell() {
    use crate::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{
        FinishingProvenance, FlattenedSubcell, LayerOwnership, RunContribution,
    };

    // Leaf DrawingBindings whose finishing strip points to native shape 0
    // (whose contribution c:10 and owner "r" were recorded after relax).
    let leaf_raw = DrawingBindings {
        format_version: FORMAT_VERSION,
        finishing_provenance: vec![FinishingProvenance {
            kind: EnumValue::from(FinishingKind::FINISHING_RELAXED_STRIP),
            layer: "m1".to_string(),
            net: "a".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 200, 100, 230))),
            shape_index: 1,
            owner_id: "relaxed_line_width".to_string(),
            reason: "relaxed_line_width".to_string(),
            origin_shape_index: Some(0),
            origin_contribution_id: String::new(),
            ..Default::default()
        }],
        run_contributions: vec![
            RunContribution {
                contribution_id: "c:0".to_string(),
                run_id: "relaxed_line_width".to_string(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 200, 100, 230))),
                shape_index: 1,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_RELAXED_STRIP),
                ..Default::default()
            },
            RunContribution {
                contribution_id: "c:10".to_string(),
                run_id: String::new(),
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 100, 200))),
                shape_index: 0,
                kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
                ..Default::default()
            },
        ],
        layer_ownership: vec![
            LayerOwnership {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 200, 100, 230))),
                shape_index: 1,
                owner_id: "relaxed_line_width".to_string(),
                ..Default::default()
            },
            LayerOwnership {
                layer: "m1".to_string(),
                net: "a".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 100, 200))),
                shape_index: 0,
                owner_id: "r".to_string(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let empty_geom = Geometry::default();
    // 1. Leaf merge (no flattened subcells) resolves origin_contribution_id and owner_id.
    let merged_leaf = merge_drawing_bindings(&leaf_raw, &empty_geom, &|_, _| {
        Err("no subcells".to_string())
    })
    .expect("leaf merge");
    assert_eq!(
        merged_leaf.finishing_provenance[0].origin_contribution_id,
        "c:10"
    );
    assert_eq!(merged_leaf.finishing_provenance[0].owner_id, "r");
    assert_eq!(merged_leaf.run_contributions[0].run_id, "r");
    assert_eq!(merged_leaf.layer_ownership[0].owner_id, "r");

    // 2. Flattened subcell whose owner was already namespaced ("sub/relaxed_line_width")
    // also resolves cleanly to the namespaced native owner ("sub/r").
    let parent = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            pdk: "gf180mcuD".to_string(),
            top_cell: "top".to_string(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "sub".to_string(),
            subcell_name: "sub_cell".to_string(),
            shape_offset: 0,
            shape_count: 2,
            ..Default::default()
        }],
        ..Default::default()
    };
    let merged_parent = merge_drawing_bindings(&parent, &empty_geom, &|_, _| Ok(leaf_raw.clone()))
        .expect("parent merge");
    assert_eq!(
        merged_parent.finishing_provenance[0].origin_contribution_id,
        "sub/c:10"
    );
    assert_eq!(merged_parent.finishing_provenance[0].owner_id, "sub/r");
    assert_eq!(merged_parent.run_contributions[0].run_id, "sub/r");
    assert_eq!(merged_parent.layer_ownership[0].owner_id, "sub/r");
}

#[test]
fn merge_and_validate_segment_handles_and_terminal_endpoints() {
    use crate::drawing_bindings::merge_drawing_bindings;
    use physical_interface_rust_proto::ledare::{FlattenedSubcell, RunContribution, TerminalPiece};

    // Subcell with a multi-segment run and both schematic & physical tap endpoints.
    let sub_raw = DrawingBindings {
        format_version: FORMAT_VERSION,
        run_contributions: vec![RunContribution {
            contribution_id: "c:0".to_string(),
            run_id: "in_link0".to_string(),
            layer: "m4".to_string(),
            net: "in".to_string(),
            rect: MessageField::some(proto_rect(Rect::new(0, 0, 1000, 200))),
            shape_index: 0,
            kind: EnumValue::from(ContributionKind::CONTRIBUTION_WIRE),
            segment_handles: vec![
                "in_link0".to_string(),
                "in_across".to_string(),
                "in_side.in_link0".to_string(),
            ],
            ..Default::default()
        }],
        terminal_pieces: vec![
            TerminalPiece {
                piece_id: "t:0".to_string(),
                owner: "pair".to_string(),
                terminal: "diff".to_string(),
                layer: "diff".to_string(),
                net: "tail".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 0, 200, 200))),
                shape_index: 1,
                endpoints: vec!["M1.s".to_string(), "M2.s".to_string()],
                ..Default::default()
            },
            TerminalPiece {
                piece_id: "t:1".to_string(),
                owner: "tap".to_string(),
                terminal: "tap".to_string(),
                layer: "tap".to_string(),
                net: "vss".to_string(),
                rect: MessageField::some(proto_rect(Rect::new(0, 300, 200, 500))),
                shape_index: 2,
                endpoints: vec!["tap:tap:vss".to_string()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let parent = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            pdk: "gf180mcuD".to_string(),
            top_cell: "top".to_string(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "inner".to_string(),
            subcell_name: "inner_cell".to_string(),
            shape_offset: 0,
            shape_count: 3,
            ..Default::default()
        }],
        ..Default::default()
    };
    let mk_shape = |layer: &str, net: &str, r: Rect, scope: &str| Shape {
        layer: layer.to_string(),
        net: net.to_string(),
        rect: MessageField::some(proto_rect(r)),
        scope: scope.to_string(),
        ..Default::default()
    };
    let top_geom = Geometry {
        shapes: vec![
            mk_shape("m4", "in", Rect::new(0, 0, 1000, 200), "inner"),
            mk_shape("diff", "tail", Rect::new(0, 0, 200, 200), "inner"),
            mk_shape("tap", "vss", Rect::new(0, 300, 200, 500), "inner"),
        ],
        ..Default::default()
    };
    let lib = Library {
        top: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(top_geom.clone()))),
            ..Default::default()
        }],
        ..Default::default()
    };
    let tree = Tree::read(lib.encode_to_vec()).expect("tree");

    let merged = merge_drawing_bindings(&parent, &top_geom, &|_, _| Ok(sub_raw.clone()))
        .expect("merge subcell");
    validate_drawing_bindings(&merged, &tree).expect("merged bindings validate");
    assert_eq!(
        merged.run_contributions[0].segment_handles,
        vec![
            "inner/in_link0",
            "inner/in_across",
            "inner/in_side.in_link0"
        ]
    );
    // Schematic endpoints keep module namespace; physical tap endpoint is namespaced.
    assert_eq!(merged.terminal_pieces[0].endpoints, vec!["M1.s", "M2.s"]);
    assert_eq!(
        merged.terminal_pieces[1].endpoints,
        vec!["tap:inner/tap:vss"]
    );

    // Reject duplicate segment handle.
    let mut bad_dup_seg = merged.clone();
    bad_dup_seg.run_contributions[0]
        .segment_handles
        .push("inner/in_across".to_string());
    let err = validate_drawing_bindings(&bad_dup_seg, &tree).unwrap_err();
    assert!(
        err.to_string().contains("duplicate segment handle"),
        "{err}"
    );

    // Reject empty endpoints.
    let mut bad_empty_ep = merged.clone();
    bad_empty_ep.terminal_pieces[0].endpoints.clear();
    let err = validate_drawing_bindings(&bad_empty_ep, &tree).unwrap_err();
    assert!(
        err.to_string().contains("endpoints must be non-empty"),
        "{err}"
    );

    // Reject unsorted/duplicate endpoints.
    let mut bad_order_ep = merged.clone();
    bad_order_ep.terminal_pieces[0].endpoints = vec!["M2.s".to_string(), "M1.s".to_string()];
    let err = validate_drawing_bindings(&bad_order_ep, &tree).unwrap_err();
    assert!(err.to_string().contains("sorted and unique"), "{err}");
}

#[test]
fn check_private_port_optional_sites_validates_keys_duplicates_and_nonempty_default() {
    use crate::check_private_port_optional_sites;

    let sites = vec!["top".to_string(), "bot".to_string(), "probe".to_string()];

    // Valid subset leaving at least one site in default selection.
    assert!(check_private_port_optional_sites("vdd", 7u32, &sites, &["probe".into()]).is_empty());
    assert!(check_private_port_optional_sites("vdd", 7u32, &sites, &[]).is_empty());

    // Unknown site key is rejected naming available sites.
    let unknown = check_private_port_optional_sites("vdd", 7u32, &sites, &["ghost".into()]);
    assert_eq!(unknown.len(), 1);
    assert_eq!(unknown[0].0, 7u32);
    assert!(
        unknown[0].1.contains("ghost") && unknown[0].1.contains("top"),
        "{:?}",
        unknown[0]
    );

    // Duplicate site key is rejected.
    let dup =
        check_private_port_optional_sites("vdd", 7u32, &sites, &["probe".into(), "probe".into()]);
    assert_eq!(dup.len(), 1);
    assert!(dup[0].1.contains("more than once"), "{:?}", dup[0]);

    // Marking every site optional leaves an empty default selection and is rejected.
    let all_opt = check_private_port_optional_sites("vdd", 7u32, &sites, &sites);
    assert_eq!(all_opt.len(), 1);
    assert!(
        all_opt[0].1.contains("every site as optional")
            && all_opt[0].1.contains("at least one site"),
        "{:?}",
        all_opt[0]
    );
}

#[test]
fn forwarded_l_shaped_site_across_private_cut_merges_cleanly_in_all_eight_orientations() {
    use crate::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, merge_drawing_bindings, transform_site_point,
    };
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, ForwardedCopy, InterfacePort, PhysicalInterface, Site,
        SiteBacking, SitePoint,
    };

    // Exact L-shaped `d` site on `checked_leaf` (`(400, 565)-(550, 1770)` and
    // `(550, 565)-(680, 915)` on m3): under 90°/270° and mirror+quarter-turn
    // placements its canonical vertical X-slabs change so a single parent slab
    // overlaps both of the private cut's slabs.
    let slab_a = rect(400, 565, 550, 1770);
    let slab_b = rect(550, 565, 680, 915);
    let l_region = Region::from_rects([slab_a, slab_b]).unwrap();
    let child_rep = SitePoint {
        layer: "m3".into(),
        x_nm: 475,
        y_nm: 1167,
        ..Default::default()
    };
    assert!(l_region.contains_point(child_rep.x_nm, child_rep.y_nm));

    let cut_bindings = DrawingBindings {
        format_version: FORMAT_VERSION,
        forwarded_copies: vec![
            ForwardedCopy {
                scope: "X1".into(),
                instance: "X1".into(),
                child_port: "d".into(),
                child_site_key: String::new(),
                parent_port: "d".into(),
                parent_site_key: String::new(),
                layer: "m3".into(),
                rect: proto_rect_of(slab_a.x0, slab_a.y0, slab_a.x1, slab_a.y1),
                region: MessageField::some(Region::from_rects([slab_a]).unwrap().to_proto()),
                pin_index: 0,
                ..Default::default()
            },
            ForwardedCopy {
                scope: "X1".into(),
                instance: "X1".into(),
                child_port: "d".into(),
                child_site_key: String::new(),
                parent_port: "d".into(),
                parent_site_key: String::new(),
                layer: "m3".into(),
                rect: proto_rect_of(slab_b.x0, slab_b.y0, slab_b.x1, slab_b.y1),
                region: MessageField::some(Region::from_rects([slab_b]).unwrap().to_proto()),
                pin_index: 1,
                ..Default::default()
            },
        ],
        site_backings: vec![SiteBacking {
            port: "d".into(),
            site_key: String::new(),
            pin_indices: vec![0, 1],
            pin_shape_ordinals: vec![0, 1],
            representative_points: vec![child_rep.clone()],
            region: MessageField::some(l_region.to_proto()),
            layer: "m3".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    for tf in all_eight_orientations(2000, 1000) {
        let parent_region = l_region.transform(&tf).unwrap();
        let parent_slabs = parent_region.rects();
        assert_eq!(
            parent_slabs.len(),
            2,
            "tf={tf:?}: L-shape decomposes into 2 vertical slabs"
        );

        let mut shapes = Vec::new();
        let mut pins = Vec::new();
        let mut local_fwds = Vec::new();
        for (idx, r) in parent_slabs.iter().enumerate() {
            shapes.push(Shape {
                layer: "m3".into(),
                net: "d".into(),
                rect: proto_rect_of(r.x0, r.y0, r.x1, r.y1),
                scope: "X1".into(),
                ..Default::default()
            });
            pins.push(Pin {
                layer: "m3".into(),
                net: "d".into(),
                rect: proto_rect_of(r.x0, r.y0, r.x1, r.y1),
                scope: "X1".into(),
                ..Default::default()
            });
            local_fwds.push(ForwardedCopy {
                scope: "X1".into(),
                instance: "cut".into(),
                child_port: "d".into(),
                child_site_key: String::new(),
                parent_port: "d".into(),
                parent_site_key: String::new(),
                layer: "m3".into(),
                rect: proto_rect_of(r.x0, r.y0, r.x1, r.y1),
                region: MessageField::some(Region::from_rects([*r]).unwrap().to_proto()),
                pin_index: idx as u32,
                child_pin_index: None,
                ..Default::default()
            });
        }

        let top_geom = Geometry {
            shapes,
            pins,
            ..Default::default()
        };
        let lib = Library {
            cells: vec![Cell {
                name: "top".into(),
                body: Some(cell::Body::Geometry(Box::new(top_geom.clone()))),
                ..Default::default()
            }],
            top: "top".into(),
            pdk: "gf180mcuD".into(),
            ..Default::default()
        };
        let tree = Tree::read(lib.encode_to_vec()).expect("valid tree");

        let local_bindings = DrawingBindings {
            format_version: FORMAT_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                top_cell: "top".into(),
                pdk: "gf180mcuD".into(),
                ..Default::default()
            }),
            forwarded_copies: local_fwds,
            flattened_subcells: vec![FlattenedSubcell {
                instance: "cut".into(),
                subcell_name: "cut".into(),
                x: tf.x,
                y: tf.y,
                rotation: tf.rotation,
                mirror: tf.mirror,
                shape_offset: 0,
                shape_count: 0,
                block_instances: vec!["X1".into()],
                ..Default::default()
            }],
            ..Default::default()
        };

        let merged = merge_drawing_bindings(&local_bindings, &top_geom, &|depth, name| {
            assert_eq!(depth, 0);
            assert_eq!(name, "cut");
            Ok(cut_bindings.clone())
        })
        .unwrap_or_else(|e| panic!("tf={tf:?}: merge_drawing_bindings failed: {e}"));

        validate_drawing_bindings(&merged, &tree)
            .unwrap_or_else(|e| panic!("tf={tf:?}: merged bindings failed validation: {e}"));
        assert_eq!(
            merged.forwarded_copies.len(),
            parent_slabs.len(),
            "tf={tf:?}: must emit exactly one canonical ForwardedCopy per parent pin slab: {:?}",
            merged.forwarded_copies
        );
        let mut union_region = Region::empty();
        for (idx, fc) in merged.forwarded_copies.iter().enumerate() {
            assert_eq!(fc.pin_index, idx as u32, "tf={tf:?}");
            assert_eq!(fc.instance, "X1", "tf={tf:?}");
            assert_eq!(fc.child_port, "d", "tf={tf:?}");
            assert_eq!(fc.child_site_key, "", "tf={tf:?}");
            let fc_reg = Region::from_proto_strict(fc.region.as_option().unwrap()).unwrap();
            assert_eq!(fc_reg.single_rect(), Some(parent_slabs[idx]), "tf={tf:?}");
            union_region = union_region.union(&fc_reg);
        }
        assert_eq!(union_region, parent_region, "tf={tf:?}");

        let parent_iface = PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            outline: proto_rect_of(-5000, -5000, 5000, 5000),
            ports: vec![InterfacePort {
                name: "d".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m3".into(),
                    region: MessageField::some(parent_region.to_proto()),
                    origins: vec![SiteOrigin {
                        instance: "X1".into(),
                        port: "d".into(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let bound = bind_authored_sites_to_drawing_bindings(&merged, &parent_iface, &tree);
        validate_drawing_bindings(&bound, &tree)
            .unwrap_or_else(|e| panic!("tf={tf:?}: bound bindings failed validation: {e}"));
        assert_eq!(
            bound.forwarded_copies.len(),
            parent_slabs.len(),
            "tf={tf:?}"
        );
        assert_eq!(bound.site_backings.len(), 1, "tf={tf:?}");
        let sb_reg =
            Region::from_proto_strict(bound.site_backings[0].region.as_option().unwrap()).unwrap();
        assert_eq!(sb_reg, parent_region, "tf={tf:?}");
        let expected_rep = transform_site_point(&tf, &child_rep).unwrap();
        assert!(
            merged
                .site_backings
                .iter()
                .flat_map(|sb| &sb.representative_points)
                .any(|pt| pt.x_nm == expected_rep.x_nm && pt.y_nm == expected_rep.y_nm),
            "tf={tf:?}: expected transformed representative point {expected_rep:?} in {:?}",
            merged.site_backings
        );
    }
}

#[test]
fn nested_checked_private_subcell_preserves_authored_site_keys_on_merge() {
    use crate::drawing_bindings::{
        bind_authored_sites_to_drawing_bindings, merge_drawing_bindings,
    };
    use cell_rust_proto::ledare::{Cell, Geometry, Library, Pin, Placement, Shape, cell};
    use cell_tree::Tree;
    use physical_interface_rust_proto::ledare::{
        DrawingBindings, FlattenedSubcell, ForwardedCopy, InterfaceIdentity, InterfacePort,
        PhysicalInterface, PlacedInstanceBinding, Site, SitePoint,
    };

    let pin_rect = Rect::new(0, 0, 200, 400);
    // `inner` places a real schematic child `XB1`; when `mid` flattens `inner`
    // during `draw`, `mid`'s cells contain `Placement { name: "XB1" }`, while
    // `XB1`'s `PlacedInstanceBinding` still lives in `inner_db` until merge.
    let inner_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "inner".into(),
            pdk: "gf180mcuD".into(),
            ..Default::default()
        }),
        instances: vec![PlacedInstanceBinding {
            instance: "XB1".into(),
            scope: "XB1".into(),
            child_top_cell: "buf_leaf".into(),
            ..Default::default()
        }],
        ..Default::default()
    };

    let buf_leaf_geom = Geometry {
        shapes: vec![Shape {
            layer: "m3".into(),
            net: "a".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mid_geom = Geometry {
        shapes: vec![Shape {
            layer: "m3".into(),
            net: "a".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            ..Default::default()
        }],
        pins: vec![Pin {
            layer: "m3".into(),
            net: "a".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            ..Default::default()
        }],
        placements: vec![Placement {
            name: "XB1".into(),
            cell: "buf_leaf".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mid_lib = Library {
        top: "mid".into(),
        pdk: "gf180mcuD".into(),
        cells: vec![
            Cell {
                name: "mid".into(),
                body: Some(cell::Body::Geometry(Box::new(mid_geom))),
                ..Default::default()
            },
            Cell {
                name: "buf_leaf".into(),
                body: Some(cell::Body::Geometry(Box::new(buf_leaf_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mid_lib_bytes = mid_lib.encode_to_vec();
    let mid_tree = Tree::of(mid_lib, mid_lib_bytes).unwrap();
    let mid_raw_db = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "mid".into(),
            pdk: "gf180mcuD".into(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "inner".into(),
            subcell_name: "inner".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let mid_iface = PhysicalInterface {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        outline: proto_rect_of(0, 0, 200, 400),
        ports: vec![InterfacePort {
            name: "a".into(),
            sites: vec![Site {
                key: "mid_access".into(),
                layer: "m3".into(),
                region: MessageField::some(Region::from_rects([pin_rect]).unwrap().to_proto()),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mid_bound = bind_authored_sites_to_drawing_bindings(&mid_raw_db, &mid_iface, &mid_tree);
    assert!(
        mid_bound.authored_sites_bound,
        "binding an unmerged checked private subcell must mark authored_sites_bound"
    );
    assert_eq!(mid_bound.site_backings.len(), 1);
    assert_eq!(mid_bound.site_backings[0].site_key, "mid_access");

    let outer_geom = Geometry {
        shapes: vec![Shape {
            layer: "m3".into(),
            net: "a".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            scope: "mid".into(),
            ..Default::default()
        }],
        pins: vec![Pin {
            layer: "m3".into(),
            net: "a".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            scope: "mid".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let outer_local = DrawingBindings {
        format_version: FORMAT_VERSION,
        identity: MessageField::some(InterfaceIdentity {
            top_cell: "outer".into(),
            pdk: "gf180mcuD".into(),
            ..Default::default()
        }),
        flattened_subcells: vec![FlattenedSubcell {
            instance: "mid".into(),
            subcell_name: "mid".into(),
            ..Default::default()
        }],
        forwarded_copies: vec![ForwardedCopy {
            scope: "mid".into(),
            instance: "mid".into(),
            child_port: "a".into(),
            child_site_key: String::new(),
            parent_port: "a".into(),
            parent_site_key: String::new(),
            layer: "m3".into(),
            rect: proto_rect_of(0, 0, 200, 400),
            region: MessageField::some(Region::from_rects([pin_rect]).unwrap().to_proto()),
            pin_index: 0,
            child_pin_index: Some(0),
            ..Default::default()
        }],
        ..Default::default()
    };

    let merged = merge_drawing_bindings(&outer_local, &outer_geom, &|depth, name| match (
        depth, name,
    ) {
        (0, "mid") => Ok(mid_bound.clone()),
        (1, "inner") => Ok(inner_db.clone()),
        _ => Err(format!("unexpected subcell ({depth}, {name})")),
    })
    .expect("merge_drawing_bindings");

    assert_eq!(merged.forwarded_copies.len(), 1);
    assert_eq!(
        merged.forwarded_copies[0].child_site_key, "mid_access",
        "nested checked private subcell site key must survive bottom-up flattening"
    );
    assert!(
        merged.site_backings[0]
            .representative_points
            .contains(&SitePoint {
                layer: "m3".into(),
                x_nm: 100,
                y_nm: 200,
                ..Default::default()
            })
    );
}

#[test]
fn continuable_strip_validates_half_width_depth_threshold_and_pdk_rules() {
    use crate::validate_pdk_descriptor_rules;

    let make_iface = |strip_w: i64, strip_d: i64, vertical: bool, continuable: bool| {
        let outline = Rect::new(0, 0, 2000, 2000);
        let strip = if vertical {
            Rect::new(0, 0, strip_w, strip_d)
        } else {
            Rect::new(0, 0, strip_d, strip_w)
        };
        let orientation = if vertical {
            Axis::AXIS_VERTICAL
        } else {
            Axis::AXIS_HORIZONTAL
        };
        let end_side = if vertical {
            port::Edge::BOTTOM
        } else {
            port::Edge::LEFT
        };
        let region = Region::from_rects([strip]).unwrap();
        let mut iface = PhysicalInterface {
            format_version: FORMAT_VERSION,
            semantics_version: SEMANTICS_VERSION,
            identity: MessageField::some(InterfaceIdentity {
                target_label: "//pkg:leaf".into(),
                pdk: "sky130A".into(),
                top_cell: "leaf".into(),
                cell_fingerprint: "deadbeef".into(),
                ..Default::default()
            }),
            outline: MessageField::some(proto_rect(outline)),
            ports: vec![InterfacePort {
                name: "vdd".into(),
                single_unnamed_site: true,
                sites: vec![Site {
                    key: String::new(),
                    layer: "m1".into(),
                    region: MessageField::some(region.to_proto()),
                    straight_orientation: EnumValue::from(orientation),
                    designated: MessageField::some(DesignatedConductor {
                        x0: strip.x0,
                        y0: strip.y0,
                        x1: strip.x1,
                        y1: strip.y1,
                        orientation: EnumValue::from(orientation),
                        mating_ends: vec![MatingEnd {
                            side: EnumValue::from(end_side),
                            continuable,
                            ..Default::default()
                        }],
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            guarantees: vec![Guarantee {
                kind: Some(guarantee::Kind::MatingOffer(Box::new(
                    MatingOfferGuarantee {
                        port: "vdd".into(),
                        site_key: String::new(),
                        side: EnumValue::from(end_side),
                        continuable,
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        };
        iface = normalize(&iface).unwrap();
        iface
    };

    // Exact half-width threshold (d = 500, w = 1000) passes on both axes.
    validate_structure(&make_iface(1000, 500, false, true)).expect("horizontal d = w/2 passes");
    validate_structure(&make_iface(1000, 500, true, true)).expect("vertical d = w/2 passes");

    // Below half-width (d = 400, w = 1000) fails when continuable = true.
    let err_h = validate_structure(&make_iface(1000, 400, false, true)).unwrap_err();
    assert!(
        err_h.to_string().contains("400") && err_h.to_string().contains("1000"),
        "{err_h}"
    );
    let err_v = validate_structure(&make_iface(1000, 400, true, true)).unwrap_err();
    assert!(
        err_v.to_string().contains("400") && err_v.to_string().contains("1000"),
        "{err_v}"
    );

    // Pure mating end (continuable = false) does not require half-width depth.
    validate_structure(&make_iface(1000, 400, false, false))
        .expect("non-continuable mating end allows d < w/2");

    // PDK descriptor rules extraction parses grid_nm and metal min widths.
    let pdk_msg = Pdk {
        name: "testpdk".into(),
        grid_nm: 5,
        layout: MessageField::some(pdk_rust_proto::ledare::LayoutRules {
            metals: vec!["m1".into(), "m2".into()],
            layers: vec![
                pdk_rust_proto::ledare::Layer {
                    name: "m1".into(),
                    min_width_nm: 140,
                    ..Default::default()
                },
                pdk_rust_proto::ledare::Layer {
                    name: "m2".into(),
                    min_width_nm: 140,
                    ..Default::default()
                },
            ],
            ..Default::default()
        }),
        ..Default::default()
    };
    let rules = validate_pdk_descriptor_rules(&pdk_msg.encode_to_vec(), "testpdk").unwrap();
    assert_eq!(rules.grid_nm, 5);
    assert_eq!(rules.layer_min_widths.get("m1"), Some(&140));
    assert_eq!(rules.layer_min_widths.get("m2"), Some(&140));
}

#[test]
fn validate_for_publication_accepts_passing_check_statuses_and_rejects_non_passing() {
    let tree = make_drawn_tree("leaf", "gf180mcuD", 400);
    let iface = make_checked_interface(&tree, "@@//blocks/leaf:leaf");
    let pdk_digest = iface.identity.as_option().unwrap().pdk_rules_digest.clone();
    let base_report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: iface.identity.clone(),
        passed: true,
        checked: true,
        candidate_digest: interface_digest(&iface),
        summary: "ok".to_string(),
        ..Default::default()
    };

    for status in [
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_PASSED,
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY,
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED,
    ] {
        let mut rep = base_report.clone();
        rep.entries.push(InterfaceCheckEntry {
            key: format!("entry:{status:?}"),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(status),
            ..Default::default()
        });
        validate_for_publication(&iface, &rep, &tree, &pdk_digest, None)
            .unwrap_or_else(|e| panic!("passing status {status:?} must be accepted: {e}"));
    }

    for status in [
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNSPECIFIED,
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED,
        InterfaceCheckStatus::INTERFACE_CHECK_STATUS_UNCHECKED,
    ] {
        let mut rep = base_report.clone();
        rep.entries.push(InterfaceCheckEntry {
            key: format!("entry:{status:?}"),
            kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
            status: EnumValue::from(status),
            ..Default::default()
        });
        validate_for_publication(&iface, &rep, &tree, &pdk_digest, None)
            .expect_err(&format!("non-passing status {status:?} must be rejected"));
    }
}

#[test]
fn whole_forward_resolved_connects_validation_and_publication_gate() {
    use physical_interface_rust_proto::ledare::{
        ConnectRequirement, SiteOrigin, WholeForwardRequirement,
    };

    let tree = make_drawn_tree("wrap", "gf180mcuD", 1000);
    let mut base = make_checked_interface(&tree, "@@//blocks/wrap:wrap");
    let pdk_digest = base.identity.as_option().unwrap().pdk_rules_digest.clone();
    let make_origin_site = |key: &str, x0: i64, x1: i64, optional_site: bool| Site {
        key: key.to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(
            Region::from_rects([Rect::new(x0, 0, x1, 200)])
                .unwrap()
                .to_proto(),
        ),
        optional_site,
        origins: vec![SiteOrigin {
            instance: "X1".to_string(),
            port: "y".to_string(),
            site_key: key.to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    base.port_groups.clear();
    base.guarantees.clear();
    base.ports = vec![InterfacePort {
        name: "y".to_string(),
        sites: vec![
            make_origin_site("left", 0, 200, false),
            make_origin_site("right", 400, 600, false),
            make_origin_site("opt", 700, 900, true),
        ],
        ..Default::default()
    }];

    // Valid resolved `any_of` passes structure, publication, and child validation.
    let mut valid_any = base.clone();
    valid_any.requirements = vec![Requirement {
        port: "y".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "y".to_string(),
                site_keys: vec!["left".to_string(), "right".to_string(), "opt".to_string()],
                resolved_connects: vec![ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["left".to_string(), "right".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ))),
        ..Default::default()
    }];
    validate_structure(&valid_any).expect("valid resolved any_of whole_forward");
    let rep_valid = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: valid_any.identity.clone(),
        passed: true,
        checked: true,
        candidate_digest: interface_digest(&valid_any),
        summary: "ok".to_string(),
        ..Default::default()
    };
    validate_for_publication(&valid_any, &rep_valid, &tree, &pdk_digest, None)
        .expect("resolved whole_forward passes publication gate");
    let exp_valid = expected_identity_of(&valid_any).unwrap();
    validate_child_interface(&valid_any, &tree, &exp_valid, Some(&pdk_digest))
        .expect("resolved whole_forward passes child validation");

    // Empty `resolved_connects` passes `validate_structure` (authored pre-emission)
    // but is rejected by both `validate_for_publication` and `validate_child_interface`.
    let mut unresolved = base.clone();
    unresolved.requirements = vec![Requirement {
        port: "y".to_string(),
        kind: Some(requirement::Kind::WholeForward(Box::new(
            WholeForwardRequirement {
                instance: "X1".to_string(),
                child_port: "y".to_string(),
                site_keys: vec!["left".to_string(), "right".to_string(), "opt".to_string()],
                ..Default::default()
            },
        ))),
        ..Default::default()
    }];
    validate_structure(&unresolved).expect("authored pre-emission whole_forward");
    let rep_unres = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: unresolved.identity.clone(),
        passed: true,
        checked: true,
        candidate_digest: interface_digest(&unresolved),
        summary: "ok".to_string(),
        ..Default::default()
    };
    let pub_err =
        validate_for_publication(&unresolved, &rep_unres, &tree, &pdk_digest, None).unwrap_err();
    assert!(
        pub_err.to_string().contains("resolved_connects"),
        "{pub_err}"
    );
    let exp_unres = expected_identity_of(&unresolved).unwrap();
    let child_err =
        validate_child_interface(&unresolved, &tree, &exp_unres, Some(&pdk_digest)).unwrap_err();
    assert!(
        child_err.to_string().contains("resolved_connects"),
        "{child_err}"
    );

    // Invalid resolved_connects: referencing optional site, leaving an active site
    // uncovered, or listing redundant choices are all rejected by `validate_structure`.
    for (label, bad_connects) in [
        (
            "optional_site",
            vec![ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                site_keys: vec!["left".to_string(), "opt".to_string()],
                ..Default::default()
            }],
        ),
        (
            "uncovered_active",
            vec![ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: vec!["left".to_string()],
                ..Default::default()
            }],
        ),
        (
            "redundant_choices",
            vec![
                ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                    site_keys: vec!["left".to_string()],
                    ..Default::default()
                },
                ConnectRequirement {
                    form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
                    site_keys: vec!["left".to_string(), "right".to_string()],
                    ..Default::default()
                },
            ],
        ),
    ] {
        let mut bad = base.clone();
        bad.requirements = vec![Requirement {
            port: "y".to_string(),
            kind: Some(requirement::Kind::WholeForward(Box::new(
                WholeForwardRequirement {
                    instance: "X1".to_string(),
                    child_port: "y".to_string(),
                    site_keys: vec!["left".to_string(), "right".to_string(), "opt".to_string()],
                    resolved_connects: bad_connects,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }];
        assert!(
            validate_structure(&bad).is_err(),
            "{label}: invalid resolved_connects must be rejected"
        );
    }
}

#[test]
fn validate_for_publication_accepts_net_and_per_choice_coverage_entries() {
    use physical_interface_rust_proto::ledare::ComponentPath;

    let tree = make_drawn_tree("cmp", "gf180mcuD", 400);
    let iface = make_checked_interface(&tree, "@@//blocks/cmp:cmp");
    let pdk_digest = iface.identity.as_option().unwrap().pdk_rules_digest.clone();
    let report = InterfaceReport {
        format_version: FORMAT_VERSION,
        semantics_version: SEMANTICS_VERSION,
        identity: iface.identity.clone(),
        passed: true,
        checked: true,
        candidate_digest: interface_digest(&iface),
        summary: "ok".to_string(),
        entries: vec![
            InterfaceCheckEntry {
                key: "external_wiring:net:vdd".to_string(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                port: "vdd".to_string(),
                covering_requirements: vec!["port(\"vdd\")".to_string()],
                component_paths: vec![ComponentPath {
                    nodes: vec!["wire:bus:m4".to_string(), "site:XL.vdd:left@m3".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:coverage:vdd:0".to_string(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                occurrence_path: "XL".to_string(),
                port: "vdd".to_string(),
                required_declaration: "XL.vdd requires any_of [\"left\", \"bus\"]".to_string(),
                covering_requirements: vec!["port(\"vdd\")".to_string()],
                component_paths: vec![ComponentPath {
                    nodes: vec!["wire:bus:m4".to_string(), "site:XL.vdd:left@m3".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            },
            InterfaceCheckEntry {
                key: "external_wiring:coverage:vdd:1".to_string(),
                kind: EnumValue::from(InterfaceCheckEntryKind::INTERFACE_CHECK_ENTRY_REQUIREMENT),
                status: EnumValue::from(
                    InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT,
                ),
                occurrence_path: "XL".to_string(),
                port: "vdd".to_string(),
                required_declaration: "XL.vdd requires any_of [\"left\", \"right\"]".to_string(),
                covering_requirements: vec!["port(\"vdd\")".to_string()],
                component_paths: vec![ComponentPath {
                    nodes: vec!["wire:bus:m4".to_string(), "site:XL.vdd:left@m3".to_string()],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    validate_for_publication(&iface, &report, &tree, &pdk_digest, None)
        .expect("report with both net summary and per-choice coverage entries must publish");
}

#[test]
fn maximal_rectangles_exhaustive_three_by_three_grid_parity() {
    // All 511 nonempty subsets of a 3x3 unit grid x all 36 positive-area grid
    // rectangles = 18,396 containment comparisons against Region::contains_rect.
    let mut grid_rects = Vec::with_capacity(36);
    for x0 in 0..3 {
        for x1 in (x0 + 1)..=3 {
            for y0 in 0..3 {
                for y1 in (y0 + 1)..=3 {
                    grid_rects.push(rect(x0 * 100, y0 * 100, x1 * 100, y1 * 100));
                }
            }
        }
    }
    assert_eq!(grid_rects.len(), 36);

    let mut comparisons = 0usize;
    for mask in 1u32..(1u32 << 9) {
        let mut cells = Vec::new();
        for cell in 0..9 {
            if (mask & (1 << cell)) != 0 {
                let cx = (cell % 3) as i64;
                let cy = (cell / 3) as i64;
                cells.push(rect(cx * 100, cy * 100, (cx + 1) * 100, (cy + 1) * 100));
            }
        }
        let region = Region::from_rects(cells).expect("non-empty subset");
        let cover = region.maximal_rectangles();
        assert!(!cover.is_empty(), "mask {mask:#x}: non-empty cover");

        // Deterministic sort order and strict inclusion maximality: no two
        // emitted rectangles may contain one another, and every emitted
        // rectangle must lie inside the region.
        for (i, a) in cover.iter().enumerate() {
            assert!(
                region.contains_rect(a),
                "mask {mask:#x}: maximal rect {a:?} not contained in region"
            );
            if i > 0 {
                let prev = cover[i - 1];
                assert!(
                    (prev.x0, prev.y0, prev.x1, prev.y1) < (a.x0, a.y0, a.x1, a.y1),
                    "mask {mask:#x}: cover not strictly sorted"
                );
            }
            for (j, b) in cover.iter().enumerate() {
                if i != j {
                    let a_in_b = b.x0 <= a.x0 && a.x1 <= b.x1 && b.y0 <= a.y0 && a.y1 <= b.y1;
                    assert!(!a_in_b, "mask {mask:#x}: {a:?} strictly contained in {b:?}");
                }
            }
        }

        // Exact containment parity for every positive-area grid rectangle.
        for q in &grid_rects {
            let direct = region.contains_rect(q);
            let via_cover = cover
                .iter()
                .any(|m| m.x0 <= q.x0 && q.x1 <= m.x1 && m.y0 <= q.y0 && q.y1 <= m.y1);
            assert_eq!(
                via_cover, direct,
                "mask {mask:#x}, query {q:?}: cover parity mismatch"
            );
            comparisons += 1;
        }
    }
    assert_eq!(comparisons, 511 * 36);
}

#[test]
fn maximal_rectangles_shapes_and_eight_orientation_invariance() {
    // Empty and rectangular fast-paths.
    assert!(Region::empty().maximal_rectangles().is_empty());
    let single = Region::from_rects([rect(10, 20, 110, 220)]).unwrap();
    assert_eq!(single.maximal_rectangles(), vec![rect(10, 20, 110, 220)]);

    // L-shape: 2 overlapping maximal rectangles.
    let l_shape = Region::from_rects([rect(0, 0, 100, 400), rect(0, 0, 300, 100)]).unwrap();
    assert_eq!(
        l_shape.maximal_rectangles(),
        vec![rect(0, 0, 100, 400), rect(0, 0, 300, 100)]
    );

    // Inverted-U (e.g. OTA tail/output shape): 3 maximal rectangles (left leg,
    // top crossbar, right leg).
    let inverted_u = Region::from_rects([
        rect(0, 0, 230, 715),
        rect(0, 485, 3270, 715),
        rect(3040, 0, 3270, 715),
    ])
    .unwrap();
    assert_eq!(
        inverted_u.maximal_rectangles(),
        vec![
            rect(0, 0, 230, 715),
            rect(0, 485, 3270, 715),
            rect(3040, 0, 3270, 715),
        ]
    );

    // Plus shape: horizontal arm + vertical arm (2 maximal rectangles).
    let plus = Region::from_rects([rect(0, 200, 600, 400), rect(200, 0, 400, 600)]).unwrap();
    assert_eq!(
        plus.maximal_rectangles(),
        vec![rect(0, 200, 600, 400), rect(200, 0, 400, 600)]
    );

    // Notched box (rectangle [0, 500] x [0, 400] with top-middle notch [200, 300] x [250, 400]):
    // 3 maximal rectangles (left wing, bottom bar, right wing).
    let notched = Region::from_rects([
        rect(0, 0, 200, 400),
        rect(0, 0, 500, 250),
        rect(300, 0, 500, 400),
    ])
    .unwrap();
    assert_eq!(
        notched.maximal_rectangles(),
        vec![
            rect(0, 0, 200, 400),
            rect(0, 0, 500, 250),
            rect(300, 0, 500, 400),
        ]
    );

    // Transform invariance across all 8 orthogonal orientations: maximal
    // rectangles of transformed region equal transformed maximal rectangles
    // of original region, up to canonical sort order.
    for shape in [&l_shape, &inverted_u, &plus, &notched] {
        let base_cover = shape.maximal_rectangles();
        for tf in all_eight_orientations(750, -320) {
            let moved = shape.transform(&tf).unwrap();
            let moved_cover = moved.maximal_rectangles();
            let mut expected: Vec<Rect> = base_cover
                .iter()
                .map(|r| tf.checked_rect(r).unwrap())
                .collect();
            expected.sort_unstable_by_key(|r| (r.x0, r.y0, r.x1, r.y1));
            assert_eq!(moved_cover, expected, "invariance failed for {tf:?}");
        }
    }

    // Reflection equivalence independent of crossbar subdivision and failure on missing leg.
    let split_u = Region::from_rects([
        rect(0, 0, 230, 715),
        rect(0, 485, 1500, 715),
        rect(1500, 485, 3270, 715),
        rect(3040, 0, 3270, 715),
    ])
    .unwrap();
    assert_eq!(inverted_u.reflect(Some(3270), None).unwrap(), split_u);
    let missing_leg = Region::from_rects([rect(0, 0, 230, 715), rect(0, 485, 3270, 715)]).unwrap();
    assert_eq!(missing_leg.bounds(), inverted_u.bounds());
    assert_ne!(inverted_u.reflect(Some(3270), None).unwrap(), missing_leg);
}

#[test]
fn complement_in_c_shape_and_ring_discovers_interior_cavities() {
    let c_shape = Region::from_rects([
        rect(0, 0, 440, 3000),
        rect(0, 2560, 3000, 3000),
        rect(0, 0, 3000, 440),
    ])
    .unwrap();
    let outer = rect(-1, -1, 3001, 3001);
    let comp = c_shape.complement_in(&outer);
    assert!(comp.intersect(&c_shape).is_empty());
    assert_eq!(comp.union(&c_shape), Region::from_rects([outer]).unwrap());
    let rects = comp.maximal_rectangles();
    assert!(
        rects.contains(&rect(440, 440, 3001, 2560)),
        "C-shape complement must include interior cavity rect, got {rects:?}"
    );
    assert!(rects.contains(&rect(-1, -1, 3001, 0)));
    assert!(rects.contains(&rect(-1, 3000, 3001, 3001)));

    let ring = Region::from_rects([
        rect(0, 0, 440, 3000),
        rect(2560, 0, 3000, 3000),
        rect(0, 0, 3000, 440),
        rect(0, 2560, 3000, 3000),
    ])
    .unwrap();
    let ring_comp = ring.complement_in(&outer);
    assert!(ring_comp.intersect(&ring).is_empty());
    assert_eq!(ring_comp.union(&ring), Region::from_rects([outer]).unwrap());
    let ring_rects = ring_comp.maximal_rectangles();
    assert!(
        ring_rects.contains(&rect(440, 440, 2560, 2560)),
        "Ring complement must include interior hole rect, got {ring_rects:?}"
    );
}
