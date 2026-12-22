// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The declaring and using locations of each kind of diagnostic.

use std::collections::BTreeSet;

use buffa::MessageField;
use geometry::Transform;
use physical_interface_rust_proto::ledare::{ConnectForm, InterfaceCheckStatus};

use crate::locations::LocationLookup;
use crate::testing::{ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, test_pdk};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn failure_diagnostics_populate_declaring_and_using_source_locations() {
    use physical_interface_rust_proto::ledare::{
        PlacedInstanceBinding, SourceHandle, SourceLocation,
    };

    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(0, 0, 200, 400)], false, vec![]),
                mk_site("right", "m4", &[(800, 0, 1000, 400)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_mod = mk_module(&["vdd"], &[("XL", &[("vdd", "vdd")])]);

    let mut pb = ParentBuilder::default();
    pb.add_wire("m4", "vdd", (0, 0, 400, 400));
    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "vdd".to_string(),
        kind: "port".to_string(),
        location: MessageField::some(SourceLocation {
            file: "top.stk.star".to_string(),
            line: 49,
            column: 13,
            end_line: 49,
            end_column: 55,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "XL".to_string(),
        kind: "instance".to_string(),
        location: MessageField::some(SourceLocation {
            file: "top.stk.star".to_string(),
            line: 13,
            column: 1,
            end_line: 13,
            end_column: 1,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.instances.push(PlacedInstanceBinding {
        instance: "XL".to_string(),
        child_target_label: "//pkg:buf".to_string(),
        ..Default::default()
    });

    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m4", &[(0, 0, 400, 400)], false, vec![])],
        )],
        vec![],
    );

    // 1. connect_coverage violation populates both declaring_location and using_location.
    let res_cov = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res_cov.passed);
    let cov_diag = res_cov
        .entries
        .iter()
        .flat_map(|e| e.diagnostics.iter())
        .find(|d| d.rule == "connect_coverage")
        .expect("connect_coverage diagnostic");
    let decl = cov_diag
        .declaring_location
        .as_option()
        .expect("declaring_location");
    let use_loc = cov_diag.using_location.as_option().expect("using_location");
    assert_eq!((decl.file.as_str(), decl.line), ("top.stk.star", 49));
    assert_eq!((use_loc.file.as_str(), use_loc.line), ("top.stk.star", 13));

    // 2. no_connect violation populates both declaring_location and using_location.
    let mut open_pins = BTreeSet::new();
    open_pins.insert(("XL".to_string(), "vdd".to_string()));
    let res_open = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &open_pins,
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(!res_open.passed);
    let nc_diag = res_open
        .entries
        .iter()
        .flat_map(|e| e.diagnostics.iter())
        .find(|d| d.rule == "no_connect")
        .expect("no_connect diagnostic");
    assert_eq!(
        nc_diag
            .declaring_location
            .as_option()
            .expect("no_connect declaring_location")
            .file,
        "//pkg:buf"
    );
    let nc_use = nc_diag
        .using_location
        .as_option()
        .expect("no_connect using_location");
    assert_eq!((nc_use.file.as_str(), nc_use.line), ("top.stk.star", 13));
}

#[test]
fn repeated_connect_declarations_preserve_distinct_locations_and_partial_witnesses() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };
    let child_xl = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m4", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let child_xr = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(800, 0, 1000, 300)], false, vec![]),
                mk_site("right", "m4", &[(1200, 0, 1400, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent_mod = mk_module(
        &["vdd"],
        &[("XL", &[("vdd", "vdd")]), ("XR", &[("vdd", "vdd")])],
    );
    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site(
                    "Lleft",
                    "m4",
                    &[(0, 0, 200, 300)],
                    false,
                    vec![("XL", "vdd", "left")],
                ),
                mk_site(
                    "Lright",
                    "m4",
                    &[(400, 0, 600, 300)],
                    false,
                    vec![("XL", "vdd", "right")],
                ),
                mk_site(
                    "Rleft",
                    "m4",
                    &[(800, 0, 1000, 300)],
                    false,
                    vec![("XR", "vdd", "left")],
                ),
                mk_site(
                    "Rright",
                    "m4",
                    &[(1200, 0, 1400, 300)],
                    true,
                    vec![("XR", "vdd", "right")],
                ),
            ],
        )],
        vec![
            mk_connect("vdd", ConnectForm::CONNECT_FORM_ALL_OF, &["Lleft"]),
            mk_connect(
                "vdd",
                ConnectForm::CONNECT_FORM_ANY_OF,
                &["Lright", "Rleft"],
            ),
        ],
    );

    // Join XL.vdd:left and XR.vdd:right on M4 above the other two sites.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m4", "vdd", (0, 200, 200, 600));
    pb.add_wire("m4", "vdd", (0, 400, 1400, 600));
    pb.add_wire("m4", "vdd", (1200, 200, 1400, 600));
    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: physical_interface::connect_source_handle(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["Lleft".to_string()],
        ),
        kind: "connect".to_string(),
        location: MessageField::some(SourceLocation {
            file: "cmp.stk.star".to_string(),
            line: 53,
            column: 13,
            end_line: 53,
            end_column: 47,
            ..Default::default()
        }),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: physical_interface::connect_source_handle(
            "vdd",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["Lright".to_string(), "Rleft".to_string()],
        ),
        kind: "connect".to_string(),
        location: MessageField::some(SourceLocation {
            file: "cmp.stk.star".to_string(),
            line: 54,
            column: 13,
            end_line: 54,
            end_column: 57,
            ..Default::default()
        }),
        ..Default::default()
    });

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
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
    assert!(!res.passed);

    // 1. Both failing diagnostics must point to line 54 (not line 53).
    let failed: Vec<_> = res
        .entries
        .iter()
        .filter(|e| {
            e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
        })
        .collect();
    assert_eq!(failed.len(), 2, "expected 2 failing choices: {failed:?}");
    for entry in &failed {
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        let decl = diag
            .declaring_location
            .as_option()
            .expect("declaring_location");
        assert_eq!(
            (decl.file.as_str(), decl.line),
            ("cmp.stk.star", 54),
            "failing branch must attribute to the insufficient any_of on line 54"
        );
    }

    // 2. Both satisfied choices (`XL.vdd:left`, `XR.vdd:right`) must remain
    //    reported with non-empty component_paths and covering_requirements.
    let covered: Vec<_> = res
        .entries
        .iter()
        .filter(|e| {
            e.status.as_known()
                == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
        })
        .collect();
    assert_eq!(
        covered.len(),
        2,
        "expected 2 covered choices preserved alongside failures: {covered:?}"
    );
    for (inst, sk) in [("XL", "left"), ("XR", "right")] {
        let entry = covered
            .iter()
            .find(|e| e.occurrence_path == inst && e.site_key == sk)
            .unwrap_or_else(|| panic!("missing covered witness for {inst}.vdd:{sk}"));
        assert!(!entry.component_paths.is_empty());
        assert_eq!(
            entry.covering_requirements,
            vec!["connect(port(\"vdd\"), all_of = [\"Lleft\"])".to_string()]
        );
    }
}

