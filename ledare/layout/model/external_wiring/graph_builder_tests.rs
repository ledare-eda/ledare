// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What joins on one layer: wires and terminals with sites, sites of different
//! instances at a mating seam, and parent wires with each other; and that via
//! pads, finishing and forwarded copies do not.

use std::collections::BTreeSet;

use geometry::Transform;
use physical_interface_rust_proto::ledare::{ConnectForm, FinishingKind, InterfaceCheckStatus};

use crate::testing::{ParentBuilder, mk_connect, mk_iface, mk_module, mk_port, mk_site, test_pdk};
use crate::{ExternalWiringInput, PlacedChildInput, check_external_wiring};

#[test]
fn via_pad_is_never_retried_as_same_layer_wire_unlike_genuine_wire_at_same_rect() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();
    let child = mk_iface(
        vec![mk_port(
            "a",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let parent = mk_iface(
        vec![mk_port(
            "a",
            false,
            vec![mk_site("", "m2", &[(200, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["a"], &[("X1", &[("a", "a")])]);

    // Case 1: Genuine parent wire [200, 600]x[0, 300] overlapping child site on
    // [200, 300]x[0, 300] (vertical span 300 >= 200) -> PASSES.
    let mut pb = ParentBuilder::default();
    pb.add_wire("m2", "a", (200, 0, 600, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(res.passed, "genuine wire must attach: {:?}", res.entries);

    // Case 2: ViaPad at the EXACT same overlap [200, 400]x[0, 300] (hanging outside
    // child site, no cut inside site) connected to parent wire [350, 600]x[0, 300]
    // -> FAILS because ViaPad is NEVER retried as a same-layer wire!
    let mut pb = ParentBuilder::default();
    pb.add_via_pad("v_pad_only", "m2", "a", (200, 0, 400, 300));
    pb.add_wire("m2", "a", (350, 0, 600, 300));
    let (tree, db) = pb.finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        !res.passed,
        "via pad must never be retried as a same-layer wire"
    );
}

#[test]
fn direct_mating_seam_joins_different_instances_but_never_same_instance() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Two distinct instances X1 and X2 abutting along x = 300, y in [0, 300]
    // on an internal net `mid` -> PASSES via direct mating seam!
    let child_left = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
        )],
        vec![],
    );
    let child_right = mk_iface(
        vec![mk_port(
            "p",
            true,
            vec![mk_site("", "m2", &[(300, 0, 600, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&[], &[("X1", &[("p", "mid")]), ("X2", &[("p", "mid")])]);
    let (tree, db) = ParentBuilder::default().finish();
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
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
        res.passed,
        "direct mating seam across instances must pass: {:?}",
        res.entries
    );

    // Same coordinates on TWO PINS of the SAME instance X1 (`out` and `inn` abutting
    // along x = 300) -> MUST NOT create a direct mating seam!
    let child_same = mk_iface(
        vec![
            mk_port(
                "out",
                true,
                vec![mk_site("", "m2", &[(0, 0, 300, 300)], false, vec![])],
            ),
            mk_port(
                "inn",
                true,
                vec![mk_site("", "m2", &[(300, 0, 600, 300)], false, vec![])],
            ),
        ],
        vec![],
    );
    let module_same = mk_module(&[], &[("X1", &[("out", "fb"), ("inn", "fb")])]);
    let res_same = check_external_wiring(&ExternalWiringInput {
        candidate: &mk_iface(vec![], vec![]),
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module_same,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child_same,
        }],
    });
    assert!(
        !res_same.passed,
        "abutting pins on the same instance must require external parent metal"
    );
}

#[test]
fn finishing_strips_end_pads_notch_fills_and_forwarded_copies_never_attach_or_bridge() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child has two required sites `left` [0, 200]x[0, 300] and `right` [400, 600]x[0, 300].
    // Parent exports `left` via wire W1 [0, 200]x[0, 300], and tries to bridge to `right`
    // using only finishing artifacts or forwarded copies -> MUST FAIL in every case!
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m2", &[(0, 0, 200, 300)], false, vec![]),
                mk_site("right", "m2", &[(400, 0, 600, 300)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(0, 0, 200, 300)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    for (label, add_bridge) in [
        (
            "relaxed_strip",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_RELAXED_STRIP,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }) as Box<dyn Fn(&mut ParentBuilder, u32)>,
        ),
        (
            "end_pad",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_END_PAD,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }),
        ),
        (
            "notch_fill",
            Box::new(|pb: &mut ParentBuilder, w0: u32| {
                pb.add_finishing(
                    FinishingKind::FINISHING_NOTCH_FILL,
                    "m2",
                    "vdd",
                    (200, 0, 450, 300),
                    Some(w0),
                );
            }),
        ),
        (
            "forwarded_copy",
            Box::new(|pb: &mut ParentBuilder, _w0: u32| {
                pb.add_forwarded_copy("m2", "vdd", (200, 0, 450, 300));
            }),
        ),
    ] {
        let mut pb = ParentBuilder::default();
        let w0 = pb.add_wire("m2", "vdd", (0, 0, 200, 300));
        add_bridge(&mut pb, w0);
        let (tree, db) = pb.finish();
        let res = check_external_wiring(&ExternalWiringInput {
            candidate: &parent,
            tree: &tree,
            pdk: &pdk,
            drawing_bindings: &db,
            top_module: &module,
            open_pins: &BTreeSet::new(),
            placed_children: &[PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &child,
            }],
        });
        assert!(
            !res.passed,
            "{label} must NEVER supply an attachment or bridge components"
        );
    }

    // Independent parent wire overlapping a forwarded copy at identical coordinates
    // DOES supply a valid feed, AND a G13 widening strip on a legal exported wire
    // survives support checking!
    let mut pb = ParentBuilder::default();
    let w0 = pb.add_wire("m2", "vdd", (0, 0, 600, 300));
    pb.add_forwarded_copy("m2", "vdd", (0, 0, 600, 300));
    pb.add_finishing(
        FinishingKind::FINISHING_RELAXED_STRIP,
        "m2",
        "vdd",
        (0, 300, 600, 350),
        Some(w0),
    );
    let (tree, db) = pb.finish();
    let parent_widened = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m2", &[(0, 0, 600, 350)], false, vec![])],
        )],
        vec![],
    );
    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_widened,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res.passed,
        "genuine parent wire overlapping copy + widened export must pass: {:?}",
        res.entries
    );
}

