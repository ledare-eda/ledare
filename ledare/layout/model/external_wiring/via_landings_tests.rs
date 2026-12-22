// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where a parent via may land: inside one site, on wire and site joined, or on
//! a verified private site; and what a rejected via takes with it.

use std::collections::BTreeSet;

use buffa::{EnumValue, MessageField};
use geometry::Transform;
use physical_interface_rust_proto::ledare::{
    ConnectForm, DrawingBindings, FinishingKind, InterfaceCheckStatus,
};

use crate::testing::{
    ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, reg, test_pdk,
};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn via_landing_single_site_vs_straddle_notch_m2_m3_bridge_and_missing_cut() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Single site on m2 [0, 300]x[0, 300], valid via2 landing (cut [100, 200]^2,
    //     m2 pad [50, 250]x[80, 220], m3 pad + m3 export wire).
    let child_one = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let parent_iface = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m3", &[(0, 0, 400, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["a"], &[("X1", &[("a", "a")])]);

    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 400, 300));
    pb.add_via_pad("v0", "m2", "a", (50, 80, 250, 220));
    pb.add_via_cut("v0", "via2", "a", (100, 100, 200, 200));
    pb.add_via_pad("v0", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_one,
        }],
    });
    assert!(res.passed, "valid via landing must pass: {:?}", res.entries);

    // (b) Via landing straddling TWO adjacent m2 sites (`left` [0, 200]x[0, 300],
    //     `right` [200, 400]x[0, 300]) MUST fail even though their union covers it.
    let child_two = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(200, 0, 400, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "a",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 400, 300));
    pb.add_via_pad("v_straddle", "m2", "a", (100, 80, 300, 220));
    pb.add_via_cut("v_straddle", "via2", "a", (150, 100, 250, 200));
    pb.add_via_pad("v_straddle", "m3", "a", (100, 80, 300, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_two,
        }],
    });
    assert!(!res.passed, "straddling via landing must be rejected");
    assert!(res.entries.iter().any(|e| {
        e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
            && e.diagnostics
                .iter()
                .any(|d| d.rule == "via_landing" && d.message.contains("straddles"))
    }));

    // (c) Via landing spanning a notch of an L-shaped site (overlapping both arms)
    //     MUST fail even when another valid route feeds the site!
    let child_l = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 300, 150), (0, 150, 150, 300), (300, 0, 600, 300)],
                false,
                vec![],
            )],
        )],
        vec![],
    );
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "a", (0, 0, 600, 300));
    // Good via on the right arm [300, 600]x[0, 300]:
    pb.add_via_pad("v_good", "m2", "a", (350, 80, 550, 220));
    pb.add_via_cut("v_good", "via2", "a", (400, 100, 500, 200));
    pb.add_via_pad("v_good", "m3", "a", (350, 80, 550, 220));
    // Bad via spanning the notch [150, 300]x[150, 300]:
    pb.add_via_pad("v_notch", "m2", "a", (80, 80, 260, 260));
    pb.add_via_cut("v_notch", "via2", "a", (120, 120, 220, 220));
    pb.add_via_pad("v_notch", "m3", "a", (80, 80, 260, 260));
    let (tree, db) = pb.finish();
    let parent_wide = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m3", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_wide,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_l,
        }],
    });
    assert!(
        !res.passed,
        "failed requested notch landing must be reported even when another route feeds the site"
    );
    assert!(res.entries.iter().any(|e| {
        e.key.contains("v_notch")
            && e.status == EnumValue::from(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }));

    // (d) Valid m2-m3 bridge via one parent via2 connecting child's m2 site and
    //     overlying m3 site of the SAME pin (`all_of = ["low", "high"]`), exported
    //     only via `low` (or parent wire on m3)!
    let child_stacked = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![
                mk_site("low", "m2", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("high", "m3", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "a",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["low", "high"],
        )],
    );
    let parent_export_low = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 300, 300)],
                false,
                vec![("X1", "a", "low")],
            )],
        )],
        vec![],
    );
    // With actual via2 cut: PASSES (and derives can_leave_open = true!).
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_bridge", "m2", "a", (50, 80, 250, 220));
    pb.add_via_cut("v_bridge", "via2", "a", (100, 100, 200, 200));
    pb.add_via_pad("v_bridge", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_export_low,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_stacked,
        }],
    });
    assert!(
        res.passed,
        "valid m2-m3 bridge must pass: {:?}",
        res.entries
    );
    assert_eq!(res.derived_can_leave_open.get("a"), Some(&true));

    // Without via2 cut (missing cut; overlap in plan + pads only): FAILS!
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_nocut", "m2", "a", (50, 80, 250, 220));
    pb.add_via_pad("v_nocut", "m3", "a", (50, 80, 250, 220));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_export_low,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_stacked,
        }],
    });
    assert!(!res.passed, "missing cut between m2 and m3 sites must fail");
    assert_eq!(res.derived_can_leave_open.get("a"), Some(&false));
}