#[test]
fn nested_private_via_and_terminal_diagnostics_normalize_scope_prefix_and_key() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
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

    let mk_loc = |line: u32| SourceLocation {
        file: "nested.stk.star".to_string(),
        line,
        column: 5,
        end_line: line,
        end_column: 35,
        ..Default::default()
    };

    for (scope, via_name, expected_key, expected_line) in [
        (
            "outer",
            "outer/v",
            "external_wiring:via_landing:vdd:m1:outer/v",
            36u32,
        ),
        (
            "a/b",
            "a/b/v",
            "external_wiring:via_landing:vdd:m1:a/b/v",
            42u32,
        ),
    ] {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m2", "vdd", (-200, 50, 200, 250));
        pb.add_scoped_via_pad(scope, via_name, "m1", "vdd", (-150, 50, 150, 250));
        pb.add_scoped_via_cut(scope, via_name, "via1", "vdd", (-50, 100, 50, 200));
        pb.add_scoped_via_pad(scope, via_name, "m2", "vdd", (-150, 50, 150, 250));
        let (tree, mut db) = pb.finish();

        // Populate source handles in multiple scopes (including decoys in root
        // and sibling scopes) to ensure exact scope-normalized resolution.
        db.source_handles.push(SourceHandle {
            handle: "X1".to_string(),
            kind: "instance".to_string(),
            scope: format!("{scope}/inner"),
            location: MessageField::some(mk_loc(12)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(99)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: "other".to_string(),
            location: MessageField::some(mk_loc(88)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "v".to_string(),
            kind: "via".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(expected_line)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "tap_row".to_string(),
            kind: "device".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(11)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "tap_row".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(77)),
            ..Default::default()
        });

        let lookup = LocationLookup::new(&db);
        assert_eq!(
            lookup
                .terminal_use(scope, &format!("{scope}/tap_row"))
                .map(|l| l.line),
            Some(77),
            "terminal_use must strip leading scope prefix before lookup"
        );
        assert_eq!(
            lookup.terminal_use(scope, "tap_row").map(|l| l.line),
            Some(77)
        );

        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_m2,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &mod_one,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child_split,
            }],
        });
        assert!(!res.passed);
        let entry = res
            .entries
            .iter()
            .find(|e| e.key == expected_key)
            .unwrap_or_else(|| {
                panic!(
                    "expected non-duplicated via_landing key {expected_key:?}, got {:?}",
                    res.entries.iter().map(|e| &e.key).collect::<Vec<_>>()
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "via_landing")
            .expect("via_landing diagnostic");
        assert_eq!(
            diag.declaring_location.as_option().map(|l| l.line),
            Some(12),
            "declaring_location must point to instance X1"
        );
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "using_location must resolve nested via handle in scope {scope:?}"
        );
    }
}

