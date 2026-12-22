// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! One common component and two distinct endpoints on a net inside the parent.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::Transform;
use physical_interface_rust_proto::ledare::{
    ConnectForm, InterfaceCheckEntry, InterfaceCheckStatus,
};

use crate::testing::{ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, test_pdk};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn through_site_feedback_isolated_strap_and_isolated_sibling_branch() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Two separate loads (M1.g and M2.g) on opposite ends of a through site -> PASSES!
    let child_through = mk_iface(
        vec![mk_port(
            "s",
            true,
            vec![mk_site("", "m2", &[(0, 0, 1000, 300)], false, vec![])],
        )],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_terminal("t1", &["M1.g"], "m2", "sig", (-200, 0, 100, 300));
    pb.add_terminal("t2", &["M2.g"], "m2", "sig", (900, 0, 1200, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("s", "sig")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_through,
        }],
    });
    assert!(
        res.passed,
        "two loads bridged through one site must pass: {:?}",
        res.entries
    );

    // (b) Feedback on one occurrence (X.out -> X.inn) on an internal net -> PASSES!
    let child_fb = mk_iface(
        vec![
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
            ),
            mk_port(
                "inn",
                true,
                vec![mk_site("", "m2", &[(600, 0, 900, 300)], false, vec![])],
            ),
        ],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "fb", (0, 0, 900, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("out", "fb"), ("inn", "fb")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_fb,
        }],
    });
    assert!(
        res.passed,
        "feedback X.out -> X.inn must pass without a third endpoint: {:?}",
        res.entries
    );

    // (c) Lone strap joining two required sites of ONE pin on an internal net -> FAILS
    //     distinct_endpoint check!
    let child_busy = mk_iface(
        vec![mk_port(
            "busy",
            false,
            vec![
                mk_site("top", "m2", &[(0, 400, 300, 700)], false, vec![]),
                mk_site("bot", "m2", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "busy",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["top", "bot"],
        )],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "n_busy", (0, 0, 300, 700));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(&[], &[("X1", &[("busy", "n_busy")])]),
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_busy,
        }],
    });
    assert!(
        !res.passed,
        "lone strap on one pin on an internal net must fail"
    );
    assert!(
        res.entries
            .iter()
            .any(|e| { e.diagnostics.iter().any(|d| d.rule == "distinct_endpoint") })
    );

    // (d) Two siblings with isolated lower branch: X1.top & X2.top tied to receiver,
    //     X1.bot tied ONLY to X2.bot -> FAILS (not on one common network)!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "n_busy", (0, 400, 900, 700)); // joins X1.top and X2.top
    pb.add_terminal("rx", &["M1.g"], "m2", "n_busy", (800, 400, 1100, 700));
    pb.add_wire("m2", "n_busy", (0, 0, 900, 300)); // isolated strap between X1.bot and X2.bot!
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mk_module(
            &[],
            &[("X1", &[("busy", "n_busy")]), ("X2", &[("busy", "n_busy")])],
        ),
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_busy,
            },
            PlacedChildInput {
                instance: "X2",
                transform: Transform::checked(600, 0, 0, false).unwrap(),
                interface: &child_busy,
            },
        ],
    });
    assert!(!res.passed, "isolated sibling lower branch must fail");
}