#[test]
fn composite_wire_site_and_private_site_via_landings_require_genuine_join_support() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // (a) Child site X1.vdd [0, 600]x[0, 300] plus genuinely joined parent/private
    //     extension w_ext [-300, 100]x[0, 300]. Via pad [-200, 200]x[50, 250] and
    //     cut [-50, 50]x[100, 200] straddle the join wholly inside w_ext ∪ X1.vdd -> PASS.
    let child_x1 = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );

    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (-300, 0, 100, 300));
    pb_ok.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_ok.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_ok, db_ok) = pb_ok.finish();
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        res_ok.passed,
        "via landing across genuine wire+site join must pass: {:?}",
        res_ok.entries
    );

    // (b) Same via overhanging past w_ext (w_ext ends at -150 while pad starts at -200) -> FAIL.
    let mut pb_overhang = ParentBuilder::default();
    pb_overhang.add_wire("m1", "vdd", (-150, 0, 100, 300));
    pb_overhang.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_overhang.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_oh, db_oh) = pb_overhang.finish();
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        !res_oh.passed,
        "overhanging composite via landing must fail"
    );

    // (c) Wire touching X1.vdd only along a narrow (< min_width_nm=200) 100 nm edge -> FAIL.
    let mut pb_narrow = ParentBuilder::default();
    pb_narrow.add_wire("m1", "vdd", (-300, 0, 0, 100));
    pb_narrow.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_narrow.add_via_pad("v_comp", "m1", "vdd", (-200, 50, 200, 250));
    pb_narrow.add_via_cut("v_comp", "via1", "vdd", (-50, 100, 50, 200));
    pb_narrow.add_via_pad("v_comp", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_n, db_n) = pb_narrow.finish();
    let res_n = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_n,
        pdk: &pdk,
        drawing_bindings: &db_n,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_x1,
        }],
    });
    assert!(
        !res_n.passed,
        "composite landing over non-qualifying narrow join must fail"
    );

    // (d) Direct abutting distinct-instance sites X1.vdd [-300, 0] and X2.vdd [0, 300]
    //     with NO wire bridge: fails without PrivateSite, PASSES with verified PrivateSite.
    let child_l = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(-300, 0, 0, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_r = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );
    let mut pb_abut = ParentBuilder::default();
    pb_abut.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_abut.add_via_pad("v_abut", "m1", "vdd", (-200, 50, 200, 250));
    pb_abut.add_via_cut("v_abut", "via1", "vdd", (-50, 100, 50, 200));
    pb_abut.add_via_pad("v_abut", "m2", "vdd", (-200, 50, 200, 250));
    let (tree_abut, mut db_abut) = pb_abut.finish();
    let res_no_priv = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        !res_no_priv.passed,
        "straddling two direct children without a private site or wire must fail"
    );
    db_abut.private_sites.push(PrivateSite {
        scope: "r_buf".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-300, 0, 300, 300)]).to_proto()),
        ..Default::default()
    });
    let res_with_priv = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_with_priv.passed,
        "verified composite private site across genuine mating seam must pass: {:?}",
        res_with_priv.entries
    );

    // (e) Even with a PrivateSite entry, two adjacent sites of the SAME instance X1
    //     without a wire bridge must STILL be rejected.
    let child_same_inst = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![
                mk_site("l", "m1", &[(-300, 0, 0, 300)], false, vec![]),
                mk_site("r", "m1", &[(0, 0, 300, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["l", "r"],
        )],
    );
    let res_same_inst = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_abut,
        pdk: &pdk,
        drawing_bindings: &db_abut,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_same_inst,
        }],
    });
    assert!(
        !res_same_inst.passed,
        "private site must not bypass same-instance unbridged site straddle refusal"
    );
}