#[test]
fn corner_only_contact_does_not_bridge_parent_wires_while_positive_edge_overlap_does() {
    let pdk = test_pdk();
    let id_tf = Transform::checked(0, 0, 0, false).unwrap();

    // Child has two `all_of` sites along a continuous M4 rail region; parent
    // routes two separate M4 wires meeting ONLY at corner `(0, 1880)` and
    // exports only the first wire.
    let child = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![
                mk_site("left", "m4", &[(-4930, 1600, 0, 1880)], false, vec![]),
                mk_site("right", "m4", &[(0, 1880, 4930, 2160)], false, vec![]),
            ],
        )],
        vec![mk_connect(
            "vdd",
            ConnectForm::CONNECT_FORM_ALL_OF,
            &["left", "right"],
        )],
    );
    let parent = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m4", &[(-4930, 1600, 0, 1880)], false, vec![])],
        )],
        vec![],
    );
    let module = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // 1. Corner-only contact at `(0, 1880)` must NOT bridge the two wires.
    let mut pb_corner = ParentBuilder::default();
    pb_corner.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_corner.add_wire("m4", "vdd", (0, 1880, 4930, 2160));
    let (tree_corner, db_corner) = pb_corner.finish();
    let res_corner = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_corner,
        pdk: &pdk,
        drawing_bindings: &db_corner,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        !res_corner.passed,
        "corner-only contact at (0, 1880) must not bridge parent wires"
    );
    assert_eq!(res_corner.derived_can_leave_open.get("vdd"), Some(&false));
    assert!(
        res_corner.entries.iter().any(|e| {
            e.counterexample
                .as_option()
                .is_some_and(|ce| ce.unfed_branches.iter().any(|b| b.contains("X1.vdd:right")))
        }),
        "expected X1.vdd:right to remain unfed, got: {:?}",
        res_corner.entries
    );

    // 2. Positive-length horizontal edge overlap (`x in [-10, 0]` along `y = 1880`) DOES bridge.
    let mut pb_horiz = ParentBuilder::default();
    pb_horiz.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_horiz.add_wire("m4", "vdd", (-10, 1880, 4930, 2160));
    let (tree_horiz, db_horiz) = pb_horiz.finish();
    let res_horiz = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_horiz,
        pdk: &pdk,
        drawing_bindings: &db_horiz,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_horiz.passed,
        "positive horizontal edge overlap must bridge parent wires: {:?}",
        res_horiz.entries
    );
    assert_eq!(res_horiz.derived_can_leave_open.get("vdd"), Some(&true));

    // 3. Positive-length vertical edge overlap (`y in [1870, 1880]` along `x = 0`) DOES bridge.
    let mut pb_vert = ParentBuilder::default();
    pb_vert.add_wire("m4", "vdd", (-4930, 1600, 0, 1880));
    pb_vert.add_wire("m4", "vdd", (0, 1870, 4930, 2160));
    let (tree_vert, db_vert) = pb_vert.finish();
    let res_vert = check_external_wiring(&ExternalWiringInput {
        candidate: &parent,
        tree: &tree_vert,
        pdk: &pdk,
        drawing_bindings: &db_vert,
        top_module: &module,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(
        res_vert.passed,
        "positive vertical edge overlap must bridge parent wires: {:?}",
        res_vert.entries
    );
    assert_eq!(res_vert.derived_can_leave_open.get("vdd"), Some(&true));
}

#[test]
fn horizontal_facing_end_mating_seam_and_corner_only_exclusion() {
    let pdk = test_pdk(); // m3 min_width_nm = 200.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // Upper child (`X1`) offers a vertical M3 column on `y` reaching its bottom edge y = 500;
    // lower child (`X2`) offers a vertical M3 column on `a` reaching its top edge y = 500.
    let upper_child = mk_iface(
        vec![mk_port(
            "y",
            true,
            vec![mk_site("", "m3", &[(100, 500, 400, 1000)], false, vec![])],
        )],
        vec![],
    );
    let make_lower = |x0: i64, x1: i64| {
        mk_iface(
            vec![mk_port(
                "a",
                true,
                vec![mk_site("", "m3", &[(x0, 0, x1, 500)], false, vec![])],
            )],
            vec![],
        )
    };
    let parent_mod = mk_module(&[], &[("X1", &[("y", "mid")]), ("X2", &[("a", "mid")])]);
    let parent_iface = mk_iface(vec![], vec![]);
    let (empty_tree, empty_db) = ParentBuilder::default().finish();

    // 1. Full-width horizontal edge-to-edge meet (`[100, 400]`, 300 nm >= 200 nm) joins X1.y and X2.a.
    let lower_ok = make_lower(100, 400);
    let res_ok = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_ok,
            },
        ],
    });
    assert!(
        res_ok.passed,
        "positive-length horizontal mating seam must satisfy internal net: {:?}",
        res_ok.entries
    );
    let mid_entry = res_ok
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:internal:mid")
        .expect("internal mid entry");
    assert_eq!(
        mid_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_SATISFIED_LOCALLY)
    );
    assert!(
        mid_entry
            .component_paths
            .iter()
            .any(|p| p.nodes == vec!["site:X1.y@m3", "site:X2.a@m3"]),
        "expected direct seam edge path, got {:?}",
        mid_entry.component_paths
    );

    // 2. Corner-only touch at `(400, 500)` (`[400, 700]`) MUST NOT join X1.y and X2.a.
    let lower_corner = make_lower(400, 700);
    let res_corner = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_corner,
            },
        ],
    });
    assert!(
        !res_corner.passed,
        "corner-only contact between child sites must not form a mating seam edge"
    );

    // 3. Narrow horizontal overlap (`[300, 600]` -> shared span 100 nm < 200 nm min_width) MUST fail.
    let lower_narrow = make_lower(300, 600);
    let res_narrow = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &empty_tree,
        pdk: &pdk,
        drawing_bindings: &empty_db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[
            PlacedChildInput {
                instance: "X1",
                transform: id_tf,
                interface: &upper_child,
            },
            PlacedChildInput {
                instance: "X2",
                transform: id_tf,
                interface: &lower_narrow,
            },
        ],
    });
    assert!(
        !res_narrow.passed,
        "horizontal seam narrower than min_width_nm must not join child sites"
    );
}

