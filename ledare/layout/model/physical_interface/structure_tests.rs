// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::MessageField;
use cell_box::bbox;
use physical_interface_rust_proto::ledare::{
    ConnectRequirement, InterfacePort, MatingEnd, Requirement, RequirementOrigin, SiteOrigin,
};

use super::*;
use crate::testing::{make_checked_interface, make_drawn_tree};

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
