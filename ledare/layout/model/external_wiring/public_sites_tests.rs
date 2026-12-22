// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Published sites that are unions of child sites, forwarded copies and parent
//! metal.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::Transform;
use physical_interface_rust_proto::ledare::{ConnectForm, ForwardedCopy};

use crate::testing::{
    ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, rect_pb, reg, test_pdk,
};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn export_union_rejects_unbridged_adjacent_sites_and_cross_layer_gap() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Two adjacent sites of ONE child forming a rectangle [0, 600]x[0, 300] on m2.
    let child_adj = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![
                mk_site("a", "m2", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("b", "m2", &[(300, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let parent_union = mk_iface(
        vec![mk_port(
            "p",
            false,
            vec![mk_site(
                "",
                "m2",
                &[(0, 0, 600, 300)],
                false,
                vec![("X1", "p", "a"), ("X1", "p", "b")],
            )],
        )],
        vec![],
    );
    let module = mk_module(&["p"], &[("X1", &[("p", "p")])]);

    // (a) No external join -> REJECTED (`export_union`), naming both operands!
    let (tree, db) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_adj,
        }],
    });
    assert!(
        !res.passed,
        "unbridged union across two child sites must fail"
    );
    assert!(res.entries.iter().any(|e| {
        e.diagnostics.iter().any(|d| {
            d.rule == "export_union" && d.message.contains("X1.p:a") && d.message.contains("X1.p:b")
        })
    }));

    // (b) External m3 bridge via two valid via2 landings -> adjacent m2 union PASSES!
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "p", (0, 0, 600, 300));
    pb.add_via_pad("v_a", "m2", "p", (50, 80, 250, 220));
    pb.add_via_cut("v_a", "via2", "p", (100, 100, 200, 200));
    pb.add_via_pad("v_a", "m3", "p", (50, 80, 250, 220));
    pb.add_via_pad("v_b", "m2", "p", (350, 80, 550, 220));
    pb.add_via_cut("v_b", "via2", "p", (400, 100, 500, 200));
    pb.add_via_pad("v_b", "m3", "p", (350, 80, 550, 220));
    let (tree_br, db_br) = pb.finish();
    let res_br = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_br,
        pdk: &pdk,
        drawing_bindings: &db_br,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_adj,
        }],
    });
    assert!(
        res_br.passed,
        "externally bridged adjacent union must pass: {:?}",
        res_br.entries
    );

    // (c) External m3 bridge across a GAP on m2 ([200, 300] missing on m2) -> REJECTED
    //     (`export_gap`: another layer's bridge cannot fill an m2 gap!).
    let child_gap = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![
                mk_site("a", "m2", &[(0, 0, 260, 300)], false, vec![]),
                mk_site("b", "m2", &[(340, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "p",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["a", "b"],
        )],
    );
    let mut pb_gap = ParentBuilder::default();
    pb_gap.add_wire("m3", "p", (0, 0, 600, 300));
    pb_gap.add_via_pad("v_a", "m2", "p", (30, 80, 230, 220));
    pb_gap.add_via_cut("v_a", "via2", "p", (80, 100, 180, 200));
    pb_gap.add_via_pad("v_a", "m3", "p", (30, 80, 230, 220));
    pb_gap.add_via_pad("v_b", "m2", "p", (370, 80, 570, 220));
    pb_gap.add_via_cut("v_b", "via2", "p", (420, 100, 520, 200));
    pb_gap.add_via_pad("v_b", "m3", "p", (370, 80, 570, 220));
    let (tree_gap, db_gap) = pb_gap.finish();
    let res_gap = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_gap,
        pdk: &pdk,
        drawing_bindings: &db_gap,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_gap,
        }],
    });
    assert!(
        !res_gap.passed,
        "m3 bridge cannot fill a gap in an advertised m2 site"
    );
    assert!(
        res_gap
            .entries
            .iter()
            .any(|e| { e.diagnostics.iter().any(|d| d.rule == "export_gap") })
    );
}