#[test]
fn a_landed_vias_pad_is_no_support_for_another_via_on_a_private_site() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk();
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-300, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    // `v_site` lands inside the site, and `v_beside` stands beside it, its pad
    // on m1 abutting it, both under one m2 wire and so of one component.
    // `v_across` straddles the site's edge onto that pad. The private site
    // spans the pad and the site, so the pad alone would complete it.
    let check = |pad_is_wire: bool| {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m2", "vdd", (-300, 0, 600, 300));
        for (name, x) in [("v_site", 450), ("v_beside", -150), ("v_across", 0)] {
            for layer in ["m1", "m2"] {
                let half = if name == "v_beside" { 150 } else { 100 };
                let pad = (x - half, 150 - half, x + half, 150 + half);
                pb.add_via_pad(name, layer, "vdd", pad);
            }
            pb.add_via_cut(name, "via1", "vdd", (x - 50, 100, x + 50, 200));
        }
        if pad_is_wire {
            pb.add_wire("m1", "vdd", (-300, 0, 0, 300));
        }
        let (tree, mut db) = pb.finish();
        db.private_sites.push(PrivateSite {
            scope: "r_buf".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(&[(-300, 0, 600, 300)]).to_proto()),
            ..Default::default()
        });
        let result = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: Transform {
                    x: 0,
                    y: 0,
                    rotation: 0,
                    mirror: false,
                },
                interface: &child,
            }],
        });
        let refused: Vec<String> = result
            .entries
            .iter()
            .filter(|e| {
                e.key.starts_with("external_wiring:via_landing:")
                    && e.status == InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED
            })
            .map(|e| e.key.clone())
            .collect();
        (result.passed, refused)
    };
    assert_eq!(
        check(false),
        (
            false,
            vec!["external_wiring:via_landing:vdd:m1:v_across".to_string()]
        ),
        "a via may not land on another via's pad"
    );
    assert_eq!(
        check(true),
        (true, vec![]),
        "it may where the parent's wire stands there"
    );
}