#[test]
fn internal_net_preserves_per_choice_witnesses_and_reports_only_unfed_branches() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let mk_three_site_child = |second_choice: &[&str]| {
        mk_iface(
            vec![mk_port(
                "y",
                false,
                vec![
                    mk_site("bus", "m4", &[(0, 600, 900, 800)], false, vec![]),
                    mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                    mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
                ],
            )],
            vec![
                mk_connect("y", ConnectForm::CONNECT_FORM_ANY_OF, &["left", "bus"]),
                mk_connect("y", ConnectForm::CONNECT_FORM_ANY_OF, second_choice),
            ],
        )
    };

    let mk_loc = |line: u32| SourceLocation {
        file: "internal_choice.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Parent wires `XL.y:left` on internal (non-exported) net `yl` to `MP.g`
    // and `MN.g`, leaving `XL.y:right` and `XL.y:bus` disconnected.
    let build_parent_left_to_rx = || {
        let mut pb = ParentBuilder::default();
        let w_m3 = pb.add_wire("m3", "yl", (0, 0, 300, 500));
        pb.db.run_contributions[w_m3 as usize].run_id = "s_yl_m3".to_string();
        pb.add_via_pad("v_yl", "m1", "yl", (0, 300, 300, 500));
        pb.add_via_cut("v_yl", "via1", "yl", (100, 350, 200, 450));
        pb.add_via_pad("v_yl", "m2", "yl", (0, 300, 300, 500));
        pb.add_via_cut("v_yl", "via2", "yl", (100, 350, 200, 450));
        pb.add_via_pad("v_yl", "m3", "yl", (0, 300, 300, 500));
        let w_m1 = pb.add_wire("m1", "yl", (0, 300, 900, 500));
        pb.db.run_contributions[w_m1 as usize].run_id = "s_yl_m1".to_string();
        pb.add_terminal("t:mp", &["MP.g"], "poly", "yl", (400, 300, 600, 500));
        pb.add_via_cut("c_mp", "contact", "yl", (450, 350, 550, 450));
        pb.db.terminal_pieces.last_mut().unwrap().owner = "pmos".to_string();
        pb.add_terminal("t:mn", &["MN.g"], "poly", "yl", (700, 300, 900, 500));
        pb.add_via_cut("c_mn", "contact", "yl", (750, 350, 850, 450));
        pb.db.terminal_pieces.last_mut().unwrap().owner = "nmos".to_string();
        let (tree, mut db) = pb.finish();
        db.source_handles.push(SourceHandle {
            handle: "XL".to_string(),
            kind: "instance".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(94)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "pmos".to_string(),
            kind: "row".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(15)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "nmos".to_string(),
            kind: "row".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(16)),
            ..Default::default()
        });
        (tree, db)
    };

    let parent_empty = mk_iface(vec![], vec![]);
    let mod_internal = mk_module(&[], &[("XL", &[("y", "yl")])]);

    // (a) Passing internal net: choices `["left", "bus"]` and `["left", "right"]`
    //     both satisfied via `left` -> both child requirement entries appear
    //     independently alongside `external_wiring:internal:yl`.
    let child_pass = mk_three_site_child(&["left", "right"]);
    let (tree_pass, db_pass) = build_parent_left_to_rx();
    let res_pass = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_pass,
        pdk: &pdk,
        drawing_bindings: &db_pass,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_pass,
        }],
    });
    assert!(
        res_pass.passed,
        "internal net wiring XL.y:left to MP.g and MN.g must pass: {:?}",
        res_pass.entries
    );
    let summary_pass = res_pass
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("missing external_wiring:internal:yl");
    assert_eq!(
        summary_pass.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(
        summary_pass
            .component_paths
            .iter()
            .all(|p| p.nodes.len() >= 2),
        "summary paths must not contain trivial 1-node self-paths: {:?}",
        summary_pass.component_paths
    );

    let per_choice_pass: Vec<&InterfaceCheckEntry> = res_pass
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(
        per_choice_pass.len(),
        4,
        "expected 2 child choices + 2 terminal pieces on passing internal net, got {per_choice_pass:?}"
    );
    for expected_decl in [
        "XL.y requires any_of [\"left\", \"bus\"]",
        "XL.y requires any_of [\"left\", \"right\"]",
    ] {
        let entry = per_choice_pass
            .iter()
            .find(|e| e.occurrence_path == "XL" && e.required_declaration == expected_decl)
            .unwrap_or_else(|| {
                panic!("missing passing internal_choice entry for `{expected_decl}` in {per_choice_pass:?}")
            });
        assert_eq!(
            entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
        );
        assert_eq!(entry.port, "yl");
        assert!(entry.site_key.is_empty());
        assert!(
            entry.covering_requirements.is_empty(),
            "internal net witnesses must have empty covering_requirements"
        );
        assert!(
            !entry.attachment_events.is_empty(),
            "internal choice witness must carry attachment_events"
        );
        assert!(
            entry.component_paths.iter().any(|p| {
                p.nodes.first().map(String::as_str) == Some("site:XL.y:left@m3")
                    && p.nodes.len() >= 2
            }),
            "expected non-trivial path from site:XL.y:left@m3 to receiver, got {:?}",
            entry.component_paths
        );
    }

    // (b) Failing internal net: second choice is `["right", "bus"]` (unfed while
    //     `XL.y:left`, `MP.g`, and `MN.g` share the main component).
    let child_fail = mk_three_site_child(&["right", "bus"]);
    let (tree_fail, db_fail) = build_parent_left_to_rx();
    let res_fail = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_fail,
        pdk: &pdk,
        drawing_bindings: &db_fail,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_fail,
        }],
    });
    assert!(
        !res_fail.passed,
        "unfed any_of([right, bus]) on internal net must fail"
    );

    let summary_fail = res_fail
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("missing failed external_wiring:internal:yl");
    assert_eq!(
        summary_fail.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let summary_ce = summary_fail
        .counterexample
        .as_option()
        .expect("summary counterexample");
    assert_eq!(
        summary_ce.unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
        "unfed_branches must exclude connected group (XL.y:left, MP.g, MN.g) and never duplicate XL.y:bus"
    );
    assert!(
        summary_ce.connected_sites.iter().any(|s| s == "XL.y:left")
            && summary_ce
                .connected_sites
                .iter()
                .any(|s| s.contains("MP.g"))
            && summary_ce
                .connected_sites
                .iter()
                .any(|s| s.contains("MN.g")),
        "connected_sites must capture the main connected component: {:?}",
        summary_ce.connected_sites
    );

    let per_choice_fail: Vec<&InterfaceCheckEntry> = res_fail
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(per_choice_fail.len(), 4);

    let sat_choice = per_choice_fail
        .iter()
        .find(|e| e.required_declaration == "XL.y requires any_of [\"left\", \"bus\"]")
        .expect("satisfied any_of(left, bus) choice");
    assert_eq!(
        sat_choice.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(sat_choice.counterexample.as_option().is_none());
    assert!(sat_choice.diagnostics.is_empty());
    assert!(
        sat_choice
            .component_paths
            .iter()
            .any(
                |p| p.nodes.first().map(String::as_str) == Some("site:XL.y:left@m3")
                    && p.nodes.len() >= 2
            ),
        "satisfied choice must preserve witness path: {:?}",
        sat_choice.component_paths
    );

    let bad_choice = per_choice_fail
        .iter()
        .find(|e| e.required_declaration == "XL.y requires any_of [\"right\", \"bus\"]")
        .expect("violated any_of(right, bus) choice");
    assert_eq!(
        bad_choice.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let bad_ce = bad_choice
        .counterexample
        .as_option()
        .expect("violated choice counterexample");
    assert_eq!(
        bad_ce.unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()]
    );
    assert!(
        bad_choice
            .diagnostics
            .iter()
            .any(|d| d.rule == "internal_net_connectivity"
                && d.using_location.as_option().map(|l| l.line) == Some(94)),
        "violated choice must carry internal_net_connectivity diagnostic at XL placement: {:?}",
        bad_choice.diagnostics
    );

    for ep in ["MP.g", "MN.g"] {
        let term_entry = per_choice_fail
            .iter()
            .find(|e| e.required_declaration.contains(ep))
            .unwrap_or_else(|| panic!("missing terminal entry for {ep}"));
        assert_eq!(
            term_entry.status.as_known(),
            Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY),
            "connected receiver terminal {ep} must be SATISFIED_LOCALLY"
        );
    }

    // (c) Tie-break: `XL.y:left` + `XR.a` (2 distinct endpoints, 2 choices)
    //     beats isolated `XL.y:bus` (1 endpoint, 2 choices).
    let child_rx = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m3", &[(-600, 0, -300, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two_inst = mk_module(&[], &[("XL", &[("y", "yl")]), ("XR", &[("a", "yl")])]);
    let mut pb_tie = ParentBuilder::default();
    pb_tie.add_wire("m3", "yl", (-600, 0, 300, 300));
    let (tree_tie, db_tie) = pb_tie.finish();
    let res_tie = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_tie,
        pdk: &pdk,
        drawing_bindings: &db_tie,
        top_module: &mod_two_inst,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_fail,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_rx,
            },
        ],
    });
    assert!(!res_tie.passed);
    let tie_summary = res_tie
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .expect("tie summary");
    assert_eq!(
        tie_summary
            .counterexample
            .as_option()
            .expect("tie ce")
            .unfed_branches,
        vec!["XL.y:bus".to_string(), "XL.y:right".to_string()],
        "multi-endpoint group (XL.y:left + XR.a) must beat single-endpoint XL.y:bus"
    );

    // (d) Completely disconnected internal net (`XL.y` and `XR.a` share no
    //     component): neither choice is falsely marked `SATISFIED_LOCALLY`.
    let child_simple = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![mk_site("", "m3", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let (tree_open, db_open) = ParentBuilder::default().finish();
    let res_open = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_open,
        pdk: &pdk,
        drawing_bindings: &db_open,
        top_module: &mod_two_inst,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_simple,
            },
            PlacedChildInput {
                instance: "XR",
                transform: id_tf,
                interface: &child_rx,
            },
        ],
    });
    assert!(!res_open.passed);
    let open_choices: Vec<&InterfaceCheckEntry> = res_open
        .entries
        .iter()
        .filter(|e| e.key.starts_with("external_wiring:internal_choice:yl:"))
        .collect();
    assert_eq!(open_choices.len(), 2);
    assert!(
        open_choices.iter().all(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "completely disconnected endpoints must all be VIOLATED: {open_choices:?}"
    );
    let open_ce = res_open
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:yl")
        .and_then(|e| e.counterexample.as_option())
        .expect("open ce");
    assert!(open_ce.connected_sites.is_empty());
    assert_eq!(
        open_ce.unfed_branches,
        vec!["XL.y".to_string(), "XR.a".to_string()]
    );
}