#[test]
fn private_pass_through_forwarded_copies_preserve_child_site_support_without_bridging() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // 1. Checked child `X1` placed inside a private subcell whose `pass_through`
    //    forwards `a`, `vdd`, `vss` into merged `DrawingBindings.forwarded_copies`
    //    while parent's authored `contact_set` exports omit explicit `site.origins`.
    let child = mk_iface(
        vec![
            mk_port(
                "a",
                true,
                vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
            ),
            mk_port(
                "y",
                true,
                vec![mk_site("", "m2", &[(300, 0, 500, 300)], false, vec![])],
            ),
            mk_port(
                "vdd",
                true,
                vec![mk_site("", "m3", &[(0, 400, 500, 700)], false, vec![])],
            ),
            mk_port(
                "vss",
                true,
                vec![mk_site("", "m3", &[(0, -300, 500, 0)], false, vec![])],
            ),
        ],
        vec![],
    );
    let parent = mk_iface(
        vec![
            mk_port(
                "a",
                false,
                vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
            ),
            mk_port(
                "vdd",
                false,
                vec![mk_site("", "m3", &[(0, 400, 500, 700)], false, vec![])],
            ),
            mk_port(
                "vss",
                false,
                vec![mk_site("", "m3", &[(0, -300, 500, 0)], false, vec![])],
            ),
        ],
        vec![],
    );
    let module = mk_module(
        &["a", "vdd", "vss"],
        &[(
            "X1",
            &[("a", "a"), ("y", "X1.y"), ("vdd", "vdd"), ("vss", "vss")],
        )],
    );
    let mut open_pins = BTreeSet::new();
    open_pins.insert(("X1".to_string(), "y".to_string()));

    let mut pb = ParentBuilder::default();
    pb.add_forwarded_copy_origin(("X1", "a", ""), ("a", ""), "m2", (0, 0, 200, 300));
    pb.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 500, 700));
    pb.add_forwarded_copy_origin(("X1", "vss", ""), ("vss", ""), "m3", (0, -300, 500, 0));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &open_pins,
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res.passed,
        "private pass_through exports backed by merged forwarded_copies must pass: {:?}",
        res.entries
    );

    // 2. Forwarded copies must NEVER bridge two disconnected child sites into
    //    one published union site without a genuine external parent join.
    let child_dual = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m3", &[(0, 400, 300, 700)], false, vec![]),
                mk_site("right", "m3", &[(300, 400, 600, 700)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_union = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m3", &[(0, 400, 600, 700)], false, vec![])],
        )],
        vec![],
    );
    let mod_dual = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    let mut pb_unbridged = ParentBuilder::default();
    pb_unbridged.add_forwarded_copy_origin(
        ("X1", "vdd", "left"),
        ("vdd", ""),
        "m3",
        (0, 400, 300, 700),
    );
    pb_unbridged.add_forwarded_copy_origin(
        ("X1", "vdd", "right"),
        ("vdd", ""),
        "m3",
        (300, 400, 600, 700),
    );
    let (tree_unbr, db_unbr) = pb_unbridged.finish();
    let res_unbr = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_unbr,
        pdk: &pdk,
        drawing_bindings: &db_unbr,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_dual,
        }],
    });
    assert!(
        !res_unbr.passed,
        "forwarded copies across two unbridged child sites must still fail export_union"
    );
    assert!(res_unbr.entries.iter().any(|e| {
        e.diagnostics
            .iter()
            .any(|d| d.rule == "export_union" && d.message.contains("X1.vdd:left"))
    }));

    // 3. Forwarded copy unioned with a genuine abutting parent wire in the same
    //    component passes, while a disconnected wire fails.
    let child_single = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m3", &[(0, 400, 300, 700)], false, vec![])],
        )],
        vec![],
    );
    let mut pb_ext_ok = ParentBuilder::default();
    pb_ext_ok.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 300, 700));
    pb_ext_ok.add_wire("m3", "vdd", (300, 400, 600, 700));
    let (tree_ext_ok, db_ext_ok) = pb_ext_ok.finish();
    let res_ext_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_ext_ok,
        pdk: &pdk,
        drawing_bindings: &db_ext_ok,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_single,
        }],
    });
    assert!(
        res_ext_ok.passed,
        "forwarded copy extended by abutting parent wire must pass: {:?}",
        res_ext_ok.entries
    );

    let mut pb_ext_bad = ParentBuilder::default();
    pb_ext_bad.add_forwarded_copy_origin(("X1", "vdd", ""), ("vdd", ""), "m3", (0, 400, 300, 700));
    // Corner-only wire at `(300, 700)` cannot join the forwarded child site.
    pb_ext_bad.add_wire("m3", "vdd", (300, 700, 600, 1000));
    let (tree_ext_bad, db_ext_bad) = pb_ext_bad.finish();
    let res_ext_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_union,
        tree: &tree_ext_bad,
        pdk: &pdk,
        drawing_bindings: &db_ext_bad,
        top_module: &mod_dual,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_single,
        }],
    });
    assert!(
        !res_ext_bad.passed,
        "forwarded copy with uncovered/disconnected extension must fail"
    );
}

