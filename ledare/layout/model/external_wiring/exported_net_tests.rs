// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Coverage of a published net's choices, whether its port can be left open,
//! and `no_connect()`.

use std::collections::BTreeSet;

use buffa::EnumValue;
use geometry::Transform;
use physical_interface_rust_proto::ledare::{
    ConnectForm, ConnectRequirement, InterfaceCheckEntry, InterfaceCheckStatus, PhysicalInterface,
    Requirement, Site, requirement,
};

use crate::testing::{
    ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, mk_whole_forward, test_pdk,
};
use crate::{ExternalWiringInput, ExternalWiringResult, PlacedChildInput, check_external_wiring};

#[test]
fn partial_ground_export_counterexample_bridged_pass_and_bank_all_sites() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child requires both `left` and `right` on `vss`.
    let child = mk_iface(
        vec![mk_port(
            "vss",
            false,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let module = mk_module(&["vss"], &[("X1", &[("vss", "vss")])]);

    // Wrapper exports `A` (at left) and `B` (at right) under `any_of = ["A", "B"]`
    // WITHOUT an internal bridge -> FAILS with concrete counterexample `[vss:A]` / `X1.vss:right`!
    let parent_any = mk_iface(
        vec![mk_port(
            "vss",
            false,
            vec![
                mk_site(
                    "A",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "vss", "left")],
                ),
                mk_site(
                    "B",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "vss", "right")],
                ),
            ],
        )],
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["A", "B"],
        )],
    );
    let (tree_empty, db_empty) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res.passed);
    assert_eq!(res.derived_can_leave_open.get("vss"), Some(&false));
    let ce = res
        .entries
        .iter()
        .find_map(|e| e.counterexample.as_option())
        .expect("must emit counterexample");
    assert!(!ce.connected_sites.is_empty());
    assert!(!ce.unfed_branches.is_empty());
    assert!(ce.description.contains("X1.vss"));
    assert!(ce.description.contains("any_of"));

    // Strengthening wrapper policy to `all_of = ["A", "B"]` -> PASSES, and
    // `can_leave_open` remains `false` (still depends on next parent!).
    let parent_all = mk_iface(
        parent_any.ports.clone(),
        vec![mk_connect(
            "vss",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["A", "B"],
        )],
    );
    let res_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_all,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_all.passed,
        "all_of [A, B] must pass: {:?}",
        res_all.entries
    );
    assert_eq!(res_all.derived_can_leave_open.get("vss"), Some(&false));

    // Bridging `left` and `right` on parent metal -> now `any_of = ["A", "B"]` PASSES
    // AND `can_leave_open` becomes `true`!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "vss", (0, 0, 800, 300));
    let (tree_bridged, db_bridged) = pb.finish();
    let res_bridged = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any,
        tree: &tree_bridged,
        pdk: &pdk,
        drawing_bindings: &db_bridged,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_bridged.passed,
        "bridged any_of must pass: {:?}",
        res_bridged.entries
    );
    assert_eq!(res_bridged.derived_can_leave_open.get("vss"), Some(&true));

    // Bank with 8 bits (one choice per bit via `all_of`): fast singleton index.
    let bit_keys: Vec<String> = (0..8).map(|i| format!("b{i}")).collect();
    let child_sites: Vec<Site> = (0..8)
        .map(|i| {
            mk_site(
                &bit_keys[i],
                "m2",
                &[(i as i64 * 400, 0, i as i64 * 400 + 200, 300)],
                false,
                vec![],
            )
        })
        .collect();
    let child_bank = mk_iface(
        vec![mk_port("bus", false, child_sites)],
        vec![Requirement {
            port: "bus".to_string(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: bit_keys.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let parent_bank_sites: Vec<Site> = (0..8)
        .map(|i| {
            mk_site(
                &bit_keys[i],
                "m2",
                &[(i as i64 * 400, 0, i as i64 * 400 + 200, 300)],
                false,
                vec![("X1", "bus", &bit_keys[i])],
            )
        })
        .collect();
    let parent_bank = mk_iface(
        vec![mk_port("bus", false, parent_bank_sites)],
        vec![Requirement {
            port: "bus".to_string(),
            kind: Some(requirement::Kind::Connect(Box::new(ConnectRequirement {
                form: EnumValue::from(ConnectForm::CONNECT_FORM_ALL_OF),
                site_keys: bit_keys.clone(),
                ..Default::default()
            }))),
            ..Default::default()
        }],
    );
    let res_bank = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_bank,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["bus"], &[("X1", &[("bus", "bus")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_bank,
        }],
    });
    assert!(
        res_bank.passed,
        "8-bit bank must pass: {:?}",
        res_bank.entries
    );
}

#[test]
fn can_leave_open_through_two_forwards_stranding_receiver_and_no_connect_enforcement() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Leaf output `out` has two required sites `a` and `b` connected locally inside
    // leaf -> derived `can_leave_open = true`.
    let mut pb_leaf = ParentBuilder::default();
    pb_leaf.add_terminal("drv", &["M1.d"], "m2", "out", (0, 0, 200, 300));
    pb_leaf.add_wire("m2", "out", (0, 0, 800, 300));
    let (tree_leaf, db_leaf) = pb_leaf.finish();
    let mut leaf = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site("a", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("b", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "out",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let res_leaf = check_external_wiring(&ExternalWiringInput {
        candidate: &leaf,
        tree: &tree_leaf,
        pdk: &pdk,
        drawing_bindings: &db_leaf,
        top_module: &mk_module(&["out"], &[]),
        open_pins: &BTreeSet::new(),
        placed_children: &[],
    });
    assert!(res_leaf.passed);
    assert_eq!(res_leaf.derived_can_leave_open.get("out"), Some(&true));
    leaf.ports[0].can_leave_open = true;

    // Wrapper 1 forwards `X1.out` transparently via `WholeForward` -> inherits
    // `can_leave_open = true` even without a parent strap joining `a` and `b`!
    let (tree_empty, db_empty) = ParentBuilder::default().finish();
    let mut w1 = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "out", "a")],
                ),
                mk_site(
                    "b",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "out", "b")],
                ),
            ],
        )],
        vec![mk_whole_forward("out", "X1", "out", &["a", "b"])],
    );
    let res_w1 = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["out"], &[("X1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &leaf,
        }],
    });
    assert!(
        res_w1.passed,
        "wrapper 1 whole forward must pass: {:?}",
        res_w1.entries
    );
    assert_eq!(res_w1.derived_can_leave_open.get("out"), Some(&true));
    w1.ports[0].can_leave_open = true;

    // Wrapper 2 forwards `W1.out` transparently a second time -> STILL inherits
    // `can_leave_open = true`!
    let mut w2 = mk_iface(
        vec![mk_port(
            "out",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("W1", "out", "a")],
                ),
                mk_site(
                    "b",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("W1", "out", "b")],
                ),
            ],
        )],
        vec![mk_whole_forward("out", "W1", "out", &["a", "b"])],
    );
    let res_w2 = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["out"], &[("W1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1,
        }],
    });
    assert!(res_w2.passed);
    assert_eq!(res_w2.derived_can_leave_open.get("out"), Some(&true));
    w2.ports[0].can_leave_open = true;

    // Grandparent leaves `W2.out` open via `no_connect()` -> PASSES (`DELIBERATELY_UNUSED`)!
    let mut open_w2 = BTreeSet::new();
    open_w2.insert(("W2".to_string(), "out".to_string()));
    let res_gp_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&[], &[("W2", &[("out", "W2.out")])]),
        open_pins: &open_w2,
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_ok.passed,
        "no_connect() on can_leave_open=true must pass: {:?}",
        res_gp_ok.entries
    );
    assert!(res_gp_ok.entries.iter().any(|e| {
        e.status
            == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_DELIBERATELY_UNUSED)
    }));

    // Now add a local receiver (`M1.g`) in Wrapper 1 on branch `a` only:
    // the sole-child-pin shortcut NO LONGER applies -> `can_leave_open = false`!
    let mut pb_rx = ParentBuilder::default();
    pb_rx.add_terminal("rx", &["M1.g"], "m2", "out", (0, 0, 200, 300));
    let (tree_rx, db_rx) = pb_rx.finish();
    let res_w1_rx = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_rx,
        pdk: &pdk,
        drawing_bindings: &db_rx,
        top_module: &mk_module(&["out"], &[("X1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &leaf,
        }],
    });
    assert!(
        res_w1_rx.passed,
        "connected use remains valid: {:?}",
        res_w1_rx.entries
    );
    assert_eq!(
        res_w1_rx.derived_can_leave_open.get("out"),
        Some(&false),
        "adding a local receiver without strapping both sites sets can_leave_open=false"
    );

    // Leaving that wrapper port (`can_leave_open = false`) open via `no_connect()`
    // in the grandparent MUST BE REJECTED!
    let mut w1_needs_parent = w1.clone();
    w1_needs_parent.ports[0].can_leave_open = false;
    let mut open_w1 = BTreeSet::new();
    open_w1.insert(("W1".to_string(), "out".to_string()));
    let res_gp_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&[], &[("W1", &[("out", "W1.out")])]),
        open_pins: &open_w1,
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1_needs_parent,
        }],
    });
    assert!(
        !res_gp_bad.passed,
        "no_connect() on can_leave_open=false must fail"
    );
    assert!(res_gp_bad.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.diagnostics.iter().any(|d| d.rule == "no_connect")
    }));

    // Conversely, a lone strap joining both sites of `W1` (which has
    // `can_leave_open = false`) on an exported port derives `can_leave_open = true`
    // because the open test deliberately omits the distinct-endpoint test!
    let mut pb_strap = ParentBuilder::default();
    pb_strap.add_wire("m2", "out", (0, 0, 800, 300));
    let (tree_strap, db_strap) = pb_strap.finish();
    let res_strapped = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_strap,
        pdk: &pdk,
        drawing_bindings: &db_strap,
        top_module: &mk_module(&["out"], &[("W1", &[("out", "out")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1_needs_parent,
        }],
    });
    assert!(res_strapped.passed);
    assert_eq!(res_strapped.derived_can_leave_open.get("out"), Some(&true));
}