#[test]
fn cross_layer_bridged_private_site_via_landing_passes_and_prevents_bootstrapping() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );

    let push_m2_bridge = |pb: &mut ParentBuilder| {
        // Independent single-site vias v1 on `left` and v2 on `right`, joined
        // by an off-rail U-shaped M2 strap (distinct from the parent feed at y in [50, 250]).
        pb.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
        pb.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));

        pb.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
        pb.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
        pb.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));

        pb.add_wire("m2", "vdd", (-550, -300, -350, 250));
        pb.add_wire("m2", "vdd", (-550, -300, 550, -100));
        pb.add_wire("m2", "vdd", (350, -300, 550, 250));
    };

    let push_private_m1_site = |db: &mut DrawingBindings, rects: &[(i64, i64, i64, i64)]| {
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(rects).to_proto()),
            ..Default::default()
        });
    };

    // (a) Cross-layer M2-bridged private M1 site: parent via `v` centered over
    //     the seam between X1.vdd:left and X1.vdd:right PASSES.
    let mut pb_ok = ParentBuilder::default();
    push_m2_bridge(&mut pb_ok);
    pb_ok.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_ok.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_ok.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_ok.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_ok, mut db_ok) = pb_ok.finish();
    push_private_m1_site(&mut db_ok, &[(-600, 0, 600, 300)]);
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        res_ok.passed,
        "M2-bridged private M1 site via landing must pass: {:?}",
        res_ok.entries
    );
    assert_eq!(res_ok.derived_can_leave_open.get("vdd"), Some(&true));

    // (b) Same private site WITHOUT the M2 strap joining v1 and v2 -> FAILS.
    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
    pb_unbridged.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
    pb_unbridged.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
    pb_unbridged.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
    pb_unbridged.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_unbridged.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_unbridged.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_unbridged.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_ub, mut db_ub) = pb_unbridged.finish();
    push_private_m1_site(&mut db_ub, &[(-600, 0, 600, 300)]);
    let res_ub = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ub,
        pdk: &pdk,
        drawing_bindings: &db_ub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_ub.passed,
        "unbridged private M1 site must still be rejected"
    );
    assert!(res_ub.entries.iter().any(|e| {
        e.key == "external_wiring:via_landing:vdd:m1:v"
            && e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    }));

    // (c) Two unverified straddling vias joined by an M2 wire MUST NOT mutually
    //     bootstrap each other's support.
    let child_tall = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 700)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 700)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mut pb_mutual = ParentBuilder::default();
    pb_mutual.add_wire("m2", "vdd", (-200, 50, 200, 650));
    pb_mutual.add_via_pad("v_a", "m1", "vdd", (-150, 50, 150, 250));
    pb_mutual.add_via_cut("v_a", "via1", "vdd", (-50, 100, 50, 200));
    pb_mutual.add_via_pad("v_a", "m2", "vdd", (-150, 50, 150, 250));
    pb_mutual.add_via_pad("v_b", "m1", "vdd", (-150, 450, 150, 650));
    pb_mutual.add_via_cut("v_b", "via1", "vdd", (-50, 500, 50, 600));
    pb_mutual.add_via_pad("v_b", "m2", "vdd", (-150, 450, 150, 650));
    let (tree_mut, mut db_mut) = pb_mutual.finish();
    push_private_m1_site(&mut db_mut, &[(-600, 0, 600, 700)]);
    let res_mut = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_mut,
        pdk: &pdk,
        drawing_bindings: &db_mut,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_tall,
        }],
    });
    assert!(
        !res_mut.passed,
        "two unverified straddling vias must never mutually bootstrap"
    );
    assert!(
        res_mut
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v_a")
            && res_mut
                .entries
                .iter()
                .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v_b")
    );

    // (d) A single deferred via `v` MUST NOT bootstrap itself via its own M1 pad
    //     touching a left-only wire `w_l` and its own M2 pad touching an M2 wire
    //     coming from `v2` on `right`.
    let mut pb_self = ParentBuilder::default();
    pb_self.add_wire("m1", "vdd", (-600, 0, -100, 300)); // joins X1.left and touches v's M1 pad
    pb_self.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
    pb_self.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
    pb_self.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
    pb_self.add_wire("m2", "vdd", (-200, 50, 550, 250)); // joins v's M2 pad to v2's M2 pad
    pb_self.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
    pb_self.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
    pb_self.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_self, mut db_self) = pb_self.finish();
    push_private_m1_site(&mut db_self, &[(-600, 0, 600, 300)]);
    let res_self = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_self,
        pdk: &pdk,
        drawing_bindings: &db_self,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_self.passed,
        "deferred via must not bootstrap its own private-site support through its own pads/cuts"
    );
    assert!(
        res_self
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v")
    );
    assert_eq!(
        res_self.derived_can_leave_open.get("vdd"),
        Some(&false),
        "rejected via must not connect X1.vdd:left and X1.vdd:right for can_leave_open"
    );
    assert!(
        res_self.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:vdd:")
                && e.site_key == "left"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "X1.vdd:left must not be reported covered through rejected via `v`: {:?}",
        res_self.entries
    );

    // (e) Overhang, pad-only overlap, finishing strip, and forwarded copy
    //     remain strictly rejected even when the underlying sites are M2-bridged.
    // Overhang past y = 300:
    let mut pb_overhang = ParentBuilder::default();
    push_m2_bridge(&mut pb_overhang);
    pb_overhang.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_overhang.add_via_pad("v_oh", "m1", "vdd", (-150, 50, 150, 340));
    pb_overhang.add_via_cut("v_oh", "via1", "vdd", (-50, 100, 50, 200));
    pb_overhang.add_via_pad("v_oh", "m2", "vdd", (-150, 50, 150, 250));
    let (tree_oh, mut db_oh) = pb_overhang.finish();
    push_private_m1_site(&mut db_oh, &[(-600, 0, 600, 300)]);
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_oh.passed,
        "overhanging via on bridged private site must fail"
    );

    // Pad-only overlap (no cut on `v_pad_only`):
    let mut pb_pad_only = ParentBuilder::default();
    push_m2_bridge(&mut pb_pad_only);
    pb_pad_only.add_wire("m2", "vdd", (-200, 50, 200, 250));
    pb_pad_only.add_via_pad("v_pad_only", "m1", "vdd", (-150, 50, 150, 250));
    let (tree_po, mut db_po) = pb_pad_only.finish();
    push_private_m1_site(&mut db_po, &[(-600, 0, 600, 300)]);
    let res_po = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_po,
        pdk: &pdk,
        drawing_bindings: &db_po,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(
        !res_po.passed,
        "pad-only overlap on bridged private site must fail"
    );

    // Gap between M2-bridged sites filled only by a finishing strip or forwarded copy:
    let child_gap = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, -100, 300)], false, vec![]),
                mk_site("right", "m1", &[(100, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    for use_finishing in [true, false] {
        let mut pb_gap = ParentBuilder::default();
        push_m2_bridge(&mut pb_gap);
        if use_finishing {
            pb_gap.add_finishing(
                FinishingKind::FINISHING_NOTCH_FILL,
                "m1",
                "vdd",
                (-100, 0, 100, 300),
                None,
            );
        } else {
            pb_gap.add_forwarded_copy("m1", "vdd", (-100, 0, 100, 300));
        }
        pb_gap.add_wire("m2", "vdd", (-200, 50, 200, 250));
        pb_gap.add_via_pad("v_gap", "m1", "vdd", (-150, 50, 150, 250));
        pb_gap.add_via_cut("v_gap", "via1", "vdd", (-50, 100, 50, 200));
        pb_gap.add_via_pad("v_gap", "m2", "vdd", (-150, 50, 150, 250));
        let (tree_gap, mut db_gap) = pb_gap.finish();
        push_private_m1_site(&mut db_gap, &[(-600, 0, 600, 300)]);
        let res_gap = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_m2,
            tree: &tree_gap,
            pdk: &pdk,
            drawing_bindings: &db_gap,
            top_module: &mod_one,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_gap,
            }],
        });
        assert!(
            !res_gap.passed,
            "same-layer gap filled only by {} must not verify a private site",
            if use_finishing {
                "finishing strip"
            } else {
                "forwarded copy"
            }
        );
    }
}

