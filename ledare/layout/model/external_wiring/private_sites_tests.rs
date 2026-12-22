// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Private sites backed by one component, spanning several, or over a gap.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::Transform;
use physical_interface_rust_proto::ledare::{
    ConnectForm, DrawingBindings, FinishingKind, ForwardedCopy, InterfaceCheckStatus, PrivateSite,
};

use crate::testing::{
    ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, rect_pb, reg, test_pdk,
};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn private_site_support_is_validated_unconditionally_without_deferred_vias() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child with `any_of = ["left", "right"]` so landing wholly inside `left`
    // satisfies both via landing (no deferred vias!) and connect coverage.
    let child_any = mk_iface(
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
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-550, 50, -250, 250)], false, vec![])],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "private_union.stk.star".to_string(),
        line,
        column: 5,
        end_line: line,
        end_column: 45,
        ..Default::default()
    };

    // (a) Single-site via landing wholly inside `X1.vdd:left`: no via is
    //     deferred, yet `outer/inner`'s unbridged private union MUST FAIL with
    //     `export_union` and scoped declaring/using locations.
    let mut pb_single = ParentBuilder::default();
    pb_single.add_wire("m2", "vdd", (-550, 50, -250, 250));
    pb_single.add_scoped_via_pad("outer", "outer/v", "m1", "vdd", (-500, 50, -300, 250));
    pb_single.add_scoped_via_cut("outer", "outer/v", "via1", "vdd", (-450, 100, -350, 200));
    pb_single.add_scoped_via_pad("outer", "outer/v", "m2", "vdd", (-500, 50, -300, 250));
    let (tree_single, mut db_single) = pb_single.finish();
    db_single.private_sites.push(PrivateSite {
        scope: "outer/inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    db_single.source_handles.push(SourceHandle {
        handle: "vdd".to_string(),
        kind: "port".to_string(),
        scope: "outer/inner".to_string(),
        location: MessageField::some(mk_loc(19)),
        ..Default::default()
    });
    db_single.source_handles.push(SourceHandle {
        handle: "X1".to_string(),
        kind: "instance".to_string(),
        scope: "outer/inner".to_string(),
        location: MessageField::some(mk_loc(12)),
        ..Default::default()
    });

    let res_single = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_single,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_single.passed,
        "unbridged private union must fail even when parent via lands wholly inside one child site"
    );
    assert!(
        res_single
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
        "single-site via landing itself must not trigger via_landing: {:?}",
        res_single.entries
    );
    let ps_entry = res_single
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:private_site:outer/inner:vdd:")
        .unwrap_or_else(|| {
            panic!(
                "missing private_site violation entry in {:?}",
                res_single.entries
            )
        });
    assert_eq!(
        ps_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
    );
    let ps_diag = ps_entry
        .diagnostics
        .iter()
        .find(|d| d.rule == "export_union")
        .unwrap_or_else(|| panic!("expected export_union diagnostic, got {:?}", ps_entry));
    assert!(
        ps_diag.message.contains("X1.vdd:left") && ps_diag.message.contains("X1.vdd:right"),
        "export_union diagnostic must name both child sites: {}",
        ps_diag.message
    );
    assert_eq!(
        ps_diag.declaring_location.as_option().map(|l| l.line),
        Some(19),
        "declaring_location must point to private port declaration"
    );
    assert_eq!(
        ps_diag.using_location.as_option().map(|l| l.line),
        Some(12),
        "using_location must point to X1 instance placement"
    );

    // (b) Same-layer wire on `left` only (no via at all!) with unbridged private union -> FAIL.
    let mut pb_wire = ParentBuilder::default();
    pb_wire.add_wire("m1", "vdd", (-800, 0, -200, 300));
    let (tree_wire, mut db_wire) = pb_wire.finish();
    db_wire.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-800, 0, -200, 300)], false, vec![])],
        )],
        vec![],
    );
    let res_wire = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_wire,
        pdk: &pdk,
        drawing_bindings: &db_wire,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_wire.passed,
        "unbridged private union with zero vias must fail"
    );
    assert!(
        res_wire
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union")
    );

    // (c) M2-bridged child sites with an M1 gap (filled by nothing, a finishing
    //     strip, a forwarded copy, or a via pad) and NO deferred via -> FAIL with `export_gap`.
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
    for filler in ["none", "finishing", "forwarded", "via_pad"] {
        let mut pb_gap = ParentBuilder::default();
        // Two single-site vias v1 on left and v2 on right joined on M2.
        pb_gap.add_via_pad("v1", "m1", "vdd", (-550, 50, -350, 250));
        pb_gap.add_via_cut("v1", "via1", "vdd", (-500, 100, -400, 200));
        pb_gap.add_via_pad("v1", "m2", "vdd", (-550, 50, -350, 250));
        pb_gap.add_via_pad("v2", "m1", "vdd", (350, 50, 550, 250));
        pb_gap.add_via_cut("v2", "via1", "vdd", (400, 100, 500, 200));
        pb_gap.add_via_pad("v2", "m2", "vdd", (350, 50, 550, 250));
        pb_gap.add_wire("m2", "vdd", (-550, 50, 550, 250));
        match filler {
            "finishing" => {
                pb_gap.add_finishing(
                    FinishingKind::FINISHING_NOTCH_FILL,
                    "m1",
                    "vdd",
                    (-100, 0, 100, 300),
                    None,
                );
            }
            "forwarded" => {
                pb_gap.add_forwarded_copy("m1", "vdd", (-100, 0, 100, 300));
            }
            "via_pad" => {
                // Separate via wholly inside the empty M1 gap (does not overlap child sites).
                pb_gap.add_via_pad("v_mid", "m1", "vdd", (-100, 0, 100, 300));
                pb_gap.add_via_cut("v_mid", "via1", "vdd", (-40, 100, 40, 200));
                pb_gap.add_via_pad("v_mid", "m2", "vdd", (-100, 50, 100, 250));
            }
            _ => {}
        }
        let (tree_gap, mut db_gap) = pb_gap.finish();
        db_gap.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
            ..Default::default()
        });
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
            "same-layer M1 gap with filler={filler} must fail private-site validation"
        );
        assert!(
            res_gap
                .entries
                .iter()
                .flat_map(|e| e.diagnostics.iter())
                .any(|d| d.rule == "export_gap"),
            "filler={filler} expected export_gap diagnostic in {:?}",
            res_gap.entries
        );
    }

    // (d) Renamed private port (`ps.port = "local_rail"` vs parent net `"vdd"`):
    //     unbridged union fails (`export_union`), while M2-bridged continuous
    //     union passes cleanly.
    let mut db_renamed_bad = db_single.clone();
    db_renamed_bad.private_sites[0].port = "local_rail".to_string();
    let res_ren_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_single,
        pdk: &pdk,
        drawing_bindings: &db_renamed_bad,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_ren_bad.passed,
        "renamed unbridged private site must still be matched by overlap and fail"
    );
    assert!(
        res_ren_bad
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union")
    );

    let mut pb_ren_ok = ParentBuilder::default();
    pb_ren_ok.add_via_pad("v1", "m1", "vdd", (-550, 50, -350, 250));
    pb_ren_ok.add_via_cut("v1", "via1", "vdd", (-500, 100, -400, 200));
    pb_ren_ok.add_via_pad("v1", "m2", "vdd", (-550, 50, -350, 250));
    pb_ren_ok.add_via_pad("v2", "m1", "vdd", (350, 50, 550, 250));
    pb_ren_ok.add_via_cut("v2", "via1", "vdd", (400, 100, 500, 200));
    pb_ren_ok.add_via_pad("v2", "m2", "vdd", (350, 50, 550, 250));
    pb_ren_ok.add_wire("m2", "vdd", (-550, 50, 550, 250));
    let (tree_ren_ok, mut db_ren_ok) = pb_ren_ok.finish();
    db_ren_ok.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "local_rail".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_ren_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_ren_ok,
        pdk: &pdk,
        drawing_bindings: &db_ren_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_ren_ok.passed,
        "bridged renamed private site must pass: {:?}",
        res_ren_ok.entries
    );

    // (e) Pure parent/subcell wire + native via pad private site (zero placed
    //     child sites, e.g. device-level private subcell) must pass cleanly.
    let mod_leaf = mk_module(&["vdd", "out"], &[]);
    let parent_leaf = mk_iface(
        vec![
            mk_port(
                "vdd",
                true,
                vec![mk_site("", "m1", &[(0, 0, 600, 300)], false, vec![])],
            ),
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 400, 300, 700)], false, vec![])],
            ),
        ],
        vec![],
    );
    let mut pb_leaf = ParentBuilder::default();
    pb_leaf.add_wire("m1", "vdd", (0, 0, 600, 300));
    pb_leaf.add_terminal("t_pmos", &["MP.s"], "diff", "vdd", (50, 50, 250, 250));
    pb_leaf.add_via_cut("c_pmos", "contact", "vdd", (100, 100, 200, 200));
    pb_leaf.add_terminal("t_cap", &["C1.a"], "m1", "out", (0, 400, 300, 700));
    pb_leaf.add_via_cut("native_cap_via", "via1", "out", (100, 500, 200, 600));
    pb_leaf.add_via_pad("native_cap_via", "m2", "out", (0, 400, 300, 700));
    let (tree_leaf, mut db_leaf) = pb_leaf.finish();
    db_leaf.private_sites.push(PrivateSite {
        scope: "core".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    db_leaf.private_sites.push(PrivateSite {
        scope: "core".to_string(),
        port: "out".to_string(),
        site_key: String::new(),
        layer: "m2".to_string(),
        region: MessageField::some(reg(&[(0, 400, 300, 700)]).to_proto()),
        ..Default::default()
    });
    let res_leaf = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_leaf,
        tree: &tree_leaf,
        pdk: &pdk,
        drawing_bindings: &db_leaf,
        top_module: &mod_leaf,
        open_pins: &BTreeSet::new(),
        placed_children: &[],
    });
    assert!(
        res_leaf.passed,
        "pure device-level private subcell wire and native via-pad sites must pass: {:?}",
        res_leaf.entries
    );
}