#[test]
fn terminal_piece_diagnostics_resolve_row_named_and_device_named_owners_across_scopes() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "out_split.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Wire scoped subcell terminals (`receiver/pmos` -> MP.g, `receiver/nmos` -> MN.g)
    // plus an unnamed-row fallback terminal (`owner = "rows"`, `endpoints = ["MD.g"]`)
    // ONLY to `XL.y:left` while exporting `XL.y:right`.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "yl", (0, 0, 300, 600));
    pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
    pb.add_wire("m1", "yl", (0, 400, 1000, 600));

    let push_scoped_term =
        |pb: &mut ParentBuilder, piece_id: &str, scope: &str, owner: &str, ep: &str, x0: i64| {
            let idx = pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            idx
        };

    push_scoped_term(&mut pb, "receiver/t:0", "receiver", "pmos", "MP.g", 100);
    push_scoped_term(&mut pb, "receiver/t:1", "receiver", "nmos", "MN.g", 400);
    push_scoped_term(&mut pb, "t:2", "", "rows", "MD.g", 700);

    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "yl".to_string(),
        kind: "port".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(121)),
        ..Default::default()
    });
    // Decoy root handles with same row names to verify scope resolution.
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(99)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "nmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MD".to_string(),
        kind: "device".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(44)),
        ..Default::default()
    });

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mod_split,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_dual_any,
        }],
    });
    assert!(!res.passed);

    for (endpoint, expected_line) in [("MP.g", 15u32), ("MN.g", 16u32), ("MD.g", 44u32)] {
        let entry = res
            .entries
            .iter()
            .find(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.required_declaration.contains(endpoint)
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing violated coverage entry for `{endpoint}` in {:?}",
                    res.entries
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        assert_eq!(
            diag.declaring_location.as_option().map(|l| l.line),
            Some(121),
            "{endpoint}: declaring_location must point to expose(port(\"yl\"), ...)"
        );
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "{endpoint}: using_location must point to exact row declaration line {expected_line}"
        );
    }
}