#[test]
fn composite_via_landing_emits_physically_accurate_cut_witnesses_and_edges() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // (a) Abutting distinct-instance sites X1 [-600, 0]x[0, 300] and X2 [0, 600]x[0, 300]
    //     (no wire), verified PrivateSite [-600, 600]x[0, 300]. Via pad [-50, 450]x[50, 250]
    //     overhangs onto X1 while BOTH via1 cuts lie strictly inside X2.
    let child_l = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(-600, 0, 0, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_r = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let mod_two = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-50, 50, 450, 250)], false, vec![])],
        )],
        vec![],
    );

    let mut pb_overhang = ParentBuilder::default();
    let feed_idx = pb_overhang.add_wire("m2", "vdd", (-50, 50, 450, 250));
    pb_overhang.db.run_contributions[feed_idx as usize].run_id = "feed".to_string();
    pb_overhang.add_via_pad("v", "m1", "vdd", (-50, 50, 450, 250));
    pb_overhang.add_via_cut("v", "via1", "vdd", (50, 100, 150, 200));
    pb_overhang.add_via_cut("v", "via1", "vdd", (250, 100, 350, 200));
    pb_overhang.add_via_pad("v", "m2", "vdd", (-50, 50, 450, 250));
    let (tree_oh, mut db_oh) = pb_overhang.finish();
    db_oh.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_oh = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_oh,
        pdk: &pdk,
        drawing_bindings: &db_oh,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_oh.passed,
        "composite landing with cuts strictly on X2 must pass: {:?}",
        res_oh.entries
    );
    let vdd_entry = res_oh
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    let x1_cut_events: Vec<_> = vdd_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X1" && a.cut_count > 0)
        .collect();
    assert!(
        x1_cut_events.is_empty(),
        "X1 has zero overlapping cuts and must receive no fabricated cut event: {x1_cut_events:?}"
    );
    let x2_cut_events: Vec<_> = vdd_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X2" && a.cut_count > 0)
        .collect();
    assert_eq!(x2_cut_events.len(), 1);
    assert_eq!(x2_cut_events[0].cut_count, 2);
    assert!(
        x2_cut_events[0]
            .rect
            .as_option()
            .is_some_and(|r| r.x0 >= 0 && r.x1 <= 600),
        "X2 cut attachment rect must lie within X2: {:?}",
        x2_cut_events[0].rect
    );
    // Shortest path to X1 MUST physically traverse X2 and the mating seam, never
    // jumping directly from `via_cut:v:via1` to `site:X1.vdd@m1`.
    let path_to_x1 = vdd_entry
        .component_paths
        .iter()
        .find(|p| p.nodes.last().map(String::as_str) == Some("site:X1.vdd@m1"))
        .expect("component path ending at X1.vdd");
    assert_eq!(
        path_to_x1.nodes,
        vec![
            "wire:feed:m2".to_string(),
            "via_cut:v:via1".to_string(),
            "site:X2.vdd@m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "shortest path to X1 must traverse X2 -> mating seam -> X1"
    );

    // (b) Wire+site composite landing where via pad overhangs onto X1 while ALL
    //     cuts lie strictly inside parent wire `w_vdd`: X1 receives no cut event
    //     and shortest_path traverses `via_cut -> wire:w_vdd:m1 -> site:X1.vdd@m1`.
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_wire_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-350, 50, 50, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_wire = ParentBuilder::default();
    let w_idx = pb_wire.add_wire("m1", "vdd", (-600, 0, 0, 300));
    pb_wire.db.run_contributions[w_idx as usize].run_id = "w_vdd".to_string();
    let f_idx = pb_wire.add_wire("m2", "vdd", (-350, 50, 50, 250));
    pb_wire.db.run_contributions[f_idx as usize].run_id = "feed".to_string();
    pb_wire.add_via_pad("v", "m1", "vdd", (-350, 50, 50, 250));
    pb_wire.add_via_cut("v", "via1", "vdd", (-250, 100, -150, 200));
    pb_wire.add_via_pad("v", "m2", "vdd", (-350, 50, 50, 250));
    let (tree_w, db_w) = pb_wire.finish();
    let res_w = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_wire_m2,
        tree: &tree_w,
        pdk: &pdk,
        drawing_bindings: &db_w,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_r,
        }],
    });
    assert!(
        res_w.passed,
        "wire+site composite landing with cut strictly on w_vdd must pass: {:?}",
        res_w.entries
    );
    let wire_entry = res_w
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    assert!(
        wire_entry
            .attachment_events
            .iter()
            .all(|a| !(a.instance == "X1" && a.cut_count > 0)),
        "X1 must not receive a fabricated cut event when all cuts lie on w_vdd: {:?}",
        wire_entry.attachment_events
    );
    let path_via_wire = wire_entry
        .component_paths
        .iter()
        .find(|p| p.nodes.last().map(String::as_str) == Some("site:X1.vdd@m1"))
        .expect("component path ending at X1.vdd");
    assert_eq!(
        path_via_wire.nodes,
        vec![
            "wire:feed:m2".to_string(),
            "via_cut:v:via1".to_string(),
            "wire:w_vdd:m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "shortest path must traverse via_cut -> w_vdd -> X1"
    );

    // (c) Cut straddling the seam between X1 and X2 plus a second cut strictly
    //     on X2: X1 gets cut_count=1 and direct edge; X2 gets cut_count=2.
    let parent_straddle_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-150, 50, 400, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_strad = ParentBuilder::default();
    let sf_idx = pb_strad.add_wire("m2", "vdd", (-150, 50, 400, 250));
    pb_strad.db.run_contributions[sf_idx as usize].run_id = "feed".to_string();
    pb_strad.add_via_pad("v", "m1", "vdd", (-150, 50, 400, 250));
    pb_strad.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200)); // straddles x = 0
    pb_strad.add_via_cut("v", "via1", "vdd", (200, 100, 300, 200)); // strictly on X2
    pb_strad.add_via_pad("v", "m2", "vdd", (-150, 50, 400, 250));
    let (tree_st, mut db_st) = pb_strad.finish();
    db_st.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_st = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_straddle_m2,
        tree: &tree_st,
        pdk: &pdk,
        drawing_bindings: &db_st,
        top_module: &mod_two,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_l,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_r,
            },
        ],
    });
    assert!(
        res_st.passed,
        "seam-straddling cut on verified private site must pass: {:?}",
        res_st.entries
    );
    let st_entry = res_st
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    let x1_st: Vec<_> = st_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X1" && a.cut_count > 0)
        .collect();
    let x2_st: Vec<_> = st_entry
        .attachment_events
        .iter()
        .filter(|a| a.instance == "X2" && a.cut_count > 0)
        .collect();
    assert_eq!(x1_st.len(), 1);
    assert_eq!(x1_st[0].cut_count, 1);
    assert_eq!(x2_st.len(), 1);
    assert_eq!(x2_st[0].cut_count, 2);
    assert!(
        st_entry.component_paths.iter().any(|p| {
            p.nodes
                == vec![
                    "wire:feed:m2".to_string(),
                    "via_cut:v:via1".to_string(),
                    "site:X1.vdd@m1".to_string(),
                ]
        }),
        "straddling cut physically overlaps X1 so direct via_cut -> X1 path must exist: {:?}",
        st_entry.component_paths
    );
}