#[test]
fn flush_continuation_wire_attachment_connects_child_sites_at_half_width_threshold() {
    let pdk = test_pdk(); // m1 min_width_nm = 200.
    let id_tf = Transform {
        x: 0,
        y: 0,
        rotation: 0,
        mirror: false,
    };

    // Two child strips at exact half-width depth (`w = 400`, `d = 200 = w/2`),
    // where continuation anchors have zero inset so the continued M1 bridge
    // abuts both child sites flush edge-to-edge (`x = 200` and `x = 800`).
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
    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site(
                "",
                "m1",
                &[(0, 0, 1000, 400)],
                false,
                vec![("X1", "vdd", ""), ("X2", "vdd", "")],
            )],
        )],
        vec![],
    );

    // 1. Flush full-width continued M1 bridge (`[200, 800] x [0, 400]`, zero overlap depth) passes.
    let mut pb_ok = ParentBuilder::default();
    pb_ok.add_wire("m1", "vdd", (200, 0, 800, 400));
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
        "flush zero-inset continued wire at full width must attach both child sites: {:?}",
        res_ok.entries
    );
    assert_eq!(res_ok.derived_can_leave_open.get("vdd"), Some(&true));
    let vdd_entry = res_ok
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("net vdd entry");
    assert_eq!(
        vdd_entry.status.as_known(),
        Some(InterfaceCheckStatus::INTERFACE_CHECK_STATUS_COVERED_BY_REQUIREMENT)
    );
    assert!(
        vdd_entry
            .attachment_events
            .iter()
            .any(|a| a.instance == "X1" && a.port == "vdd" && a.layer == "m1" && a.cut_count == 0)
            && vdd_entry.attachment_events.iter().any(|a| {
                a.instance == "X2" && a.port == "vdd" && a.layer == "m1" && a.cut_count == 0
            }),
        "expected same-layer continuation attachment events for X1 and X2, got {:?}",
        vdd_entry.attachment_events
    );

    // 2. Corner-only continued wire at `(200, 400)` / `(800, 400)` MUST NOT attach.
    let mut pb_bad = ParentBuilder::default();
    pb_bad.add_wire("m1", "vdd", (200, 400, 800, 800));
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
    assert!(
        !res_bad.passed,
        "corner-only wire must not attach to child sites"
    );
}