#[test]
fn whole_forward_preserves_any_of_and_all_of_choices_across_hierarchy() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();
    let (tree_empty, db_empty) = ParentBuilder::default().finish();

    let apply_resolved = |iface: &mut PhysicalInterface, res: &ExternalWiringResult| {
        for port in &mut iface.ports {
            if let Some(&open) = res.derived_can_leave_open.get(&port.name) {
                port.can_leave_open = open;
            }
        }
        for req in &mut iface.requirements {
            if let Some(requirement::Kind::WholeForward(fwd)) = &mut req.kind
                && let Some(resolved) = res.resolved_whole_forwards.get(&req.port)
            {
                fwd.resolved_connects = resolved.clone();
            }
        }
    };

    // 1. Child with `any_of = ["left", "right"]` forwarded through two nested
    //    transparent `WholeForward` wrappers into a grandparent.
    let child_any = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );

    let mut w1 = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site(
                    "left",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "y", "left")],
                ),
                mk_site(
                    "right",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("X1", "y", "right")],
                ),
            ],
        )],
        vec![mk_whole_forward("y", "X1", "y", &["left", "right"])],
    );
    let res_w1 = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(res_w1.passed, "wrapper 1 must pass: {:?}", res_w1.entries);
    assert_eq!(
        res_w1.resolved_whole_forwards.get("y"),
        Some(&vec![ConnectRequirement {
            form: EnumValue::from(ConnectForm::CONNECT_FORM_ANY_OF),
            site_keys: vec!["left".to_string(), "right".to_string()],
            ..Default::default()
        }])
    );
    apply_resolved(&mut w1, &res_w1);

    let mut w2 = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site(
                    "left",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("W1", "y", "left")],
                ),
                mk_site(
                    "right",
                    "m2",
                    &[(600, 0, 800, 300)],
                    false,
                    vec![("W1", "y", "right")],
                ),
            ],
        )],
        vec![mk_whole_forward("y", "W1", "y", &["left", "right"])],
    );
    let res_w2 = check_external_wiring(&ExternalWiringInput {
        candidate: &w2,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w1,
        }],
    });
    assert!(res_w2.passed, "wrapper 2 must pass: {:?}", res_w2.entries);
    apply_resolved(&mut w2, &res_w2);

    // Grandparent exporting ONLY `left` -> PASSES!
    let gp_left = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("W2", "y", "left")],
            )],
        )],
        vec![],
    );
    let res_gp_left = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_left,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_left.passed,
        "grandparent feeding only left of whole-forwarded any_of must pass: {:?}",
        res_gp_left.entries
    );

    // Grandparent exporting ONLY `right` -> PASSES!
    let gp_right = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(600, 0, 800, 300)],
                false,
                vec![("W2", "y", "right")],
            )],
        )],
        vec![],
    );
    let res_gp_right = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_right,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        res_gp_right.passed,
        "grandparent feeding only right of whole-forwarded any_of must pass: {:?}",
        res_gp_right.entries
    );

    // Grandparent feeding NEITHER `left` nor `right` -> FAILS!
    let mut pb_neither = ParentBuilder::default();
    pb_neither.add_wire("m2", "y", (1000, 0, 1200, 300));
    let (tree_neither, db_neither) = pb_neither.finish();
    let gp_neither = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site("", "m2", &[(1000, 0, 1200, 300)], false, vec![])],
        )],
        vec![],
    );
    let res_gp_neither = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_neither,
        tree: &tree_neither,
        pdk: &pdk,
        drawing_bindings: &db_neither,
        top_module: &mk_module(&["y"], &[("W2", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W2",
            transform: id_tf,
            interface: &w2,
        }],
    });
    assert!(
        !res_gp_neither.passed,
        "grandparent feeding neither site of whole-forwarded any_of must fail"
    );

    // 2. Wrapper with local load on `left` and `WholeForward` over `any_of`:
    //    unbridged -> wrapper FAILS; bridged -> wrapper PASSES and grandparent
    //    feeding only `right` PASSES.
    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_terminal("rx", &["M1.g"], "m2", "y", (0, 0, 200, 300));
    let (tree_unbr, db_unbr) = pb_unbridged.finish();
    let res_unbr = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_unbr,
        pdk: &pdk,
        drawing_bindings: &db_unbr,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_unbr.passed,
        "unbridged local load on left under any_of whole_forward must fail"
    );

    let mut pb_bridged = ParentBuilder::default();
    pb_bridged.add_terminal("rx", &["M1.g"], "m2", "y", (0, 0, 200, 300));
    pb_bridged.add_wire("m2", "y", (0, 0, 800, 300));
    let (tree_br, db_br) = pb_bridged.finish();
    let res_br = check_external_wiring(&ExternalWiringInput {
        candidate: &w1,
        tree: &tree_br,
        pdk: &pdk,
        drawing_bindings: &db_br,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_br.passed,
        "internally bridged local load under any_of whole_forward must pass: {:?}",
        res_br.entries
    );

    // 3. Control: `all_of` child forwarded via `WholeForward` STILL requires both
    //    sites in the grandparent.
    let child_all = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(600, 0, 800, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mut w_all = mk_iface(
        w1.ports.clone(),
        vec![mk_whole_forward("y", "X1", "y", &["left", "right"])],
    );
    let res_w_all = check_external_wiring(&ExternalWiringInput {
        candidate: &w_all,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("X1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(res_w_all.passed);
    apply_resolved(&mut w_all, &res_w_all);

    let gp_all_left = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 200, 300)],
                false,
                vec![("W1", "y", "left")],
            )],
        )],
        vec![],
    );
    let res_gp_all_left = check_external_wiring(&ExternalWiringInput {
        candidate: &gp_all_left,
        tree: &tree_empty,
        pdk: &pdk,
        drawing_bindings: &db_empty,
        top_module: &mk_module(&["y"], &[("W1", &[("y", "y")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "W1",
            transform: id_tf,
            interface: &w_all,
        }],
    });
    assert!(
        !res_gp_all_left.passed,
        "grandparent feeding only left of whole-forwarded all_of must still fail"
    );
}

#[test]
fn passing_exported_net_preserves_distinct_per_choice_witnesses_and_declarations() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child buffer declaring TWO distinct `any_of` choices on `vdd`:
    //   1. any_of = ["left", "bus"]
    //   2. any_of = ["left", "right"]
    let mk_dual_any_child = |x_off: i64| {
        mk_iface(
            vec![mk_port(
                "vdd",
                false,
                vec![
                    mk_site(
                        "bus",
                        "m4",
                        &[(x_off, 400, x_off + 600, 600)],
                        false,
                        vec![],
                    ),
                    mk_site("left", "m3", &[(x_off, 0, x_off + 200, 300)], false, vec![]),
                    mk_site(
                        "right",
                        "m3",
                        &[(x_off + 400, 0, x_off + 600, 300)],
                        false,
                        vec![],
                    ),
                ],
            )],
            vec![
                mk_connect("vdd", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "bus"]),
                mk_connect("vdd", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "right"]),
            ],
        )
    };

    let child_xl = mk_dual_any_child(0);
    let child_xr = mk_dual_any_child(1000);
    let mod_two = mk_module(
        &["vdd"],
        &[("XL", &[("vdd", "vdd")]), ("XR", &[("vdd", "vdd")])],
    );

    // (a) Single parent `vdd` port wired to `XL.vdd:left` and `XR.vdd:left`:
    //     both `any_of` choices per child pass via `left`, AND all 4 per-choice
    //     witness entries must be preserved alongside `external_wiring:net:vdd`.
    let parent_single = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m3", &[(0, 0, 1200, 300)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_single = ParentBuilder::default();
    let bus_idx = pb_single.add_wire("m3", "vdd", (0, 0, 1200, 300));
    pb_single.db.run_contributions[bus_idx as usize].run_id = "vdd_bus".to_string();
    let (tree_single, db_single) = pb_single.finish();

    let res_single = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_single,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_single,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_xl,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_xr,
            },
        ],
    });
    assert!(
        res_single.passed,
        "connecting XL.left and XR.left satisfies all 4 any_of choices: {:?}",
        res_single.entries
    );
    assert!(
        res_single.entries.iter().any(|e| {
            e.key == "external_wiring:net:vdd"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        }),
        "summary external_wiring:net:vdd entry must remain present"
    );
    let cov_single: Vec<&InterfaceCheckEntry> = res_single
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:coverage:vdd:"))
        .collect();
    assert_eq!(
        cov_single.len(),
        4,
        "expected all 4 per-choice coverage witnesses on passing net, got {cov_single:?}"
    );
    for (inst, decl) in [
        ("XL", "XL.vdd requires any_of [\"left\", \"bus\"]"),
        ("XL", "XL.vdd requires any_of [\"left\", \"right\"]"),
        ("XR", "XR.vdd requires any_of [\"left\", \"bus\"]"),
        ("XR", "XR.vdd requires any_of [\"left\", \"right\"]"),
    ] {
        let entry = cov_single
            .iter()
            .find(|e| e.occurrence_path == inst && e.required_declaration == decl)
            .unwrap_or_else(|| {
                panic!("missing per-choice entry for ({inst}, {decl:?}) in {cov_single:?}")
            });
        assert_eq!(
            entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        );
        assert_eq!(entry.port, "vdd");
        assert_eq!(entry.covering_requirements, vec!["port(\"vdd\")"]);
        assert!(
            entry.component_paths.iter().any(|p| {
                p.nodes
                    == vec![
                        "wire:vdd_bus:m3".to_string(),
                        format!("site:{inst}.vdd:left@m3"),
                    ]
            }),
            "expected witness path to {inst}.vdd:left, got {:?}",
            entry.component_paths
        );
    }

    // (b) Two distinct public choices (`A` reaching `XL.vdd:bus` and `B`
    //     reaching `XL.vdd:right`): each per-choice entry records its own
    //     distinct `covering_requirements` and `component_paths`.
    let mod_one = mk_module(&["vdd"], &[("XL", &[("vdd", "vdd")])]);
    let parent_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("A", "m4", &[(0, 400, 600, 600)], false, vec![]),
                mk_site("B", "m3", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["A"]),
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["B"]),
        ],
    );
    let mut pb_split = ParentBuilder::default();
    let wa = pb_split.add_wire("m4", "vdd", (0, 400, 600, 600));
    pb_split.db.run_contributions[wa as usize].run_id = "feed_a".to_string();
    let wb = pb_split.add_wire("m3", "vdd", (400, 0, 600, 300));
    pb_split.db.run_contributions[wb as usize].run_id = "feed_b".to_string();
    let (tree_split, db_split) = pb_split.finish();

    let res_split = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_split,
        tree: &tree_split,
        pdk: &pdk,
        drawing_bindings: &db_split,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_xl,
        }],
    });
    assert!(
        res_split.passed,
        "A -> XL.bus and B -> XL.right must satisfy both any_of choices: {:?}",
        res_split.entries
    );
    let cov_split: Vec<&InterfaceCheckEntry> = res_split
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:coverage:vdd:"))
        .collect();
    assert_eq!(cov_split.len(), 2);

    let bus_choice = cov_split
        .iter()
        .find(|e| e.required_declaration == "XL.vdd requires any_of [\"left\", \"bus\"]")
        .expect("any_of(left, bus) entry");
    assert_eq!(
        bus_choice.covering_requirements,
        vec!["connect(port(\"vdd\"), all_of = [\"A\"])"]
    );
    assert_eq!(bus_choice.component_paths.len(), 1);
    assert_eq!(
        bus_choice.component_paths[0].nodes,
        vec![
            "wire:feed_a:m4".to_string(),
            "site:XL.vdd:bus@m4".to_string()
        ]
    );

    let right_choice = cov_split
        .iter()
        .find(|e| e.required_declaration == "XL.vdd requires any_of [\"left\", \"right\"]")
        .expect("any_of(left, right) entry");
    assert_eq!(
        right_choice.covering_requirements,
        vec!["connect(port(\"vdd\"), all_of = [\"B\"])"]
    );
    assert_eq!(right_choice.component_paths.len(), 1);
    assert_eq!(
        right_choice.component_paths[0].nodes,
        vec![
            "wire:feed_b:m3".to_string(),
            "site:XL.vdd:right@m3".to_string()
        ]
    );
}