#[test]
fn private_site_support_ignores_incidental_overlapping_parent_wire_and_rejects_unbridged_union() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_any = mk_iface(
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
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-600, 200, 50, 500)], false, vec![])],
        )],
        vec![],
    );

    // Parent M1 wire feeds `left` (600x100 overlap -> horizontal cross-section
    // 600 nm >= 200 nm) and incidentally clips `right` by 50x100 nm (< 200 nm).
    let build_clipping_parent = || {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m1", "vdd", (-600, 200, 50, 500));
        pb.finish()
    };

    // (a) Unchanged private forwards of `left` and `right`: `right` is wholly
    //     supported by its own child component even though the parent wire
    //     feeding `left` incidentally clips `right` by 50x100 nm -> PASSES.
    let (tree_fwd, mut db_fwd) = build_clipping_parent();
    db_fwd.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "left".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 0, 300)]).to_proto()),
        ..Default::default()
    });
    db_fwd.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_fwd = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_fwd,
        pdk: &pdk,
        drawing_bindings: &db_fwd,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_fwd.passed,
        "incidental 50x100 nm clip by unrelated parent wire must not reject forwarded private \
         site: {:?}",
        res_fwd.entries
    );

    // (b) Pure parent-wire private site wholly backed by the clipping wire
    //     itself (which incidentally clips `X1.vdd:right` by 50x100 nm) -> PASSES.
    let (tree_pw, mut db_pw) = build_clipping_parent();
    db_pw.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 200, 50, 500)]).to_proto()),
        ..Default::default()
    });
    let res_pw = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_pw,
        pdk: &pdk,
        drawing_bindings: &db_pw,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_pw.passed,
        "pure parent-wire private site wholly backed by one component must pass even when \
         clipping an unrelated child site: {:?}",
        res_pw.entries
    );

    // (c) Genuine disconnected private union across `left` and `right` MUST
    //     still fail with `export_union`.
    let (tree_union, mut db_union) = build_clipping_parent();
    db_union.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300)]).to_proto()),
        ..Default::default()
    });
    let res_union = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union,
        pdk: &pdk,
        drawing_bindings: &db_union,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_union.passed,
        "disconnected private union across left and right must still fail"
    );
    assert!(
        res_union.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd:left")
                    && d.message.contains("X1.vdd:right")
            })
        }),
        "expected export_union naming both child sites in {:?}",
        res_union.entries
    );

    // (d) Private union combining `right` and an unattached parent wire (only
    //     clipping `right` by 50x100 nm) MUST fail with `export_union`.
    let mut pb_unatt = ParentBuilder::default();
    pb_unatt.add_wire("m1", "vdd", (-600, 200, 50, 500));
    let (tree_unatt, mut db_unatt) = pb_unatt.finish();
    db_unatt.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right_plus_wire".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 600, 300), (0, 200, 50, 500)]).to_proto()),
        ..Default::default()
    });
    let res_unatt = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_unatt,
        pdk: &pdk,
        drawing_bindings: &db_unatt,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        !res_unatt.passed,
        "private union of child site and unattached clipping wire extending outside child site \
         must fail"
    );
    assert!(
        res_unatt
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union"),
        "expected export_union diagnostic in {:?}",
        res_unatt.entries
    );

    // (e) Private site extending into an uncovered gap beyond `right` while
    //     incidentally clipped by `w` inside `right` MUST fail with `export_gap`
    //     (not falsely blaming `w` for `export_union`).
    let (tree_gap, mut db_gap) = build_clipping_parent();
    db_gap.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: "right_gap".to_string(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(0, 0, 800, 300)]).to_proto()),
        ..Default::default()
    });
    let res_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_gap,
        pdk: &pdk,
        drawing_bindings: &db_gap,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_gap.passed);
    assert!(
        res_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "expected export_gap diagnostic when missing area has no metal in {:?}",
        res_gap.entries
    );
}