#[test]
fn row_name_colliding_with_schematic_device_resolves_to_owning_row_not_device() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "terminal_loc_collision.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Wire `receiver/pmos` (holding `MP`, line 15), `receiver/MP` (NMOS row
    // named `"MP"` holding `MN`, line 16), a dummy gate in `receiver/MP`, and
    // an unnamed-row terminal holding `MN` ONLY to `XL.y:left` while exporting
    // `XL.y:right`.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m3", "yl", (0, 0, 300, 600));
    pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
    pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
    pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
    pb.add_wire("m1", "yl", (0, 400, 1400, 600));

    let push_scoped_term =
        |pb: &mut ParentBuilder, piece_id: &str, scope: &str, owner: &str, ep: &str, x0: i64| {
            let idx = pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            idx
        };

    push_scoped_term(&mut pb, "receiver/t:0", "receiver", "pmos", "MP.g", 100);
    push_scoped_term(&mut pb, "receiver/t:1", "receiver", "MP", "MN.g", 400);
    push_scoped_term(
        &mut pb,
        "receiver/t:2",
        "receiver",
        "MP",
        "dummy:gate:receiver/MP:yl",
        700,
    );
    push_scoped_term(&mut pb, "receiver/t:3", "receiver", "rows", "MN.s", 1000);

    let (tree, mut db) = pb.finish();
    db.source_handles.push(SourceHandle {
        handle: "yl".to_string(),
        kind: "port".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(116)),
        ..Default::default()
    });
    // Decoy root row named `"MP"` to verify scope isolation.
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "row".to_string(),
        scope: String::new(),
        location: MessageField::some(mk_loc(99)),
        ..Default::default()
    });
    // PMOS row `"pmos"` at line 15 holds schematic device `"MP"`.
    db.source_handles.push(SourceHandle {
        handle: "pmos".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "device".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(15)),
        ..Default::default()
    });
    // NMOS row named `"MP"` at line 16 holds schematic device `"MN"`.
    db.source_handles.push(SourceHandle {
        handle: "MP".to_string(),
        kind: "row".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });
    db.source_handles.push(SourceHandle {
        handle: "MN".to_string(),
        kind: "device".to_string(),
        scope: "receiver".to_string(),
        location: MessageField::some(mk_loc(16)),
        ..Default::default()
    });

    let lookup = LocationLookup::new(&db);
    assert_eq!(
        lookup.terminal_use("receiver", "MP").map(|l| l.line),
        Some(16),
        "terminal_use must prefer row namespace (`MP` at line 16) over colliding device (`MP` at line 15)"
    );

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &mod_split,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "XL",
            transform: id_tf,
            interface: &child_dual_any,
        }],
    });
    assert!(!res.passed);

    for (endpoint, expected_line) in [
        ("MP.g", 15u32),
        ("MN.g", 16u32),
        ("dummy:gate:receiver/MP:yl", 16u32),
        ("MN.s", 16u32),
    ] {
        let entry = res
            .entries
            .iter()
            .find(|e| {
                e.status.as_known() == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                    && e.required_declaration.contains(endpoint)
            })
            .unwrap_or_else(|| {
                panic!(
                    "missing violated coverage entry for `{endpoint}` in {:?}",
                    res.entries
                )
            });
        let diag = entry
            .diagnostics
            .iter()
            .find(|d| d.rule == "connect_coverage")
            .expect("connect_coverage diagnostic");
        assert_eq!(
            diag.using_location.as_option().map(|l| l.line),
            Some(expected_line),
            "{endpoint}: using_location must resolve to line {expected_line}, got {:?}",
            diag.using_location
        );
    }
}