#[test]
fn component_path_traverses_actual_contacting_strap_not_distant_column() {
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
            true,
            vec![mk_site(
                "",
                "m1",
                &[(-2655, 1000, -1000, 1400)],
                false,
                vec![],
            )],
        )],
        vec![],
    );
    let parent_mod = mk_module(&["vdd"], &[("X1", &[("vdd", "vdd")])]);

    // Vertical M1 column at x = -6565..-6165 (added first so it is `piece_nodes[0]`),
    // horizontal M1 strap at x = -6165..-2655 touching both column and X1.vdd.
    let mut pb = ParentBuilder::default();
    let col_idx = pb.add_wire("m1", "vdd", (-6565, 0, -6165, 2400));
    pb.db.run_contributions[col_idx as usize].run_id = "vdd_col".to_string();
    let strap_idx = pb.add_wire("m1", "vdd", (-6165, 1000, -2655, 1400));
    pb.db.run_contributions[strap_idx as usize].run_id = "vdd_strap_x1".to_string();
    let (tree, db) = pb.finish();

    let parent_iface = mk_iface(
        vec![mk_port(
            "vdd",
            false,
            vec![mk_site("", "m1", &[(-6565, 0, -6165, 2400)], false, vec![])],
        )],
        vec![],
    );

    let res = check_external_wiring(&ExternalWiringInput {
        candidate: &parent_iface,
        tree: &tree,
        pdk: &pdk,
        drawing_bindings: &db,
        top_module: &parent_mod,
        open_pins: &BTreeSet::new(),
        placed_children: &[PlacedChildInput {
            instance: "X1",
            transform: id_tf,
            interface: &child,
        }],
    });
    assert!(res.passed, "expected pass, got {:?}", res.entries);
    let vdd_entry = res
        .entries
        .iter()
        .find(|e| e.key == "external_wiring:net:vdd")
        .expect("vdd entry");
    assert_eq!(
        vdd_entry.component_paths.len(),
        1,
        "expected one witness path: {:?}",
        vdd_entry.component_paths
    );
    assert_eq!(
        vdd_entry.component_paths[0].nodes,
        vec![
            "wire:vdd_col:m1".to_string(),
            "wire:vdd_strap_x1:m1".to_string(),
            "site:X1.vdd@m1".to_string(),
        ],
        "path must traverse the horizontal strap rather than inventing a direct column-to-site edge"
    );
}