#[test]
fn private_union_and_deferred_via_landing_allow_incidental_overlap_with_unselected_child_site() {
    use physical_interface_rust_proto::ledare::PrivateSite;

    let pdk = test_pdk(); // m1 min_width_nm = 200, via1 enc sides=20 ends=50.
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let mk_adj_child = |form: ConnectForm| {
        mk_iface(
            vec![mk_port(
                "vdd",
                false,
                vec![
                    mk_site("left", "m1", &[(-600, 0, 0, 300)], false, vec![]),
                    mk_site("right", "m1", &[(0, 0, 600, 300)], false, vec![]),
                ],
            )],
            vec![mk_connect("vdd", form, &["left", "right"])],
        )
    };
    let child_any = mk_adj_child(ConnectForm::CONNECT_FORM_ANY_OF);
    let child_all = mk_adj_child(ConnectForm::CONNECT_FORM_ALL_OF);
    let mod_one = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // (a) Private `union(left, run(b))` where `b` is genuinely joined to
    //     `X1.vdd:left` (400x130 overlap -> 400 >= 200 nm) and incidentally
    //     clips unselected `X1.vdd:right` by 190x130 nm (< 200 nm in both
    //     dimensions): one verified component covers the entire union -> PASS.
    let parent_m1 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-400, 170, 190, 500)], false, vec![])],
        )],
        vec![],
    );
    let build_joined_clip = || {
        let mut pb = ParentBuilder::default();
        let w = pb.add_wire("m1", "vdd", (-400, 170, 190, 500));
        pb.db.run_contributions[w as usize].run_id = "b".to_string();
        pb.finish()
    };

    let (tree_union_ok, mut db_union_ok) = build_joined_clip();
    db_union_ok.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 0, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_union_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union_ok,
        pdk: &pdk,
        drawing_bindings: &db_union_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_union_ok.passed,
        "private union(left, run(b)) wholly covered by one verified component must pass even when \
         b incidentally clips unselected X1.vdd:right by 190x130 nm: {:?}",
        res_union_ok.entries
    );

    // (b) Same clipping wire `b` joined to `left`, but private union adds an
    //     empty uncovered gap `(-800, 0, -600, 300)`: MUST fail with
    //     `export_gap` (NOT false `export_union` blaming clipped `right`).
    let (tree_union_gap, mut db_union_gap) = build_joined_clip();
    db_union_gap.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-800, 0, 0, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_union_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_union_gap,
        pdk: &pdk,
        drawing_bindings: &db_union_gap,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_union_gap.passed);
    assert!(
        res_union_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "uncovered gap with incidental clip on right must report export_gap, not export_union: \
         {:?}",
        res_union_gap.entries
    );

    // (c) Genuine unbridged private union spanning `left ∪ right ∪ b` (where
    //     NO single verified component covers the whole union) MUST STILL FAIL
    //     with `export_union` naming both `X1.vdd:left` and `X1.vdd:right`.
    let (tree_unbridged, mut db_unbridged) = build_joined_clip();
    db_unbridged.private_sites.push(PrivateSite {
        scope: "inner".to_string(),
        port: "vdd".to_string(),
        site_key: String::new(),
        layer: "m1".to_string(),
        region: MessageField::some(reg(&[(-600, 0, 600, 300), (-400, 170, 190, 500)]).to_proto()),
        ..Default::default()
    });
    let res_unbridged = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m1,
        tree: &tree_unbridged,
        pdk: &pdk,
        drawing_bindings: &db_unbridged,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_unbridged.passed);
    assert!(
        res_unbridged.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd:left")
                    && d.message.contains("X1.vdd:right")
            })
        }),
        "genuine unbridged private union must still fail export_union naming both operands: {:?}",
        res_unbridged.entries
    );

    // (d) Deferred via landing onto a cross-layer-bridged composite private
    //     site `union(left, b)` that incidentally clips unselected `right`:
    //     - `b` at `(0, 110, 190, 500)` abuts `left` on 190 nm (< 200 nm, NOT
    //       same-layer joined) and clips `right` by 190x190 nm (< 200 nm, NOT
    //       joined to `right`).
    //     - `v1` on `left` and `v_b` on `b` (above `right`) bridge `left` and
    //       `b` on M2 into ONE verified baseline component `C0`, leaving
    //       `right` isolated in `C1`.
    //     - Deferred via `v` lands with pad `(-80, 110, 120, 250)` and cut
    //       `(-30, 130, 70, 230)` straddling `left` and `b` (and overlapping
    //       `right` inside `b`'s clip): MUST PASS on `child_any`, and on
    //       `child_all` MUST NOT falsely bridge `X1.vdd:right` into `C0`!
    let parent_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-100, 110, 140, 250)], false, vec![])],
        )],
        vec![],
    );
    let build_deferred_clip = |include_right_in_private_site: bool| {
        let mut pb = ParentBuilder::default();
        let wb = pb.add_wire("m1", "vdd", (0, 110, 190, 500));
        pb.db.run_contributions[wb as usize].run_id = "b".to_string();
        // M2 bridge joining `left` and `b` into one baseline component `C0`.
        pb.add_scoped_via_pad("inner", "inner/v1", "m1", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_cut("inner", "inner/v1", "via1", "vdd", (-500, 100, -400, 200));
        pb.add_scoped_via_pad("inner", "inner/v1", "m2", "vdd", (-550, 50, -350, 250));
        pb.add_scoped_via_pad("inner", "inner/v_b", "m1", "vdd", (10, 320, 180, 480));
        pb.add_scoped_via_cut("inner", "inner/v_b", "via1", "vdd", (45, 350, 145, 450));
        pb.add_scoped_via_pad("inner", "inner/v_b", "m2", "vdd", (10, 320, 180, 480));
        pb.add_wire("m2", "vdd", (-550, 50, -350, 480));
        pb.add_wire("m2", "vdd", (-550, 320, 180, 480));
        // Outer deferred via `v` landing on `inner`'s private site across x=0.
        let feed = pb.add_wire("m2", "vdd", (-100, 110, 140, 250));
        pb.db.run_contributions[feed as usize].run_id = "feed".to_string();
        pb.add_via_pad("v", "m1", "vdd", (-80, 110, 120, 250));
        pb.add_via_cut("v", "via1", "vdd", (-30, 130, 70, 230));
        pb.add_via_pad("v", "m2", "vdd", (-80, 110, 120, 250));
        let (tree, mut db) = pb.finish();
        let ps_region = if include_right_in_private_site {
            reg(&[(-600, 0, 600, 300), (0, 110, 190, 500)])
        } else {
            reg(&[(-600, 0, 0, 300), (0, 110, 190, 500)])
        };
        db.private_sites.push(PrivateSite {
            scope: "inner".to_string(),
            port: "vdd".to_string(),
            site_key: String::new(),
            layer: "m1".to_string(),
            region: MessageField::some(ps_region.to_proto()),
            ..Default::default()
        });
        (tree, db)
    };

    let (tree_def_ok, db_def_ok) = build_deferred_clip(false);
    let res_def_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_ok,
        pdk: &pdk,
        drawing_bindings: &db_def_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_def_ok.passed,
        "deferred via landing onto verified composite private site clipping unselected right must \
         pass: {:?}",
        res_def_ok.entries
    );

    // With `all_of(["left", "right"])`, `v` still qualifies cleanly on `left ∪ b`
    // (zero `via_landing` violations), yet `v`'s cut overlapping `right` inside
    // `b` MUST NOT falsely attach to `X1.vdd:right` or bridge `right` into `C0`.
    let res_def_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_ok,
        pdk: &pdk,
        drawing_bindings: &db_def_ok,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(!res_def_all.passed);
    assert!(
        res_def_all
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:")),
        "valid composite via landing must not report via_landing: {:?}",
        res_def_all.entries
    );
    assert_eq!(
        res_def_all.derived_can_leave_open.get("vdd"),
        Some(&false),
        "deferred via on left ∪ b must not falsely bridge unselected X1.vdd:right"
    );
    assert!(
        res_def_all.entries.iter().any(|e| {
            e.key.starts_with("external_wiring:coverage:vdd:")
                && e.site_key == "right"
                && e.status.as_known()
                    == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        }),
        "X1.vdd:right must stay uncovered when only incidentally overlapped inside b: {:?}",
        res_def_all.entries
    );

    // (e) If the `PrivateSite` ITSELF is an invalid disconnected union
    //     (`left ∪ b ∪ right`), the deferred via MUST STILL BE REJECTED with
    //     `via_landing` alongside the private site's `export_union`.
    let (tree_def_bad_ps, db_def_bad_ps) = build_deferred_clip(true);
    let res_def_bad_ps = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_m2,
        tree: &tree_def_bad_ps,
        pdk: &pdk,
        drawing_bindings: &db_def_bad_ps,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_def_bad_ps.passed);
    assert!(
        res_def_bad_ps
            .entries
            .iter()
            .any(|e| e.key == "external_wiring:via_landing:vdd:m1:v"),
        "deferred via must not qualify on an invalid disconnected PrivateSite: {:?}",
        res_def_bad_ps.entries
    );
    assert!(
        res_def_bad_ps
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_union"),
        "invalid PrivateSite must still report export_union: {:?}",
        res_def_bad_ps.entries
    );

    // (f) Pass-1 same-layer wire+site composite via landing on `left ∪ b`
    //     where `b` is same-layer joined to `left` and clips `right`: `v`
    //     passes cleanly without `via_landing`, and never falsely bridges `right`.
    let mut pb_ws = ParentBuilder::default();
    let wb_ws = pb_ws.add_wire("m1", "vdd", (-250, 110, 190, 500));
    pb_ws.db.run_contributions[wb_ws as usize].run_id = "b".to_string();
    let feed_ws = pb_ws.add_wire("m2", "vdd", (-320, 110, 140, 250));
    pb_ws.db.run_contributions[feed_ws as usize].run_id = "feed".to_string();
    pb_ws.add_via_pad("v", "m1", "vdd", (-300, 110, 120, 250));
    pb_ws.add_via_cut("v", "via1", "vdd", (-30, 130, 70, 230));
    pb_ws.add_via_pad("v", "m2", "vdd", (-300, 110, 120, 250));
    let (tree_ws, db_ws) = pb_ws.finish();
    let parent_ws_m2 = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(-320, 110, 140, 250)], false, vec![])],
        )],
        vec![],
    );
    let res_ws_any = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_ws_m2,
        tree: &tree_ws,
        pdk: &pdk,
        drawing_bindings: &db_ws,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_ws_any.passed,
        "wire+site composite via landing on left ∪ b clipping right must pass: {:?}",
        res_ws_any.entries
    );
    let res_ws_all = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_ws_m2,
        tree: &tree_ws,
        pdk: &pdk,
        drawing_bindings: &db_ws,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_all,
        }],
    });
    assert!(!res_ws_all.passed);
    assert!(
        res_ws_all
            .entries
            .iter()
            .all(|e| !e.key.starts_with("external_wiring:via_landing:"))
    );
    assert_eq!(res_ws_all.derived_can_leave_open.get("vdd"), Some(&false));

    // (g) Public exported `union(left, run(b))` consistency: even when unbound
    //     `forwarded_copies` include both `left` and `right`, single-component
    //     coverage passes cleanly; adding an empty gap reports `export_gap`
    //     rather than falsely blaming clipped `right`.
    let push_both_fwds = |db: &mut DrawingBindings| {
        for (key, r) in [("left", (-600, 0, 0, 300)), ("right", (0, 0, 600, 300))] {
            db.forwarded_copies.push(ForwardedCopy {
                scope: "inner".to_string(),
                instance: "X1".to_string(),
                child_port: "vdd".to_string(),
                child_site_key: key.to_string(),
                parent_port: "vdd".to_string(),
                parent_site_key: String::new(),
                layer: "m1".to_string(),
                rect: MessageField::some(rect_pb(r.0, r.1, r.2, r.3)),
                region: MessageField::some(reg(&[r]).to_proto()),
                ..Default::default()
            });
        }
    };
    let pub_union_ok = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(-600, 0, 0, 300), (-400, 170, 190, 500)],
                false,
                vec![("X1", "vdd", "left")],
            )],
        )],
        vec![],
    );
    let (tree_pub, mut db_pub) = build_joined_clip();
    push_both_fwds(&mut db_pub);
    let res_pub_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &pub_union_ok,
        tree: &tree_pub,
        pdk: &pdk,
        drawing_bindings: &db_pub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(
        res_pub_ok.passed,
        "public union(left, run(b)) with incidental forwarded overlap on right must pass: {:?}",
        res_pub_ok.entries
    );

    let pub_union_gap = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(-800, 0, 0, 300), (-400, 170, 190, 500)],
                false,
                vec![("X1", "vdd", "left")],
            )],
        )],
        vec![],
    );
    let res_pub_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &pub_union_gap,
        tree: &tree_pub,
        pdk: &pdk,
        drawing_bindings: &db_pub,
        top_module: &mod_one,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_any,
        }],
    });
    assert!(!res_pub_gap.passed);
    assert!(
        res_pub_gap
            .entries
            .iter()
            .flat_map(|e| e.diagnostics.iter())
            .any(|d| d.rule == "export_gap"),
        "public union(left, run(b), gap) with incidental clip on right must report export_gap: \
         {:?}",
        res_pub_gap.entries
    );
}