#[test]
fn explicit_row_named_rows_resolves_to_owning_row_and_stays_distinct_from_fallback() {
    use physical_interface_rust_proto::ledare::{SourceHandle, SourceLocation};

    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    let child_dual_any = mk_iface(
        vec![mk_port(
            "y",
            false,
            vec![
                mk_site("left", "m3", &[(0, 0, 300, 300)], false, vec![]),
                mk_site("right", "m3", &[(600, 0, 900, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "y",
            ConnectForm::CONNECT_FORM_ANY_OF,
            &["left", "right"],
        )],
    );
    let mod_split = mk_module(&["yl"], &[("XL", &[("y", "yl")])]);
    let parent_iface = mk_iface(
        vec![mk_port(
            "yl",
            false,
            vec![mk_site(
                "",
                "m3",
                &[(600, 0, 900, 300)],
                false,
                vec![("XL", "y", "right")],
            )],
        )],
        vec![],
    );

    let mk_loc = |line: u32| SourceLocation {
        file: "units_rows_name.stk.star".to_string(),
        line,
        column: 1,
        end_line: line,
        end_column: 1,
        ..Default::default()
    };

    // Exercise both single-level (`""`) and nested (`"outer/bank"`) scopes.
    for scope in ["", "outer/bank"] {
        let mut pb = ParentBuilder::default();
        pb.add_wire("m3", "yl", (0, 0, 300, 600));
        pb.add_via_pad("v_l", "m1", "yl", (0, 400, 300, 600));
        pb.add_via_cut("v_l", "via1", "yl", (100, 450, 200, 550));
        pb.add_via_pad("v_l", "m2", "yl", (0, 400, 300, 600));
        pb.add_via_cut("v_l", "via2", "yl", (100, 450, 200, 550));
        pb.add_via_pad("v_l", "m3", "yl", (0, 400, 300, 600));
        pb.add_wire("m1", "yl", (0, 400, 1600, 600));

        let push_term = |pb: &mut ParentBuilder,
                         piece_id: &str,
                         owner: &str,
                         fallback_owner: bool,
                         ep: &str,
                         x0: i64| {
            pb.add_terminal(piece_id, &[ep], "poly", "yl", (x0, 400, x0 + 200, 600));
            pb.add_via_cut(
                &format!("c_{piece_id}"),
                "contact",
                "yl",
                (x0 + 50, 450, x0 + 150, 550),
            );
            let tp = pb.db.terminal_pieces.last_mut().unwrap();
            tp.scope = scope.to_string();
            tp.owner = owner.to_string();
            tp.fallback_owner = fallback_owner;
        };

        // 1. C1.a in `upper` (line 133).
        push_term(&mut pb, "t:upper_c1", "upper", false, "C1.a", 100);
        // 2. C1.a in user-declared row literally named `"rows"` (line 139).
        push_term(&mut pb, "t:rows_c1", "rows", false, "C1.a", 400);
        // 3. MD.g in an unnamed native fallback shape (`owner = "rows"`,
        //    `fallback_owner = true`) whose device declaration is at line 44.
        push_term(&mut pb, "t:fallback_md", "rows", true, "MD.g", 700);
        // 4. Dummy gate owned by user row `"rows"` (line 139).
        push_term(
            &mut pb,
            "t:rows_dummy",
            "rows",
            false,
            "dummy:gate:rows:yl",
            1000,
        );
        // 5. Fallback unnamed dummy (`fallback_owner = true`, no schematic device)
        //    must NOT falsely resolve to user row `"rows"` at line 139.
        push_term(
            &mut pb,
            "t:fallback_dummy",
            "rows",
            true,
            "dummy:gate:unowned:yl",
            1300,
        );

        let (tree, mut db) = pb.finish();
        db.source_handles.push(SourceHandle {
            handle: "yl".to_string(),
            kind: "port".to_string(),
            scope: String::new(),
            location: MessageField::some(mk_loc(175)),
            ..Default::default()
        });
        if !scope.is_empty() {
            // Decoy root handles with identical names to verify scope isolation.
            db.source_handles.push(SourceHandle {
                handle: "rows".to_string(),
                kind: "row".to_string(),
                scope: String::new(),
                location: MessageField::some(mk_loc(999)),
                ..Default::default()
            });
            db.source_handles.push(SourceHandle {
                handle: "C1".to_string(),
                kind: "device".to_string(),
                scope: String::new(),
                location: MessageField::some(mk_loc(998)),
                ..Default::default()
            });
        }
        db.source_handles.push(SourceHandle {
            handle: "upper".to_string(),
            kind: "row".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(133)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "C1".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(133)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "rows".to_string(),
            kind: "row".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(139)),
            ..Default::default()
        });
        db.source_handles.push(SourceHandle {
            handle: "MD".to_string(),
            kind: "device".to_string(),
            scope: scope.to_string(),
            location: MessageField::some(mk_loc(44)),
            ..Default::default()
        });

        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent_iface,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &mod_split,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "XL",
                transform: id_tf,
                interface: &child_dual_any,
            }],
        });
        assert!(!res.passed);

        for (piece_id, expected_line) in [
            ("t:upper_c1", 133u32),
            ("t:rows_c1", 139u32),
            ("t:fallback_md", 44u32),
            ("t:rows_dummy", 139u32),
            ("t:fallback_dummy", 175u32),
        ] {
            let entry = res
                .entries
                .iter()
                .find(|e| {
                    e.status.as_known()
                        == Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_VIOLATED)
                        && e.site_key == piece_id
                })
                .unwrap_or_else(|| {
                    panic!(
                        "scope={scope:?}: missing violated coverage entry for `{piece_id}` in {:?}",
                        res.entries
                    )
                });
            let diag = entry
                .diagnostics
                .iter()
                .find(|d| d.rule == "connect_coverage")
                .expect("connect_coverage diagnostic");
            assert_eq!(
                diag.using_location.as_option().map(|l| l.line),
                Some(expected_line),
                "scope={scope:?}, piece={piece_id}: expected using_location line {expected_line}, \
                 got {:?}",
                diag.using_location
            );
        }
    }
}