#[test]
fn rejected_via_stack_is_excluded_from_coverage_open_status_internal_nets_and_witnesses() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_split = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    let build_self_bootstrap = |pb: &mut ParentBuilder| {
        let wl = pb.add_wire("m1", "vdd", (-600, 0, -100, 300));
        pb.db.run_contributions[wl as usize].run_id = "w_left".to_string();
        pb.add_scoped_via_pad("inner", "inner/v2", "m1", "vdd", (350, 50, 550, 250));
        pb.add_scoped_via_cut("inner", "inner/v2", "via1", "vdd", (400, 100, 500, 200));
        pb.add_scoped_via_pad("inner", "inner/v2", "m2", "vdd", (350, 50, 550, 250));
        let wm2 = pb.add_wire("m2", "vdd", (-200, 50, 550, 250));
        pb.db.run_contributions[wm2 as usize].run_id = "w_m2".to_string();
        pb.add_via_pad("v", "m1", "vdd", (-150, 50, 150, 250));
        pb.add_via_cut("v", "via1", "vdd", (-50, 100, 50, 200));
        pb.add_via_pad("v", "m2", "vdd", (-150, 50, 150, 250));
    };

    let push_private_m1 = |db: &mut DrawingBindings| {
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
            ..Default::default()
        });
    };

    // (a) Exported net self-bootstrap case: rejected straddling via `v` MUST
    //     NOT make `can_leave_open` true, MUST NOT cover `X1.vdd:left`, and
    //     MUST NOT appear in any witness path.
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-200, 50, 200, 250)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_exp = ParentBuilder::default();
    build_self_bootstrap(&mut pb_exp);
    let (tree_exp, mut db_exp) = pb_exp.finish();
    push_private_m1(&mut db_exp);

    let res_exp = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_exp,
        pdk: &pdk,
        drawing_bindings: &db_exp,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(!res_exp.passed);
    assert!(
        res_exp
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v"),
        "expected via_landing violation for `v`"
    );
    assert_eq!(
        res_exp.derived_can_leave_open.get("vdd"),
        Some(&false),
        "rejected via `v` must not connect X1.vdd:left to X1.vdd:right for can_leave_open"
    );
    assert!(
        res_exp
            .entries
            .iter()
            .all(|e| e.key != "external_wiring:net:vdd"),
        "exported net must not emit passing net summary while X1.vdd:left is uncovered: {:?}",
        res_exp.entries
    );
    let left_cov = res_exp
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:coverage:vdd:") && e.site_key == "left")
        .expect("coverage entry for X1.vdd:left");
    assert_eq!(
        left_cov.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "X1.vdd:left must be VIOLATED when only reachable through rejected via `v`"
    );
    assert!(
        left_cov
            .diagnostics
            .iter()
            .any(|d| d.rule == "connect_coverage")
    );
    let right_cov = res_exp
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:coverage:vdd:") && e.site_key == "right")
        .expect("coverage entry for X1.vdd:right");
    assert_eq!(
        right_cov.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT),
        "X1.vdd:right remains genuinely covered via inner/v2"
    );
    assert!(!right_cov.component_paths.is_empty());
    for entry in &res_exp.entries {
        for path in &entry.component_paths {
            assert!(
                path.nodes
                    .iter()
                    .all(|n| !n.starts_with("via_cut:v:") && !n.starts_with("via_pad:v:")),
                "witness path must never traverse rejected via `v`: {:?}",
                path.nodes
            );
        }
    }

    // (b) Internal net with an M2 parent terminal on `w_m2`: `X1.vdd:right` and
    //     the M2 terminal share a verified component via `inner/v2`, while
    //     `X1.vdd:left` is ONLY reachable through rejected via `v` -> internal
    //     net MUST fail (`internal_net_connectivity`), `X1.vdd:left` MUST be
    //     `VIOLATED` (never `SATISFIED_LOCALLY`), and no witness may traverse `v`.
    let parent_empty = mk_iface(vec![], vec![]);
    let mod_internal = mk_module(&[], &[("X1", &[("vdd", "vdd")])]);
    let mut pb_int = ParentBuilder::default();
    build_self_bootstrap(&mut pb_int);
    pb_int.add_terminal("t_cap", &["C1.a"], "m2", "vdd", (-200, 50, 0, 250));
    let (tree_int, mut db_int) = pb_int.finish();
    push_private_m1(&mut db_int);

    let res_int = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_empty,
        tree: &tree_int,
        pdk: &pdk,
        drawing_bindings: &db_int,
        top_module: &mod_internal,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_split,
        }],
    });
    assert!(!res_int.passed);
    assert!(
        res_int
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v")
    );
    let int_summary = res_int
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:vdd")
        .expect("internal net summary");
    assert_eq!(
        int_summary.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "internal net must be VIOLATED when X1.vdd:left relies on rejected via `v`: {:?}",
        int_summary
    );
    let int_ce = int_summary
        .counterexample
        .as_option()
        .expect("internal counterexample");
    assert_eq!(int_ce.unfed_branches, vec!["X1.vdd:left".to_string()]);

    let int_left = res_int
        .entries
        .iter()
        .find(|e| e.key.starts_with("external_wiring:internal_choice:vdd:") && e.site_key == "left")
        .expect("internal choice for X1.vdd:left");
    assert_eq!(
        int_left.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED),
        "X1.vdd:left must not be SATISFIED_LOCALLY through rejected via `v`"
    );
    let int_right = res_int
        .entries
        .iter()
        .find(|e| {
            e.key.starts_with("external_wiring:internal_choice:vdd:") && e.site_key == "right"
        })
        .expect("internal choice for X1.vdd:right");
    assert_eq!(
        int_right.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(!int_right.component_paths.is_empty());
    let int_term = res_int
        .entries
        .iter()
        .find(|e| {
            e.key.starts_with("external_wiring:internal_choice:vdd:")
                && e.required_declaration.contains("C1.a")
        })
        .expect("internal choice for M2 terminal C1.a");
    assert_eq!(
        int_term.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    for entry in &res_int.entries {
        for path in &entry.component_paths {
            assert!(
                path.nodes
                    .iter()
                    .all(|n| !n.starts_with("via_cut:v:") && !n.starts_with("via_pad:v:")),
                "internal witness path must never traverse rejected via `v`: {:?}",
                path.nodes
            );
        }
    }
}