#[test]
fn invalid_optional_export_preserves_valid_coverage_witnesses_and_blocks_invalid_choice() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child X1 exposes three disconnected M2 sites `a`, `b`, `c`.
    let mk_three_site_child = |req_keys: &[&str]| {
        mk_iface(
            vec![mk_port(
                "p",
                false,
                vec![
                    mk_site("a", "m2", &[(0, 0, 200, 300)], false, vec![]),
                    mk_site(
                        "b",
                        "m2",
                        &[(400, 0, 600, 300)],
                        !req_keys.contains(&"b"),
                        vec![],
                    ),
                    mk_site(
                        "c",
                        "m2",
                        &[(600, 0, 800, 300)],
                        !req_keys.contains(&"c"),
                        vec![],
                    ),
                ],
            )],
            vec![mk_connect("p", ConnectForm::CONNECT_FORM_ALL_OF, req_keys)],
        )
    };
    let module = mk_module(&["p"], &[("X1", &[("p", "p")])]);
    let (tree, db) = ParentBuilder::default().finish();

    // (a) Valid required site `a` forwarded cleanly + invalid optional `extra`
    //     combining disconnected sites `b` and `c`: `extra` fails `export_union`,
    //     while required choice `a`'s coverage witness MUST be preserved!
    let child_a_only = mk_three_site_child(&["a"]);
    let parent_opt_bad = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "p", "a")],
                ),
                mk_site(
                    "extra",
                    "m2",
                    &[(400, 0, 800, 300)],
                    true,
                    vec![("X1", "p", "b"), ("X1", "p", "c")],
                ),
            ],
        )],
        vec![mk_connect("p", ConnectForm::CONNECT_FORM_ALL_OF, &["a"])],
    );
    let res_opt = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_opt_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_a_only,
        }],
    });
    assert!(!res_opt.passed);
    let extra_err = res_opt
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:export:p:extra")
        .expect("export violation for invalid optional site `extra`");
    assert_eq!(
        extra_err.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    assert!(
        extra_err
            .diagnostics
            .iter()
            .any(|d| d.rule == "export_union"
                && d.message.contains("X1.p:b")
                && d.message.contains("X1.p:c"))
    );
    let cov_a = res_opt
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:coverage:p:0" && e.site_key == "a")
        .unwrap_or_else(|| {
            panic!(
                "valid coverage witness for required site `a` was suppressed: {:?}",
                res_opt.entries
            )
        });
    assert_eq!(
        cov_a.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
    );
    assert_eq!(
        cov_a.covering_requirements,
        vec!["connect(port(\"p\"), all_of = [\"a\"])".to_string()]
    );
    assert!(!cov_a.component_paths.is_empty());

    // (b) When X1 also requires `b`, `a`'s coverage witness is still preserved
    //     while `b` fails `connect_coverage` alongside `extra`'s `export_union`.
    let child_ab = mk_three_site_child(&["a", "b"]);
    let res_ab = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_opt_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_ab,
        }],
    });
    assert!(!res_ab.passed);
    assert!(
        res_ab
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:export:p:extra"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED))
    );
    assert!(
        res_ab.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:p:")
                && e.site_key == "a"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
                && !e.component_paths.is_empty()
        }),
        "valid coverage witness for `a` must be preserved alongside failed `b` and `extra`: {:?}",
        res_ab.entries
    );
    assert!(
        res_ab.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:p:")
                && e.site_key == "b"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "uncovered required site `b` must fail connect_coverage: {:?}",
        res_ab.entries
    );
    assert!(
        res_ab
            .entries
            .iter()
            .all(|e| e.key != "external_wiring:net:p")
    );

    // (c) An `any_of` public choice containing an invalid export (`any_of = ["a", "bad"]`)
    //     MUST NOT cover `X1.p:a` (the invalid export cannot shrink `any_of` to `["a"]`).
    let parent_any_bad = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![
                mk_site(
                    "a",
                    "m2",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("X1", "p", "a")],
                ),
                mk_site(
                    "bad",
                    "m2",
                    &[(400, 0, 800, 300)],
                    false,
                    vec![("X1", "p", "b"), ("X1", "p", "c")],
                ),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["a", "bad"],
        )],
    );
    let res_any_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_any_bad,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_a_only,
        }],
    });
    assert!(!res_any_bad.passed);
    let cov_any_a = res_any_bad
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:coverage:p:0" && e.site_key == "a")
        .expect("coverage entry for X1.p:a");
    assert_eq!(
        cov_any_a.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "any_of([a, bad]) with invalid `bad` must NOT falsely cover X1.p:a"
    );
    assert_eq!(
        cov_any_a
            .counterexample
            .as_option()
            .expect("counterexample")
            .connected_sites,
        vec!["p:bad".to_string()]
    );
}