#[test]
fn mixed_explicit_and_forwarded_copy_union_resolves_together() {
    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child_left = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(0, 0, 200, 400)], false, vec![])],
        )],
        vec![],
    );
    let child_right = mk_iface(
        vec![mk_port(
            "vdd",
            true,
            vec![mk_site("", "m1", &[(800, 0, 1000, 400)], false, vec![])],
        )],
        vec![],
    );
    let parent_mod = mk_module(
        &["vdd"],
        &[("X1", &[("vdd", "vdd")]), ("X2", &[("vdd", "vdd")])],
    );

    // Parent exports union of private pass_through copy of X1.vdd (only in
    // `forwarded_copies`, NOT in `site.origins`), an M1 bridge `[200, 800]`,
    // and explicit direct child origin `X2.vdd` (in `site.origins`).
    let mixed_site = mk_site(
        "",
        "m1",
        &[(0, 0, 1000, 400)],
        false,
        vec![("X2", "vdd", "")],
    );
    let parent_iface = mk_iface(vec![mk_port("vdd", false, vec![mixed_site])], vec![]);

    let push_fc = |pb: &mut ParentBuilder| {
        pb.add_forwarded_copy("m1", "vdd", (0, 0, 200, 400));
        pb.db.forwarded_copies.push(ForwardedCopy {
            scope: "sub".to_string(),
            instance: "X1".to_string(),
            child_port: "vdd".to_string(),
            child_site_key: String::new(),
            parent_port: "vdd".to_string(),
            parent_site_key: String::new(),
            layer: "m1".to_string(),
            rect: MessageField::some(rect_pb(0, 0, 200, 400)),
            region: MessageField::some(reg(&[(0, 0, 200, 400)]).to_proto()),
            ..Default::default()
        });
    };

    // 1. Bridged mixed-origin union MUST pass.
    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (200, 0, 800, 400));
    push_fc(&mut pb_ok);
    let (tree_ok, db_ok) = pb_ok.finish();
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_ok,
        pdk: &pdk,
        drawing_bindings: &db_ok,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(
        res_ok.passed,
        "bridged mixed explicit + forwarded-copy union must pass: {:?}",
        res_ok.entries
    );

    // 2. Unbridged mixed-origin union (corner-only wire, no external join)
    //    MUST fail with `export_union` naming BOTH X1.vdd and X2.vdd.
    let mut pb_bad = ParentBuilder::default();
    pb_bad.add_wire("m1", "vdd", (200, 400, 800, 800));
    push_fc(&mut pb_bad);
    let (tree_bad, db_bad) = pb_bad.finish();
    let res_bad = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree_bad,
        pdk: &pdk,
        drawing_bindings: &db_bad,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_left,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &child_right,
            },
        ],
    });
    assert!(!res_bad.passed);
    assert!(
        res_bad.entries.iter().any(|e| {
            e.diagnostics.iter().any(|d| {
                d.rule == "export_union"
                    && d.message.contains("X1.vdd")
                    && d.message.contains("X2.vdd")
            })
        }),
        "expected export_union naming both X1.vdd and X2.vdd, got {:?}",
        res_bad.entries
    );
}
