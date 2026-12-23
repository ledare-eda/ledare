// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for post-lowering authored interface assembly, exact-region
//! invariants, directed straight-conductor orientation preservation, exact
//! quarter-nm landmark evaluation, and `line_at` checking.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as ProtoRect, Shape};
use circuit_rust_proto::ledare::{Module, Port};
use draw_authored_interface::{
    OfferRules, check_and_emit_inner, check_and_emit_with_rules, checked_abutment_policy_inner,
    verify_drawn_continuations_inner,
};
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredConnect, AuthoredContinuable, AuthoredInterface,
    AuthoredLandmark, AuthoredLine, AuthoredLineAt, AuthoredLineMidpoint, AuthoredLineSource,
    AuthoredPort, AuthoredSegments, AuthoredSite, AuthoredSiteKeys, authored_access_leaf,
    authored_connect, authored_line, authored_line_source,
};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{
    Boundary, Graph, Node, Pin as GraphPin, Segment, Via, boundary, node, segment::Direction,
};
use lowering_rust_proto::ledare::lowering::{Drawn, DrawnPoint, Owned, Run};
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{Axis, ConnectForm, MatingEnd, guarantee, requirement};
use placed_rust_proto::ledare::rows::{Contact, Row, Rows};

fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    Shape {
        layer: layer.into(),
        net: net.into(),
        rect: MessageField::some(ProtoRect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn drawn_shape(owner: &str, layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Owned {
    Owned {
        owner: owner.into(),
        shape: MessageField::some(shape(layer, net, x0, y0, x1, y1)),
        ..Default::default()
    }
}

fn seg_decl(name: &str, layer: &str, dir: Direction) -> Segment {
    Segment {
        name: name.into(),
        layer: layer.into(),
        direction: EnumValue::from(dir),
        ..Default::default()
    }
}

fn seg_leaf(label: &str, segs: &[&str], orient: Axis) -> AuthoredAccessLeaf {
    AuthoredAccessLeaf {
        label: label.into(),
        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: segs.iter().map(|s| (*s).to_string()).collect(),
                expand_whole_run: true,
                straight_orientation: EnumValue::from(orient),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn seg_source(seg: &str, orient: Axis) -> AuthoredLineSource {
    AuthoredLineSource {
        label: seg.into(),
        kind: Some(authored_line_source::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: vec![seg.into()],
                expand_whole_run: true,
                straight_orientation: EnumValue::from(orient),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

fn module_with_ports(ports: &[&str]) -> Module {
    Module {
        name: "top".into(),
        ports: ports
            .iter()
            .map(|p| Port {
                name: (*p).into(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[test]
fn region_invariants_reject_mixed_layers_disconnected_and_corner_touch() {
    let module = module_with_ports(&["out"]);
    let outline = Rect::new(0, 0, 2000, 2000);
    let graph = Graph {
        segments: vec![
            seg_decl("s1", "m1", Direction::RIGHT),
            seg_decl("s2", "m2", Direction::RIGHT),
            seg_decl("s3", "m1", Direction::RIGHT),
            seg_decl("s4", "m1", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("s1", "m1", "out", 0, 0, 400, 200),
            drawn_shape("s2", "m2", "out", 200, 0, 600, 200),
            // Disconnected island on same layer m1:
            drawn_shape("s3", "m1", "out", 800, 0, 1200, 200),
            // Corner-only touch with s1 at (400, 200):
            drawn_shape("s4", "m1", "out", 400, 200, 800, 400),
        ],
        runs: vec![
            Run {
                name: "s1".into(),
                segments: vec!["s1".into()],
                ..Default::default()
            },
            Run {
                name: "s2".into(),
                segments: vec!["s2".into()],
                ..Default::default()
            },
            Run {
                name: "s3".into(),
                segments: vec!["s3".into()],
                ..Default::default()
            },
            Run {
                name: "s4".into(),
                segments: vec!["s4".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // 1. Mixed layers rejected.
    let mixed = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "out".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    seg_leaf("left", &["s1"], Axis::AXIS_HORIZONTAL),
                    seg_leaf("right", &["s2"], Axis::AXIS_HORIZONTAL),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_inner(&mixed, &module, &graph, &drawn, &Rows::default(), outline)
        .expect_err("mixed layers must fail");
    assert!(
        err.contains("mix layers") && err.contains("m1") && err.contains("m2"),
        "{err}"
    );

    // 2. Disconnected components on same layer rejected with components + contributing leaves.
    let disconn = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "out".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    seg_leaf("left_part", &["s1"], Axis::AXIS_HORIZONTAL),
                    seg_leaf("far_part", &["s3"], Axis::AXIS_HORIZONTAL),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_inner(&disconn, &module, &graph, &drawn, &Rows::default(), outline)
        .expect_err("disconnected union must fail");
    assert!(
        err.contains("disconnected into 2 edge-connected components")
            && err.contains("left_part")
            && err.contains("far_part"),
        "{err}"
    );

    // 3. Corner-only touch rejected as disconnected.
    let corner = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "out".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    seg_leaf("a", &["s1"], Axis::AXIS_HORIZONTAL),
                    seg_leaf("b", &["s4"], Axis::AXIS_HORIZONTAL),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_inner(&corner, &module, &graph, &drawn, &Rows::default(), outline)
        .expect_err("corner-only touch must fail");
    assert!(err.contains("corner-only touch does not connect"), "{err}");
}

#[test]
fn overlapping_same_layer_site_interiors_rejected() {
    let module = module_with_ports(&["vdd"]);
    let outline = Rect::new(0, 0, 1000, 1000);
    let graph = Graph {
        segments: vec![
            seg_decl("s1", "m2", Direction::RIGHT),
            seg_decl("s2", "m2", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("s1", "m2", "vdd", 0, 0, 600, 200),
            drawn_shape("s2", "m2", "vdd", 400, 0, 1000, 200),
        ],
        runs: vec![
            Run {
                name: "s1".into(),
                segments: vec!["s1".into()],
                ..Default::default()
            },
            Run {
                name: "s2".into(),
                segments: vec!["s2".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            named_sites: true,
            sites: vec![
                AuthoredSite {
                    key: "left".into(),
                    leaves: vec![seg_leaf("s1", &["s1"], Axis::AXIS_HORIZONTAL)],
                    ..Default::default()
                },
                AuthoredSite {
                    key: "right".into(),
                    leaves: vec![seg_leaf("s2", &["s2"], Axis::AXIS_HORIZONTAL)],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_inner(
        &authored,
        &module,
        &graph,
        &drawn,
        &Rows::default(),
        outline,
    )
    .expect_err("overlapping interiors must fail");
    assert!(
        err.contains("intersecting interiors") && err.contains("left") && err.contains("right"),
        "{err}"
    );
}

#[test]
fn directed_vertical_column_preserves_axis_across_400_1000_1200_and_undirected_or_ubend_refused() {
    let module = module_with_ports(&["out"]);
    let outline = Rect::new(0, 0, 4000, 4000);

    // 1. 1000 nm wide vertical column at lengths 400, 1000 (square!), and 1200 nm:
    //    must preserve `AXIS_VERTICAL` in `straight_orientation` AND evaluate
    //    `midline` to vertical x = 500 nm (= 2000 quarter-nm) in all 3 cases!
    for length in [400_i64, 1000_i64, 1200_i64] {
        let graph = Graph {
            segments: vec![seg_decl("col", "m2", Direction::UP)],
            ..Default::default()
        };
        let drawn = Drawn {
            shapes: vec![drawn_shape("col", "m2", "out", 0, 0, 1000, length)],
            runs: vec![Run {
                name: "col".into(),
                segments: vec!["col".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let authored = AuthoredInterface {
            explicit_interface: true,
            ports: vec![AuthoredPort {
                name: "out".into(),
                sites: vec![AuthoredSite {
                    leaves: vec![seg_leaf("col", &["col"], Axis::AXIS_VERTICAL)],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            landmarks: vec![AuthoredLandmark {
                name: "col_mid".into(),
                line: MessageField::some(AuthoredLine {
                    label: "midline(col)".into(),
                    kind: Some(authored_line::Kind::Single(Box::new(seg_source(
                        "col",
                        Axis::AXIS_VERTICAL,
                    )))),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let emitted = check_and_emit_inner(
            &authored,
            &module,
            &graph,
            &drawn,
            &Rows::default(),
            outline,
        )
        .unwrap_or_else(|e| panic!("length {length} failed: {e}"))
        .expect("emitted interface");
        assert_eq!(
            emitted.ports[0].sites[0].straight_orientation.as_known(),
            Some(Axis::AXIS_VERTICAL),
            "length={length}"
        );
        assert_eq!(emitted.landmarks.len(), 1);
        assert_eq!(
            emitted.landmarks[0].axis.as_known(),
            Some(Axis::AXIS_VERTICAL)
        );
        assert_eq!(emitted.landmarks[0].coordinate_quarter_nm, 2000);
    }

    // 2. Undirected square child site (`AXIS_UNSPECIFIED`) and U-bend child site
    //    must BOTH be refused by `midline(...)` suggesting a named child landmark!
    let sq_region = Region::from_rects([Rect::new(0, 0, 1000, 1000)]).unwrap();
    let u_region = Region::from_rects([
        Rect::new(0, 0, 200, 1000),
        Rect::new(0, 0, 1000, 200),
        Rect::new(800, 0, 1000, 1000),
    ])
    .unwrap();
    assert!(!u_region.is_rectangle());
    for (name, reg) in [("undirected_square", sq_region), ("u_bend", u_region)] {
        let bounds = reg.bounds().unwrap();
        let rows = Rows {
            rows: vec![Row {
                name: "r0".into(),
                contacts: vec![Contact {
                    name: "r0.X1.out".into(),
                    device: "X1".into(),
                    terminal: "out".into(),
                    site_key: "main".into(),
                    checked_site: true,
                    site_region: MessageField::some(reg.to_proto()),
                    site_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    shape: MessageField::some(shape(
                        "m2", "out", bounds.x0, bounds.y0, bounds.x1, bounds.y1,
                    )),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let cs = AuthoredChildSite {
            contact: "r0.X1.out".into(),
            row: "r0".into(),
            instance: "X1".into(),
            child_port: "out".into(),
            child_site_key: "main".into(),
            ..Default::default()
        };
        let authored = AuthoredInterface {
            explicit_interface: true,
            ports: vec![AuthoredPort {
                name: "out".into(),
                sites: vec![AuthoredSite {
                    leaves: vec![AuthoredAccessLeaf {
                        label: "site(X1.out, key = main)".into(),
                        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(cs.clone()))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            landmarks: vec![AuthoredLandmark {
                name: "bad_mid".into(),
                line: MessageField::some(AuthoredLine {
                    label: "midline(X1.out)".into(),
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        label: "X1.out".into(),
                        kind: Some(authored_line_source::Kind::ChildSite(Box::new(cs))),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };
        let err = check_and_emit_inner(
            &authored,
            &module,
            &Graph::default(),
            &Drawn::default(),
            &rows,
            outline,
        )
        .expect_err(&format!("{name} must be refused by midline"));
        assert!(err.contains("landmark"), "{name}: {err}");
    }
}

#[test]
fn quarter_nm_landmarks_and_line_at_exact_checking_and_policy_emission() {
    let module = module_with_ports(&["vdd", "out"]);
    let outline = Rect::new(0, 0, 2000, 2000);
    // Two horizontal wires at y=[100, 205] (mid 152.5 nm = 610 qnm) and y=[300, 400] (mid 350 nm = 1400 qnm).
    // Midpoint of the two lines = (610 + 1400) / 2 = 1005 qnm = 251.25 nm!
    // Also a third wire at y=[495, 600] (mid 547.5 nm = 2190 qnm); midpoint with first = (610 + 2190)/2 = 1400 qnm = 350 nm exact!
    let graph = Graph {
        segments: vec![
            seg_decl("w1", "m1", Direction::RIGHT),
            seg_decl("w2", "m1", Direction::RIGHT),
            seg_decl("w3", "m1", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("w1", "m1", "vdd", 0, 100, 1000, 205),
            drawn_shape("w2", "m1", "vdd", 0, 300, 1000, 400),
            drawn_shape("w3", "m1", "out", 0, 495, 1000, 600),
        ],
        runs: vec![
            Run {
                name: "w1".into(),
                segments: vec!["w1".into()],
                ..Default::default()
            },
            Run {
                name: "w2".into(),
                segments: vec!["w2".into()],
                ..Default::default()
            },
            Run {
                name: "w3".into(),
                segments: vec!["w3".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mid_of = |a: &str, b: &str| AuthoredLine {
        label: format!("midline({a}, {b})"),
        kind: Some(authored_line::Kind::Midpoint(Box::new(
            AuthoredLineMidpoint {
                first: MessageField::some(seg_source(a, Axis::AXIS_HORIZONTAL)),
                second: MessageField::some(seg_source(b, Axis::AXIS_HORIZONTAL)),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };

    let mut authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![
            AuthoredPort {
                name: "vdd".into(),
                named_sites: true,
                sites: vec![
                    AuthoredSite {
                        key: "bot".into(),
                        leaves: vec![seg_leaf("w1", &["w1"], Axis::AXIS_HORIZONTAL)],
                        ..Default::default()
                    },
                    AuthoredSite {
                        key: "top".into(),
                        leaves: vec![seg_leaf("w2", &["w2"], Axis::AXIS_HORIZONTAL)],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            },
            AuthoredPort {
                name: "out".into(),
                sites: vec![AuthoredSite {
                    leaves: vec![seg_leaf("w3", &["w3"], Axis::AXIS_HORIZONTAL)],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        landmarks: vec![
            AuthoredLandmark {
                name: "quarter_mid".into(),
                line: MessageField::some(mid_of("w1", "w2")),
                ..Default::default()
            },
            AuthoredLandmark {
                name: "exact_mid".into(),
                line: MessageField::some(mid_of("w1", "w3")),
                ..Default::default()
            },
        ],
        abut_edges: vec!["left".into(), "right".into()],
        line_positions: vec![AuthoredLineAt {
            label: "exact_mid".into(),
            line: MessageField::some(AuthoredLine {
                label: "landmark(exact_mid)".into(),
                kind: Some(authored_line::Kind::LocalLandmark("exact_mid".into())),
                ..Default::default()
            }),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            at_nm: 350,
            guaranteed: true,
            guaranteed_landmark: "exact_mid".into(),
            ..Default::default()
        }],
        connects: vec![AuthoredConnect {
            port: "vdd".into(),
            kind: Some(authored_connect::Kind::AllOf(Box::new(AuthoredSiteKeys {
                keys: vec!["bot".into(), "top".into()],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let emitted = check_and_emit_inner(
        &authored,
        &module,
        &graph,
        &drawn,
        &Rows::default(),
        outline,
    )
    .expect("exact quarter-nm check passes")
    .expect("emitted");
    assert_eq!(emitted.landmarks[0].coordinate_quarter_nm, 1005); // 251.25 nm!
    assert_eq!(emitted.landmarks[1].coordinate_quarter_nm, 1400); // 350.00 nm!
    assert_eq!(emitted.guarantees.len(), 2);
    assert!(matches!(
        emitted.guarantees[0].kind,
        Some(guarantee::Kind::Abutment(_))
    ));
    assert!(matches!(
        emitted.guarantees[1].kind,
        Some(guarantee::Kind::PublishedPosition(_))
    ));
    assert_eq!(emitted.requirements.len(), 1);
    let Some(requirement::Kind::Connect(c)) = &emitted.requirements[0].kind else {
        panic!("expected connect requirement");
    };
    assert_eq!(c.form.as_known(), Some(ConnectForm::CONNECT_FORM_ALL_OF));
    assert_eq!(c.site_keys, vec!["bot", "top"]);

    // Now test a 0.25 nm mismatch: asking for y = 251 nm on quarter_mid (251.25 nm) must fail!
    authored.line_positions.push(AuthoredLineAt {
        label: "quarter_mid".into(),
        line: MessageField::some(AuthoredLine {
            label: "landmark(quarter_mid)".into(),
            kind: Some(authored_line::Kind::LocalLandmark("quarter_mid".into())),
            ..Default::default()
        }),
        axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
        at_nm: 251,
        guaranteed: false,
        ..Default::default()
    });
    let err = check_and_emit_inner(
        &authored,
        &module,
        &graph,
        &drawn,
        &Rows::default(),
        outline,
    )
    .expect_err("0.25 nm mismatch must fail without rounding");
    assert!(err.contains("251") && err.contains("251.25"), "{err}");
}

#[test]
fn designated_conductor_strip_sets_midline_and_line_at_not_bounding_box() {
    let module = module_with_ports(&["vss"]);
    let outline = Rect::new(0, 0, 5000, 5000);
    let make_authored = |line_at: Option<(Axis, i64)>| {
        let cs = AuthoredChildSite {
            contact: "r0.X1.vss".into(),
            row: "r0".into(),
            instance: "X1".into(),
            child_port: "vss".into(),
            child_site_key: String::new(),
            ..Default::default()
        };
        let line = AuthoredLine {
            label: "midline(X1.vss)".into(),
            kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                label: "X1.vss".into(),
                kind: Some(authored_line_source::Kind::ChildSite(Box::new(cs.clone()))),
                ..Default::default()
            }))),
            ..Default::default()
        };
        let line_positions = line_at
            .map(|(axis, at_nm)| AuthoredLineAt {
                label: "midline(X1.vss)".into(),
                line: MessageField::some(line.clone()),
                axis: EnumValue::from(axis),
                at_nm,
                guaranteed: false,
                ..Default::default()
            })
            .into_iter()
            .collect();
        AuthoredInterface {
            explicit_interface: true,
            ports: vec![AuthoredPort {
                name: "vss".into(),
                sites: vec![AuthoredSite {
                    leaves: vec![AuthoredAccessLeaf {
                        label: "site(X1.vss)".into(),
                        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(cs))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            landmarks: vec![AuthoredLandmark {
                name: "vss_strip".into(),
                line: MessageField::some(line),
                ..Default::default()
            }],
            line_positions,
            ..Default::default()
        }
    };
    let make_rows = |region: &Region, axis: Axis, designated: Option<Rect>| {
        let bounds = region.bounds().unwrap();
        Rows {
            rows: vec![Row {
                name: "r0".into(),
                contacts: vec![Contact {
                    name: "r0.X1.vss".into(),
                    device: "X1".into(),
                    terminal: "vss".into(),
                    checked_site: true,
                    site_region: MessageField::some(region.to_proto()),
                    site_orientation: EnumValue::from(axis),
                    site_designated_rect: match designated {
                        Some(r) => MessageField::some(ProtoRect {
                            x0: r.x0,
                            y0: r.y0,
                            x1: r.x1,
                            y1: r.y1,
                            ..Default::default()
                        }),
                        None => MessageField::none(),
                    },
                    shape: MessageField::some(shape(
                        "m3", "vss", bounds.x0, bounds.y0, bounds.x1, bounds.y1,
                    )),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    };

    // 1. Offset vertical strip x = 3915..4000 inside L-shape bbox x = 3915..4195:
    //    exact midline is 3957.5 nm (15830 quarter-nm); bbox centre 4055 nm must fail.
    let l_frac = Region::from_rects([
        Rect::new(3915, 200, 4000, 3805),
        Rect::new(4000, 200, 4195, 600),
    ])
    .unwrap();
    let rows_frac = make_rows(
        &l_frac,
        Axis::AXIS_VERTICAL,
        Some(Rect::new(3915, 200, 4000, 3805)),
    );
    let emitted = check_and_emit_inner(
        &make_authored(None),
        &module,
        &Graph::default(),
        &Drawn::default(),
        &rows_frac,
        outline,
    )
    .expect("designated L-shape landmark passes")
    .expect("emitted");
    assert_eq!(
        emitted.landmarks[0].axis.as_known(),
        Some(Axis::AXIS_VERTICAL)
    );
    assert_eq!(emitted.landmarks[0].coordinate_quarter_nm, 15830);

    let bbox_err = check_and_emit_inner(
        &make_authored(Some((Axis::AXIS_VERTICAL, 4055))),
        &module,
        &Graph::default(),
        &Drawn::default(),
        &rows_frac,
        outline,
    )
    .expect_err("bbox centre 4055 nm must be rejected");
    assert!(
        bbox_err.contains("4055") && bbox_err.contains("3957.5"),
        "{bbox_err}"
    );

    // 2. Integer-centred strip (x = 3910..4000 -> 3955 nm inside bbox 3910..4190 -> 4050 nm)
    //    under identity, horizontal mirror, and 90-degree rotation.
    let l_int = Region::from_rects([
        Rect::new(3910, 200, 4000, 3800),
        Rect::new(4000, 200, 4190, 600),
    ])
    .unwrap();
    let strip_int = Rect::new(3910, 200, 4000, 3800);
    for (label, tf, expected_axis, true_nm, bbox_nm) in [
        (
            "identity",
            geometry::Transform {
                x: 0,
                y: 0,
                rotation: 0,
                mirror: false,
            },
            Axis::AXIS_VERTICAL,
            3955_i64,
            4050_i64,
        ),
        (
            "mirrored",
            geometry::Transform {
                x: 10000,
                y: 0,
                rotation: 180,
                mirror: true,
            },
            Axis::AXIS_VERTICAL,
            10000 - 3955,
            10000 - 4050,
        ),
        (
            "rot90",
            geometry::Transform {
                x: 4000,
                y: 0,
                rotation: 90,
                mirror: false,
            },
            Axis::AXIS_HORIZONTAL,
            3955_i64,
            4050_i64,
        ),
    ] {
        let placed_reg = l_int.transform(&tf).unwrap();
        let placed_strip = tf.rect(&strip_int);
        let placed_rows = make_rows(&placed_reg, expected_axis, Some(placed_strip));
        let ok = check_and_emit_inner(
            &make_authored(Some((expected_axis, true_nm))),
            &module,
            &Graph::default(),
            &Drawn::default(),
            &placed_rows,
            Rect::new(-10000, -10000, 20000, 20000),
        )
        .unwrap_or_else(|e| panic!("{label}: true strip centre {true_nm} should pass: {e}"))
        .expect("emitted");
        assert_eq!(ok.landmarks[0].coordinate_quarter_nm, true_nm * 4);
        let bad = check_and_emit_inner(
            &make_authored(Some((expected_axis, bbox_nm))),
            &module,
            &Graph::default(),
            &Drawn::default(),
            &placed_rows,
            Rect::new(-10000, -10000, 20000, 20000),
        )
        .expect_err(&format!("{label}: bbox centre {bbox_nm} must fail"));
        assert!(bad.contains(&bbox_nm.to_string()), "{label}: {bad}");
    }

    // 3. Undesignated non-rectangular bend is rejected even if site_orientation is set.
    let rows_undesignated = make_rows(&l_frac, Axis::AXIS_VERTICAL, None);
    let bend_err = check_and_emit_inner(
        &make_authored(None),
        &module,
        &Graph::default(),
        &Drawn::default(),
        &rows_undesignated,
        outline,
    )
    .expect_err("undesignated non-rectangular bend must be rejected");
    assert!(bend_err.contains("undirected or bent"), "{bend_err}");
}

#[test]
fn whole_rail_publication_excludes_unselected_same_run_segments_and_preserves_boundary_caps() {
    use expansion_rust_proto::ledare::stick::AuthoredRail;
    use lowering_rust_proto::ledare::lowering::DrawnPoint;
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let module = module_with_ports(&["vdd"]);
    // Cell spans x = 0..4000, y = 0..2000; vdd rail spans x = 1000..3000, y = 0..400 (width 400).
    // On the left:
    // - `vdd_ext_l` (selected in AuthoredRail.extra_segments) runs LEFT from (1000, 200) to
    //   interior junction `j_l` at (600, 200) -> local footprint [400, 0, 1200, 400].
    // - `vdd_to_l` (NOT selected in extra_segments, same width 400) chains in the same straight
    //   run from `j_l` (600, 200) to left boundary `b_l` (200, 200) -> full run [0, 0, 1200, 400].
    // On the right:
    // - `vdd_ext_r` (selected in extra_segments) runs RIGHT from (3000, 200) to right boundary
    //   `b_r` (3800, 200) -> local footprint [2800, 0, 4000, 400], reaching cell right edge 4000!
    let outline = Rect::new(0, 0, 4000, 2000);
    let graph = Graph {
        segments: vec![
            Segment {
                name: "vdd_ext_l".into(),
                layer: "m1".into(),
                start: "p_l".into(),
                end: "j_l".into(),
                direction: EnumValue::from(Direction::LEFT),
                continues: true,
                ..Default::default()
            },
            Segment {
                name: "vdd_to_l".into(),
                layer: "m1".into(),
                start: "j_l".into(),
                end: "b_l".into(),
                direction: EnumValue::from(Direction::LEFT),
                width: 400,
                continues: false,
                ..Default::default()
            },
            Segment {
                name: "vdd_ext_r".into(),
                layer: "m1".into(),
                start: "p_r".into(),
                end: "b_r".into(),
                direction: EnumValue::from(Direction::RIGHT),
                continues: true,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("vdd_ext_l", "m1", "vdd", 0, 0, 1200, 400),
            drawn_shape("vdd_ext_r", "m1", "vdd", 2800, 0, 4000, 400),
        ],
        runs: vec![
            Run {
                name: "vdd_ext_l".into(),
                segments: vec!["vdd_ext_l".into(), "vdd_to_l".into()],
                ..Default::default()
            },
            Run {
                name: "vdd_ext_r".into(),
                segments: vec!["vdd_ext_r".into()],
                ..Default::default()
            },
        ],
        points: vec![
            DrawnPoint {
                name: "p_l".into(),
                x: 1000,
                y: 200,
                ..Default::default()
            },
            DrawnPoint {
                name: "j_l".into(),
                x: 600,
                y: 200,
                ..Default::default()
            },
            DrawnPoint {
                name: "b_l".into(),
                x: 200,
                y: 200,
                ..Default::default()
            },
            DrawnPoint {
                name: "p_r".into(),
                x: 3000,
                y: 200,
                ..Default::default()
            },
            DrawnPoint {
                name: "b_r".into(),
                x: 3800,
                y: 200,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "vdd".into(),
            rail: MessageField::some(Contact {
                name: "vdd.rail".into(),
                kind: EnumValue::from(ContactKind::RAIL),
                shape: MessageField::some(shape("m1", "vdd", 1000, 0, 3000, 400)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![AuthoredAccessLeaf {
                    label: "vdd".into(),
                    kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                        row: "vdd".into(),
                        extra_segments: vec!["vdd_ext_l".into(), "vdd_ext_r".into()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let emitted = check_and_emit_inner(&authored, &module, &graph, &drawn, &rows, outline)
        .expect("whole rail with selected continuations must emit")
        .expect("physical interface");
    let site = &emitted.ports[0].sites[0];
    let reg =
        Region::from_proto_strict(site.region.as_option().expect("region")).expect("valid region");
    assert_eq!(
        reg.single_rect(),
        Some(Rect::new(400, 0, 4000, 400)),
        "published rail site must exclude unselected `vdd_to_l` ([0, 400)) while retaining right \
         boundary cap to x=4000"
    );
}

#[test]
fn deep_acyclic_local_landmark_alias_chain_evaluates_without_stack_overflow() {
    let module = module_with_ports(&["vdd"]);
    let outline = Rect::new(0, 0, 4000, 400);
    let graph = Graph {
        segments: vec![seg_decl("vdd_wire", "m1", Direction::RIGHT)],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![drawn_shape("vdd_wire", "m1", "vdd", 0, 0, 4000, 400)],
        runs: vec![Run {
            name: "vdd_wire".into(),
            segments: vec!["vdd_wire".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let rows = Rows::default();
    const DEPTH: usize = 40_000;
    let mut landmarks = Vec::with_capacity(DEPTH + 1);
    for i in 0..DEPTH {
        landmarks.push(AuthoredLandmark {
            name: format!("L{i}"),
            line: MessageField::some(AuthoredLine {
                label: format!("L{i}"),
                axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
                kind: Some(authored_line::Kind::LocalLandmark(format!("L{}", i + 1))),
                ..Default::default()
            }),
            ..Default::default()
        });
    }
    landmarks.push(AuthoredLandmark {
        name: format!("L{DEPTH}"),
        line: MessageField::some(AuthoredLine {
            label: format!("L{DEPTH}"),
            axis: EnumValue::from(Axis::AXIS_HORIZONTAL),
            kind: Some(authored_line::Kind::Single(Box::new(seg_source(
                "vdd_wire",
                Axis::AXIS_HORIZONTAL,
            )))),
            ..Default::default()
        }),
        ..Default::default()
    });
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![seg_leaf("vdd_wire", &["vdd_wire"], Axis::AXIS_HORIZONTAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        landmarks,
        ..Default::default()
    };
    let emitted = check_and_emit_inner(&authored, &module, &graph, &drawn, &rows, outline)
        .expect("40,000-deep acyclic landmark chain must evaluate iteratively")
        .expect("physical interface");
    assert_eq!(emitted.landmarks.len(), DEPTH + 1);
    assert_eq!(emitted.landmarks[0].name, "L0");
    assert_eq!(emitted.landmarks[0].coordinate_quarter_nm, 200 * 4);
    assert_eq!(emitted.landmarks[DEPTH].coordinate_quarter_nm, 200 * 4);
}

#[test]
fn private_subcell_interface_matches_part_ports_rejects_requires_and_preserves_direct_origins() {
    use expansion_rust_proto::ledare::stick::{
        AuthoredConnect, AuthoredWholeForward, authored_connect,
    };
    use part_rust_proto::ledare::stick::Part;
    use physical_interface_rust_proto::ledare::{
        DesignatedConductor, SiteOrigin, WholeForwardRequirement, requirement, requirement_origin,
    };
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedPort};

    let module = module_with_ports(&["a", "y", "vdd", "vss"]);
    let part = Part {
        name: "inner".into(),
        ports: vec!["mid".into(), "vss".into()],
        instances: vec!["XD".into()],
        ..Default::default()
    };
    let outline = Rect::new(0, 0, 5000, 4000);

    // Placed row inside a parent holding private subcell `inner` (is_subcell = true) whose
    // `vss` contact carries direct-child SiteOrigin `XD.vss` and a designated vertical strip,
    // plus native private metal `mid` (empty site_origins).
    let l_reg = Region::from_rects([
        Rect::new(100, 200, 300, 2000),
        Rect::new(300, 200, 700, 600),
    ])
    .unwrap();
    let rows_with_subcell = Rows {
        rows: vec![Row {
            name: "s_row".into(),
            placed_instances: vec![PlacedInstance {
                instance: "inner".into(),
                checked: true,
                is_subcell: true,
                ports: vec![
                    PlacedPort {
                        name: "vss".into(),
                        parent_net: "vss".into(),
                        single_unnamed_site: false,
                        contacts: vec!["s_row.inner.vss.main".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "XD".into(),
                            child_port: "vss".into(),
                            site_keys: vec!["main".into()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    },
                    PlacedPort {
                        name: "mid".into(),
                        parent_net: "mid".into(),
                        single_unnamed_site: true,
                        contacts: vec!["s_row.inner.mid".into()],
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            contacts: vec![
                Contact {
                    name: "s_row.inner.vss.main".into(),
                    device: "inner".into(),
                    terminal: "vss".into(),
                    site_key: "main".into(),
                    checked_site: true,
                    site_region: MessageField::some(l_reg.to_proto()),
                    site_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    site_designated_rect: MessageField::some(ProtoRect {
                        x0: 100,
                        y0: 200,
                        x1: 300,
                        y1: 2000,
                        ..Default::default()
                    }),
                    site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    site_origins: vec![SiteOrigin {
                        instance: "XD".into(),
                        port: "vss".into(),
                        site_key: "main".into(),
                        ..Default::default()
                    }],
                    shape: MessageField::some(shape("m3", "vss", 100, 200, 700, 2000)),
                    ..Default::default()
                },
                Contact {
                    name: "s_row.inner.mid".into(),
                    device: "inner".into(),
                    terminal: "mid".into(),
                    checked_site: true,
                    site_region: MessageField::some(
                        Region::from_rects([Rect::new(1000, 100, 2000, 300)])
                            .unwrap()
                            .to_proto(),
                    ),
                    site_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    site_origins: vec![],
                    shape: MessageField::some(shape("m3", "mid", 1000, 100, 2000, 300)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![
            AuthoredPort {
                name: "vss".into(),
                named_sites: true,
                whole_forward: MessageField::some(AuthoredWholeForward {
                    instance: "XD".into(),
                    child_port: "vss".into(),
                    ..Default::default()
                }),
                sites: vec![AuthoredSite {
                    key: "main".into(),
                    leaves: vec![AuthoredAccessLeaf {
                        label: "forward(port(\"XD.vss\"))".into(),
                        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                            AuthoredChildSite {
                                contact: "s_row.inner.vss.main".into(),
                                row: "s_row".into(),
                                instance: "inner".into(),
                                child_port: "vss".into(),
                                child_site_key: "main".into(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            AuthoredPort {
                name: "mid".into(),
                named_sites: false,
                sites: vec![AuthoredSite {
                    key: String::new(),
                    leaves: vec![AuthoredAccessLeaf {
                        label: "contact_set(s_row, net(\"mid\"))".into(),
                        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                            AuthoredChildSite {
                                contact: "s_row.inner.mid".into(),
                                row: "s_row".into(),
                                instance: "inner".into(),
                                child_port: "mid".into(),
                                child_site_key: String::new(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // 1. Private subcell emission matches `part.ports` (order: mid, vss), has empty port_groups,
    //    preserves `XD.vss` direct-child SiteOrigin and designated strip (no mating_ends), drops
    //    private subcell name `inner` from `mid`'s origins, and emits WholeForwardRequirement.
    let emitted = draw_authored_interface::check_and_emit_with_part(
        &authored,
        &module,
        Some(&part),
        &Graph::default(),
        &Drawn::default(),
        &rows_with_subcell,
        outline,
    )
    .expect("private subcell emission succeeds")
    .expect("emitted PhysicalInterface");

    assert!(emitted.port_groups.is_empty());
    let emitted_names: Vec<&str> = emitted.ports.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(emitted_names, vec!["mid", "vss"]);

    let mid_port = &emitted.ports[0];
    assert!(mid_port.single_unnamed_site);
    assert!(
        mid_port.sites[0].origins.is_empty(),
        "private native metal must not emit private subcell name as SiteOrigin: {:?}",
        mid_port.sites[0].origins
    );

    let vss_port = &emitted.ports[1];
    assert!(!vss_port.single_unnamed_site);
    assert_eq!(vss_port.sites.len(), 1);
    assert_eq!(vss_port.sites[0].key, "main");
    assert_eq!(
        vss_port.sites[0].origins,
        vec![SiteOrigin {
            instance: "XD".into(),
            port: "vss".into(),
            site_key: "main".into(),
            ..Default::default()
        }],
        "direct-child SiteOrigin must survive across private subcell without leaking subcell name"
    );
    assert_eq!(
        vss_port.sites[0].designated.as_option(),
        Some(&DesignatedConductor {
            orientation: EnumValue::from(Axis::AXIS_VERTICAL),
            x0: 100,
            y0: 200,
            x1: 300,
            y1: 2000,
            mating_ends: vec![],
            ..Default::default()
        }),
        "designated strip must be preserved without mating_ends"
    );

    assert_eq!(emitted.requirements.len(), 1);
    let req = &emitted.requirements[0];
    assert_eq!(req.port, "vss");
    assert!(matches!(
        req.origin.as_option().and_then(|o| o.source.as_ref()),
        Some(requirement_origin::Source::Child(c)) if c.instance == "XD" && c.child_port == "vss"
    ));
    assert!(matches!(
        &req.kind,
        Some(requirement::Kind::WholeForward(wf))
            if wf.instance == "XD" && wf.child_port == "vss" && wf.site_keys == vec!["main"]
    ));

    // 2. Private subcell rejects `requires_from_parent`.
    let mut with_connect = authored.clone();
    with_connect.connects.push(AuthoredConnect {
        port: "mid".into(),
        kind: Some(authored_connect::Kind::AllSites(true)),
        ..Default::default()
    });
    let err = draw_authored_interface::check_and_emit_with_part(
        &with_connect,
        &module,
        Some(&part),
        &Graph::default(),
        &Drawn::default(),
        &rows_with_subcell,
        outline,
    )
    .expect_err("private subcell with requires_from_parent must fail");
    assert!(err.contains("requires_from_parent"), "{err}");

    // 3. Block rejects attaching local `connect(...)` to a whole-forwarded port.
    let block_mod = module_with_ports(&["mid", "vss"]);
    let mut block_connect_on_fwd = authored.clone();
    block_connect_on_fwd.connects.push(AuthoredConnect {
        port: "vss".into(),
        kind: Some(authored_connect::Kind::AllSites(true)),
        ..Default::default()
    });
    let err = draw_authored_interface::check_and_emit_with_part(
        &block_connect_on_fwd,
        &block_mod,
        None,
        &Graph::default(),
        &Drawn::default(),
        &rows_with_subcell,
        outline,
    )
    .expect_err("connect on whole-forwarded port must fail");
    assert!(
        err.contains("whole-forwarded") && err.contains("XD.vss"),
        "{err}"
    );
}

#[test]
fn whole_forward_preserves_unspecified_straight_orientation_with_designated_conductor_across_turns()
{
    use expansion_rust_proto::ledare::stick::{
        AuthoredLandmark, AuthoredLine, AuthoredLineSource, AuthoredWholeForward, authored_line,
        authored_line_source,
    };
    use physical_interface_rust_proto::ledare::{
        DesignatedConductor, SiteOrigin, WholeForwardRequirement,
    };
    use placed_rust_proto::ledare::rows::{PlacedInstance, PlacedPort};

    // Child rectangular site with `straight_orientation = AXIS_UNSPECIFIED` and
    // a designated conductor covering the entire rectangle: forwarding through
    // a private cut both unrotated (AXIS_VERTICAL) and quarter-turned
    // (AXIS_HORIZONTAL) must keep `Site.straight_orientation == AXIS_UNSPECIFIED`
    // while transforming `Site.designated.orientation` independently and still
    // resolving `midline(...)` from the designated strip.
    let cases = [
        (
            "unrotated",
            Rect::new(400, 565, 680, 1770),
            Axis::AXIS_VERTICAL,
            2 * (400 + 680),
        ),
        (
            "quarter_turned",
            Rect::new(230, 400, 1435, 680),
            Axis::AXIS_HORIZONTAL,
            2 * (400 + 680),
        ),
    ];

    for (label, site_rect, expected_des_axis, expected_mid_qnm) in cases {
        let module = module_with_ports(&["d"]);
        let outline = Rect::new(0, 0, 2000, 2000);
        let rows = Rows {
            rows: vec![Row {
                name: "cut_row".into(),
                placed_instances: vec![PlacedInstance {
                    instance: "cut".into(),
                    checked: true,
                    is_subcell: true,
                    ports: vec![PlacedPort {
                        name: "d".into(),
                        parent_net: "d".into(),
                        single_unnamed_site: true,
                        contacts: vec!["cut_row.cut.d".into()],
                        whole_forward: MessageField::some(WholeForwardRequirement {
                            instance: "X1".into(),
                            child_port: "d".into(),
                            site_keys: vec![String::new()],
                            ..Default::default()
                        }),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                contacts: vec![Contact {
                    name: "cut_row.cut.d".into(),
                    device: "cut".into(),
                    terminal: "d".into(),
                    site_key: String::new(),
                    checked_site: true,
                    site_region: MessageField::some(
                        Region::from_rects([site_rect]).unwrap().to_proto(),
                    ),
                    site_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                    site_designated_rect: MessageField::some(ProtoRect {
                        x0: site_rect.x0,
                        y0: site_rect.y0,
                        x1: site_rect.x1,
                        y1: site_rect.y1,
                        ..Default::default()
                    }),
                    site_designated_orientation: EnumValue::from(expected_des_axis),
                    site_origins: vec![SiteOrigin {
                        instance: "X1".into(),
                        port: "d".into(),
                        site_key: String::new(),
                        ..Default::default()
                    }],
                    shape: MessageField::some(shape(
                        "m3",
                        "d",
                        site_rect.x0,
                        site_rect.y0,
                        site_rect.x1,
                        site_rect.y1,
                    )),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        };
        let authored = AuthoredInterface {
            explicit_interface: true,
            ports: vec![AuthoredPort {
                name: "d".into(),
                named_sites: false,
                whole_forward: MessageField::some(AuthoredWholeForward {
                    instance: "X1".into(),
                    child_port: "d".into(),
                    ..Default::default()
                }),
                sites: vec![AuthoredSite {
                    key: String::new(),
                    leaves: vec![AuthoredAccessLeaf {
                        label: "forward(port(\"X1.d\"))".into(),
                        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                            AuthoredChildSite {
                                contact: "cut_row.cut.d".into(),
                                row: "cut_row".into(),
                                instance: "cut".into(),
                                child_port: "d".into(),
                                child_site_key: String::new(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            landmarks: vec![AuthoredLandmark {
                name: "d_mid".into(),
                line: MessageField::some(AuthoredLine {
                    label: "midline(contact_set(cut_row, net(\"d\")))".into(),
                    axis: EnumValue::from(expected_des_axis),
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        label: "contact_set(cut_row, net(\"d\"))".into(),
                        kind: Some(authored_line_source::Kind::ChildSite(Box::new(
                            AuthoredChildSite {
                                contact: "cut_row.cut.d".into(),
                                row: "cut_row".into(),
                                instance: "cut".into(),
                                child_port: "d".into(),
                                child_site_key: String::new(),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        };

        let emitted = check_and_emit_inner(
            &authored,
            &module,
            &Graph::default(),
            &Drawn::default(),
            &rows,
            outline,
        )
        .unwrap_or_else(|e| panic!("{label}: emission failed: {e}"))
        .expect("emitted PhysicalInterface");
        let site = &emitted.ports[0].sites[0];
        assert_eq!(
            site.straight_orientation.as_known(),
            Some(Axis::AXIS_UNSPECIFIED),
            "{label}: straight_orientation must remain AXIS_UNSPECIFIED and not be promoted from \
             designated.orientation"
        );
        assert_eq!(
            site.designated.as_option(),
            Some(&DesignatedConductor {
                orientation: EnumValue::from(expected_des_axis),
                x0: site_rect.x0,
                y0: site_rect.y0,
                x1: site_rect.x1,
                y1: site_rect.y1,
                mating_ends: vec![],
                ..Default::default()
            }),
            "{label}: designated conductor must be preserved with transformed orientation"
        );
        assert_eq!(emitted.landmarks.len(), 1, "{label}");
        assert_eq!(
            emitted.landmarks[0].axis.as_known(),
            Some(expected_des_axis),
            "{label}"
        );
        assert_eq!(
            emitted.landmarks[0].coordinate_quarter_nm, expected_mid_qnm,
            "{label}"
        );
    }
}

fn rules_5nm() -> OfferRules {
    let mut min_widths = std::collections::BTreeMap::new();
    min_widths.insert("m1".to_string(), 140);
    min_widths.insert("m2".to_string(), 140);
    OfferRules {
        grid_nm: 5,
        min_widths,
    }
}

fn continuable_decl(
    port: &str,
    site_key: &str,
    to_edge: &str,
    along: Option<AuthoredAccessLeaf>,
) -> AuthoredContinuable {
    AuthoredContinuable {
        port: port.into(),
        site_key: site_key.into(),
        site_explicit: !site_key.is_empty(),
        to_edge: to_edge.into(),
        along: along.map_or_else(MessageField::none, MessageField::some),
        label: format!("continuable({port:?})"),
        ..Default::default()
    }
}

#[test]
fn continuable_offer_checks_grid_parity_depth_threshold_and_edge_coverage() {
    use circuit_rust_proto::ledare::port;

    let module = module_with_ports(&["vdd"]);
    let rules = rules_5nm();
    let outline = Rect::new(0, 0, 2000, 2000);

    // 1. Odd number of grid steps across strip (255 nm on 5 nm grid) fails.
    let authored_odd = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![seg_leaf("s", &["s0"], Axis::AXIS_HORIZONTAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "right", None)],
        ..Default::default()
    };
    let graph = Graph {
        segments: vec![seg_decl("s0", "m1", Direction::RIGHT)],
        ..Default::default()
    };
    let drawn_odd = Drawn {
        shapes: vec![drawn_shape("s0", "m1", "vdd", 1000, 100, 2000, 355)],
        runs: vec![Run {
            name: "s0".into(),
            segments: vec!["s0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &authored_odd,
        &module,
        None,
        &graph,
        &drawn_odd,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("255 nm on 5 nm grid must fail even-grid-steps check");
    assert!(
        err.contains("255") && err.contains("even multiple") && err.contains("vdd"),
        "{err}"
    );

    // 2. Even number of grid steps (260 nm) passes and emits DesignatedConductor + MatingOffer.
    let drawn_even = Drawn {
        shapes: vec![drawn_shape("s0", "m1", "vdd", 1000, 100, 2000, 360)],
        runs: vec![Run {
            name: "s0".into(),
            segments: vec!["s0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let emitted = check_and_emit_with_rules(
        &authored_odd,
        &module,
        None,
        &graph,
        &drawn_even,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect("260 nm on 5 nm grid must pass")
    .expect("emitted");
    let desig = emitted.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated strip");
    assert_eq!(
        (desig.x0, desig.y0, desig.x1, desig.y1),
        (1000, 100, 2000, 360)
    );
    assert_eq!(desig.orientation.as_known(), Some(Axis::AXIS_HORIZONTAL));
    assert_eq!(desig.mating_ends.len(), 1);
    assert_eq!(
        desig.mating_ends[0].side.as_known(),
        Some(port::Edge::RIGHT)
    );
    assert!(desig.mating_ends[0].continuable);
    assert!(emitted.guarantees.iter().any(|g| matches!(
        &g.kind,
        Some(guarantee::Kind::MatingOffer(m))
            if m.port == "vdd" && m.side.as_known() == Some(port::Edge::RIGHT) && m.continuable
    )));

    // 3. Depth threshold: w = 1000, d = 400 fails; d = 500 (= w/2) passes!
    let drawn_shallow = Drawn {
        shapes: vec![drawn_shape("s0", "m1", "vdd", 1600, 0, 2000, 1000)],
        runs: vec![Run {
            name: "s0".into(),
            segments: vec!["s0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &authored_odd,
        &module,
        None,
        &graph,
        &drawn_shallow,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("d = 400 < w/2 = 500 must fail");
    assert!(
        err.contains("400") && err.contains("1000") && err.contains("depth"),
        "{err}"
    );

    let drawn_exact_half = Drawn {
        shapes: vec![drawn_shape("s0", "m1", "vdd", 1500, 0, 2000, 1000)],
        runs: vec![Run {
            name: "s0".into(),
            segments: vec!["s0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    check_and_emit_with_rules(
        &authored_odd,
        &module,
        None,
        &graph,
        &drawn_exact_half,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect("exact d = w/2 = 500 must pass");

    // 4. Horizontal conductor flush with top edge cannot offer `to = "top"`.
    let authored_perp = AuthoredInterface {
        explicit_interface: true,
        ports: authored_odd.ports.clone(),
        continuables: vec![continuable_decl("vdd", "", "top", None)],
        ..Default::default()
    };
    let drawn_top_flush = Drawn {
        shapes: vec![drawn_shape("s0", "m1", "vdd", 0, 1600, 2000, 2000)],
        runs: vec![Run {
            name: "s0".into(),
            segments: vec!["s0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &authored_perp,
        &module,
        None,
        &graph,
        &drawn_top_flush,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("horizontal wire offering top edge must fail");
    assert!(err.contains("perpendicular"), "{err}");

    // 5. One-ended vertical column (`to = "top"`) passes and omits bottom end.
    let graph_v = Graph {
        segments: vec![seg_decl("c0", "m2", Direction::UP)],
        ..Default::default()
    };
    let authored_v = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![seg_leaf("c", &["c0"], Axis::AXIS_VERTICAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "top", None)],
        ..Default::default()
    };
    let drawn_v = Drawn {
        shapes: vec![drawn_shape("c0", "m2", "vdd", 400, 1000, 800, 2000)],
        runs: vec![Run {
            name: "c0".into(),
            segments: vec!["c0".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let emitted_v = check_and_emit_with_rules(
        &authored_v,
        &module,
        None,
        &graph_v,
        &drawn_v,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect("one-ended vertical column must pass")
    .expect("emitted");
    let dv = emitted_v.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(dv.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
    assert_eq!(dv.mating_ends.len(), 1);
    assert_eq!(dv.mating_ends[0].side.as_known(), Some(port::Edge::TOP));
}

#[test]
fn continuable_maximal_strip_union_via_split_narrowing_and_branch_widening() {
    let module = module_with_ports(&["vdd"]);
    let rules = rules_5nm();

    // 1. 1000 nm wide horizontal strip: 1500 nm child strip [0, 1500] joined to
    //    300 nm outer extension [1500, 1800] (split into two pieces at a via at x = 1650).
    //    Selecting EITHER the outer piece OR the child site with `along` gives
    //    identical maximal strip [0, 1800] x [0, 1000] (depth 1800 nm)!
    let outline = Rect::new(0, 0, 1800, 1000);
    let child_reg = Region::from_rects([Rect::new(0, 0, 1500, 1000)]).unwrap();
    let rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.XC.vdd".into(),
                device: "XC".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 0, 1500, 1000)),
                site_region: MessageField::some(child_reg.to_proto()),
                site_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 0,
                    y0: 0,
                    x1: 1500,
                    y1: 1000,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_leaf = AuthoredAccessLeaf {
        label: "site(port(\"XC.vdd\"))".into(),
        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
            AuthoredChildSite {
                contact: "r0.XC.vdd".into(),
                row: "r0".into(),
                instance: "XC".into(),
                child_port: "vdd".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let ext1_leaf = AuthoredAccessLeaf {
        label: "ext1".into(),
        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: vec!["ext1".into()],
                expand_whole_run: false,
                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let ext2_leaf = AuthoredAccessLeaf {
        label: "ext2".into(),
        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: vec!["ext2".into()],
                expand_whole_run: false,
                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p0".into(),
                    source: "r0.XC.vdd".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v_mid".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "b_east".into(),
                    layer: "m1".into(),
                    side: EnumValue::from(boundary::Side::RIGHT),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "ext1".into(),
                layer: "m1".into(),
                start: "p0".into(),
                end: "v_mid".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            },
            Segment {
                name: "ext2".into(),
                layer: "m1".into(),
                start: "v_mid".into(),
                end: "b_east".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        points: vec![
            DrawnPoint {
                name: "p0".into(),
                x: 1500,
                y: 500,
                ..Default::default()
            },
            DrawnPoint {
                name: "v_mid".into(),
                x: 1650,
                y: 500,
                ..Default::default()
            },
            DrawnPoint {
                name: "b_east".into(),
                x: 1800,
                y: 500,
                ..Default::default()
            },
        ],
        shapes: vec![
            drawn_shape("ext1", "m1", "vdd", 1500, 0, 1800, 1000),
            // Extra via pad on m1 locally does not alter the wire run shape.
            drawn_shape("v_mid", "m1", "vdd", 1600, 0, 1700, 1000),
        ],
        runs: vec![Run {
            name: "ext1".into(),
            segments: vec!["ext1".into(), "ext2".into()],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut strips = Vec::new();
    for along in [ext2_leaf.clone(), child_leaf.clone()] {
        let authored = AuthoredInterface {
            explicit_interface: true,
            ports: vec![AuthoredPort {
                name: "vdd".into(),
                sites: vec![AuthoredSite {
                    leaves: vec![child_leaf.clone(), ext1_leaf.clone(), ext2_leaf.clone()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            continuables: vec![continuable_decl("vdd", "", "right", Some(along))],
            ..Default::default()
        };
        let emitted = check_and_emit_with_rules(
            &authored,
            &module,
            None,
            &graph,
            &drawn,
            &rows,
            outline,
            Some(&rules),
        )
        .expect("both `along` choices must succeed")
        .expect("emitted");
        let d = emitted.ports[0].sites[0]
            .designated
            .as_option()
            .expect("designated");
        strips.push((d.x0, d.y0, d.x1, d.y1));
    }
    assert_eq!(strips[0], (0, 0, 1800, 1000));
    assert_eq!(strips[1], (0, 0, 1800, 1000));

    // 2. Introduce a narrowing at 300 nm from the outer edge: child [0, 1400] x [0, 1000],
    //    narrow neck [1400, 1500] x [200, 800], outer piece [1500, 1800] x [0, 1000].
    //    - Selecting outer piece fails half-width depth (300 < 500)!
    //    - Selecting inner child fails edge coverage (1400 != 1800)!
    let narrow_child_reg = Region::from_rects([Rect::new(0, 0, 1400, 1000)]).unwrap();
    let narrow_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.XC.vdd".into(),
                device: "XC".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 0, 1400, 1000)),
                site_region: MessageField::some(narrow_child_reg.to_proto()),
                site_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 0,
                    y0: 0,
                    x1: 1400,
                    y1: 1000,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let narrow_graph = Graph {
        segments: vec![
            seg_decl("neck", "m1", Direction::RIGHT),
            seg_decl("outer", "m1", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let narrow_drawn = Drawn {
        shapes: vec![
            drawn_shape("neck", "m1", "vdd", 1400, 200, 1500, 800),
            drawn_shape("outer", "m1", "vdd", 1500, 0, 1800, 1000),
        ],
        runs: vec![
            Run {
                name: "neck".into(),
                segments: vec!["neck".into()],
                ..Default::default()
            },
            Run {
                name: "outer".into(),
                segments: vec!["outer".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let neck_leaf = seg_leaf("neck", &["neck"], Axis::AXIS_HORIZONTAL);
    let outer_leaf = seg_leaf("outer", &["outer"], Axis::AXIS_HORIZONTAL);
    let narrow_ports = vec![AuthoredPort {
        name: "vdd".into(),
        sites: vec![AuthoredSite {
            leaves: vec![child_leaf.clone(), neck_leaf, outer_leaf.clone()],
            ..Default::default()
        }],
        ..Default::default()
    }];
    let err_outer = check_and_emit_with_rules(
        &AuthoredInterface {
            explicit_interface: true,
            ports: narrow_ports.clone(),
            continuables: vec![continuable_decl("vdd", "", "right", Some(outer_leaf))],
            ..Default::default()
        },
        &module,
        None,
        &narrow_graph,
        &narrow_drawn,
        &narrow_rows,
        outline,
        Some(&rules),
    )
    .expect_err("outer 300 nm piece after narrowing must fail half-width depth");
    assert!(
        err_outer.contains("depth 300") && err_outer.contains("1000"),
        "{err_outer}"
    );

    let err_inner = check_and_emit_with_rules(
        &AuthoredInterface {
            explicit_interface: true,
            ports: narrow_ports,
            continuables: vec![continuable_decl(
                "vdd",
                "",
                "right",
                Some(child_leaf.clone()),
            )],
            ..Default::default()
        },
        &module,
        None,
        &narrow_graph,
        &narrow_drawn,
        &narrow_rows,
        outline,
        Some(&rules),
    )
    .expect_err("inner child strip stopped by narrowing must fail edge coverage");
    assert!(
        err_inner.contains("1400") && err_inner.contains("1800"),
        "{err_inner}"
    );

    // 3. Branch widening at the edge: 500 nm strip [0, 1000] x [0, 500] widened
    //    to 1000 nm right at the edge [600, 1000] x [0, 1000] extends at 500 nm;
    //    moving the branch inward [200, 600] x [0, 1000] leaves the strip identical!
    let branch_outline = Rect::new(0, 0, 1000, 1000);
    let branch_graph = Graph {
        segments: vec![
            seg_decl("main_s", "m1", Direction::RIGHT),
            seg_decl("branch_s", "m1", Direction::UP),
        ],
        ..Default::default()
    };
    let main_leaf = seg_leaf("main_s", &["main_s"], Axis::AXIS_HORIZONTAL);
    let branch_leaf = seg_leaf("branch_s", &["branch_s"], Axis::AXIS_VERTICAL);
    let branch_authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![main_leaf.clone(), branch_leaf],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "right", Some(main_leaf))],
        ..Default::default()
    };
    let run_branch_case = |bx0: i64, bx1: i64| {
        let drawn_b = Drawn {
            shapes: vec![
                drawn_shape("main_s", "m1", "vdd", 0, 0, 1000, 500),
                drawn_shape("branch_s", "m1", "vdd", bx0, 0, bx1, 1000),
            ],
            runs: vec![
                Run {
                    name: "main_s".into(),
                    segments: vec!["main_s".into()],
                    ..Default::default()
                },
                Run {
                    name: "branch_s".into(),
                    segments: vec!["branch_s".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let emitted = check_and_emit_with_rules(
            &branch_authored,
            &module,
            None,
            &branch_graph,
            &drawn_b,
            &Rows::default(),
            branch_outline,
            Some(&rules),
        )
        .expect("branch case must succeed")
        .expect("emitted");
        let d = emitted.ports[0].sites[0]
            .designated
            .as_option()
            .expect("designated");
        (d.x0, d.y0, d.x1, d.y1)
    };
    let at_edge = run_branch_case(600, 1000);
    let inward = run_branch_case(200, 600);
    assert_eq!(at_edge, (0, 0, 1000, 500));
    assert_eq!(inward, at_edge);

    // 4. Disjoint multi-segment `along` bridged only by another source (a child strip) must be
    //    refused; selecting one continuous piece (`w_left` or `child_leaf`) or omitting `along`
    //    succeeds and extends to the full 0..1800 strip, while a middle narrowing still fails!
    let bridged_outline = Rect::new(0, 0, 1800, 1000);
    let bridged_graph = Graph {
        segments: vec![
            seg_decl("w_left", "m1", Direction::RIGHT),
            seg_decl("w_right", "m1", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let bridged_drawn = Drawn {
        shapes: vec![
            drawn_shape("w_left", "m1", "vdd", 0, 0, 400, 500),
            drawn_shape("w_right", "m1", "vdd", 1400, 0, 1800, 500),
        ],
        runs: vec![
            Run {
                name: "w_left".into(),
                segments: vec!["w_left".into()],
                ..Default::default()
            },
            Run {
                name: "w_right".into(),
                segments: vec!["w_right".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let wire_leaf = seg_leaf("w_vdd", &["w_left", "w_right"], Axis::AXIS_HORIZONTAL);
    let left_leaf = seg_leaf("w_left", &["w_left"], Axis::AXIS_HORIZONTAL);
    let mid_child_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.XC.vdd".into(),
                device: "XC".into(),
                terminal: "vdd".into(),
                shape: MessageField::some(shape("m1", "vdd", 400, 0, 1400, 500)),
                checked_site: true,
                site_region: MessageField::some(
                    Region::from_rects([Rect::new(400, 0, 1400, 500)])
                        .unwrap()
                        .to_proto(),
                ),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 400,
                    y0: 0,
                    x1: 1400,
                    y1: 500,
                    ..Default::default()
                }),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let make_bridged_authored = |along: Option<AuthoredAccessLeaf>| AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![wire_leaf.clone(), child_leaf.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "", along)],
        ..Default::default()
    };
    let bridged_authored = make_bridged_authored(Some(wire_leaf.clone()));
    let disjoint_err = check_and_emit_with_rules(
        &bridged_authored,
        &module,
        None,
        &bridged_graph,
        &bridged_drawn,
        &mid_child_rows,
        bridged_outline,
        Some(&rules),
    )
    .expect_err("disjoint multi-segment `along` bridged only by another source must fail");
    assert!(
        disjoint_err.contains("disjoint, bent, or offset"),
        "{disjoint_err}"
    );

    // Selecting one continuous piece (`w_left`) or `child_leaf` or omitting `along` extends
    // continuously through the site's metal to (0, 0)-(1800, 500).
    for (desc, along) in [
        ("single piece w_left", Some(left_leaf.clone())),
        ("child strip XC.vdd", Some(child_leaf.clone())),
        ("omitted along", None),
    ] {
        let bridged_out = check_and_emit_with_rules(
            &make_bridged_authored(along),
            &module,
            None,
            &bridged_graph,
            &bridged_drawn,
            &mid_child_rows,
            bridged_outline,
            Some(&rules),
        )
        .unwrap_or_else(|e| panic!("{desc} must succeed: {e}"))
        .expect("emitted");
        let bd = bridged_out.ports[0].sites[0]
            .designated
            .as_option()
            .expect("designated");
        assert_eq!((bd.x0, bd.y0, bd.x1, bd.y1), (0, 0, 1800, 500), "{desc}");
    }

    // Connected site with a middle narrowing (400 nm instead of 500 nm) fails both disjoint
    // `along = wire_leaf` and single-piece `along = w_left` (stops before right edge)!
    let notched_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.XC.vdd".into(),
                device: "XC".into(),
                terminal: "vdd".into(),
                shape: MessageField::some(shape("m1", "vdd", 400, 0, 1400, 400)),
                checked_site: true,
                site_region: MessageField::some(
                    Region::from_rects([Rect::new(400, 0, 1400, 400)])
                        .unwrap()
                        .to_proto(),
                ),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &bridged_authored,
        &module,
        None,
        &bridged_graph,
        &bridged_drawn,
        &notched_rows,
        bridged_outline,
        Some(&rules),
    )
    .expect_err("notched multi-segment `along` must fail");
    assert!(err.contains("disjoint, bent, or offset"), "{err}");
    let notch_edge_err = check_and_emit_with_rules(
        &make_bridged_authored(Some(left_leaf)),
        &module,
        None,
        &bridged_graph,
        &bridged_drawn,
        &notched_rows,
        bridged_outline,
        Some(&rules),
    )
    .expect_err("notched middle must stop `along = w_left` before right edge");
    assert!(
        notch_edge_err.contains("does not reach"),
        "{notch_edge_err}"
    );
}

#[test]
fn continuable_ambiguous_square_offset_runs_and_intact_forwarded_l() {
    let module = module_with_ports(&["vdd"]);
    let rules = rules_5nm();

    // 1. Ambiguous undirected square spanning both opposite pairs fails without `to`/`along`.
    let sq_outline = Rect::new(0, 0, 1000, 1000);
    let sq_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.X.vdd".into(),
                device: "X".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 0, 1000, 1000)),
                site_region: MessageField::some(
                    Region::from_rects([Rect::new(0, 0, 1000, 1000)])
                        .unwrap()
                        .to_proto(),
                ),
                site_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let sq_authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![AuthoredAccessLeaf {
                    label: "site(port(\"X.vdd\"))".into(),
                    kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                        AuthoredChildSite {
                            contact: "r0.X.vdd".into(),
                            row: "r0".into(),
                            instance: "X".into(),
                            child_port: "vdd".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "", None)],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &sq_authored,
        &module,
        None,
        &Graph::default(),
        &Drawn::default(),
        &sq_rows,
        sq_outline,
        Some(&rules),
    )
    .expect_err("ambiguous undirected square without `to` must fail");
    assert!(err.contains("both opposite"), "{err}");

    // 2. Offset parallel runs forming a rectangle without `along` must fail asking for `along`.
    let offset_graph = Graph {
        segments: vec![
            seg_decl("r1", "m1", Direction::RIGHT),
            seg_decl("r2", "m1", Direction::RIGHT),
        ],
        ..Default::default()
    };
    let offset_drawn = Drawn {
        shapes: vec![
            drawn_shape("r1", "m1", "vdd", 0, 0, 1000, 500),
            drawn_shape("r2", "m1", "vdd", 0, 500, 1000, 1000),
        ],
        runs: vec![
            Run {
                name: "r1".into(),
                segments: vec!["r1".into()],
                ..Default::default()
            },
            Run {
                name: "r2".into(),
                segments: vec!["r2".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let offset_authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    seg_leaf("r1", &["r1"], Axis::AXIS_HORIZONTAL),
                    seg_leaf("r2", &["r2"], Axis::AXIS_HORIZONTAL),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "right", None)],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &offset_authored,
        &module,
        None,
        &offset_graph,
        &offset_drawn,
        &Rows::default(),
        sq_outline,
        Some(&rules),
    )
    .expect_err("offset parallel runs without `along` must fail");
    assert!(err.contains("offset") && err.contains("along"), "{err}");

    // 3. Intact forwarded L:
    //    Child L = [0, 1000] x [0, 400] (long horizontal arm) U [0, 200] x [400, 900] (short vertical stub).
    //    - Before burying: intact forward at wrapper outline [0, 1000] x [0, 1000] can offer `to = "right"`.
    //    - After burying right end (wrapper outline [0, 1400] x [0, 1000]): offering `to = "right"` fails!
    //    - Restoring with union + real extension [1000, 1400] x [0, 400] + `along = site(port("XL.vdd"))` succeeds!
    let l_reg =
        Region::from_rects([Rect::new(0, 0, 1000, 400), Rect::new(0, 400, 200, 900)]).unwrap();
    let l_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.XL.vdd".into(),
                device: "XL".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 0, 1000, 900)),
                site_region: MessageField::some(l_reg.to_proto()),
                site_orientation: EnumValue::from(Axis::AXIS_UNSPECIFIED),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 0,
                    y0: 0,
                    x1: 1000,
                    y1: 400,
                    ..Default::default()
                }),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let xl_leaf = AuthoredAccessLeaf {
        label: "site(port(\"XL.vdd\"))".into(),
        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
            AuthoredChildSite {
                contact: "r0.XL.vdd".into(),
                row: "r0".into(),
                instance: "XL".into(),
                child_port: "vdd".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let fwd_authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![xl_leaf.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "right", None)],
        ..Default::default()
    };
    // Before burying: succeeds!
    let ok_before = check_and_emit_with_rules(
        &fwd_authored,
        &module,
        None,
        &Graph::default(),
        &Drawn::default(),
        &l_rows,
        Rect::new(0, 0, 1000, 1000),
        Some(&rules),
    )
    .expect("intact forwarded L reaching outline must succeed")
    .expect("emitted");
    let d_before = ok_before.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(
        (d_before.x0, d_before.y0, d_before.x1, d_before.y1),
        (0, 0, 1000, 400)
    );

    // After burying right edge (wrapper outline x1 = 1400): fails!
    let err_buried = check_and_emit_with_rules(
        &fwd_authored,
        &module,
        None,
        &Graph::default(),
        &Drawn::default(),
        &l_rows,
        Rect::new(0, 0, 1400, 1000),
        Some(&rules),
    )
    .expect_err("buried intact forward end must fail edge coverage");
    assert!(
        err_buried.contains("1000") && err_buried.contains("1400"),
        "{err_buried}"
    );

    // Restoring with union + real extension + `along = site(port("XL.vdd"))`: succeeds with depth 1400!
    let ext_graph = Graph {
        segments: vec![seg_decl("ext", "m1", Direction::RIGHT)],
        ..Default::default()
    };
    let ext_drawn = Drawn {
        shapes: vec![drawn_shape("ext", "m1", "vdd", 1000, 0, 1400, 400)],
        runs: vec![Run {
            name: "ext".into(),
            segments: vec!["ext".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    let restored_authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    xl_leaf.clone(),
                    seg_leaf("ext", &["ext"], Axis::AXIS_HORIZONTAL),
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl("vdd", "", "right", Some(xl_leaf))],
        ..Default::default()
    };
    let ok_restored = check_and_emit_with_rules(
        &restored_authored,
        &module,
        None,
        &ext_graph,
        &ext_drawn,
        &l_rows,
        Rect::new(0, 0, 1400, 1000),
        Some(&rules),
    )
    .expect("restored L with union + extension + along = site(...) must succeed")
    .expect("emitted");
    let d_restored = ok_restored.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(
        (d_restored.x0, d_restored.y0, d_restored.x1, d_restored.y1),
        (0, 0, 1400, 400)
    );
}

#[test]
fn drawn_continuation_verification_checks_run_width_independently_of_pad_widening() {
    use circuit_rust_proto::ledare::port;

    let rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.X1.vdd".into(),
                device: "X1".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 100, 1000, 600)),
                site_region: MessageField::some(
                    Region::from_rects([Rect::new(0, 100, 1000, 600)])
                        .unwrap()
                        .to_proto(),
                ),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 0,
                    y0: 100,
                    x1: 1000,
                    y1: 600,
                    ..Default::default()
                }),
                site_mating_ends: vec![MatingEnd {
                    side: EnumValue::from(port::Edge::RIGHT),
                    continuable: true,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p_right".into(),
                    source: "r0.X1.vdd".into(),
                    continues: true,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Via(Box::new(Via {
                    name: "v1".into(),
                    bottom: "m1".into(),
                    top: "m2".into(),
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "east".into(),
                    layer: "m1".into(),
                    side: EnumValue::from(boundary::Side::RIGHT),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "s1".into(),
                layer: "m1".into(),
                start: "p_right".into(),
                end: "v1".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            },
            Segment {
                name: "s2".into(),
                layer: "m1".into(),
                start: "v1".into(),
                end: "east".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Valid drawn run matching [y0=100, y1=600] + wider via pad [50, 650] passes!
    let drawn_ok = Drawn {
        shapes: vec![
            drawn_shape("s1", "m1", "vdd", 500, 100, 1800, 600),
            drawn_shape("v1", "m1", "vdd", 1100, 50, 1300, 650),
        ],
        runs: vec![Run {
            name: "s1".into(),
            segments: vec!["s1".into(), "s2".into()],
            ..Default::default()
        }],
        ..Default::default()
    };
    verify_drawn_continuations_inner(&graph, &drawn_ok, &rows)
        .expect("matching run width with wider via pad must pass");

    // Narrowed drawn run [150, 550] fails even though the via pad spans [50, 650]!
    let drawn_narrow = Drawn {
        shapes: vec![
            drawn_shape("s1", "m1", "vdd", 500, 150, 1800, 550),
            drawn_shape("v1", "m1", "vdd", 1100, 50, 1300, 650),
        ],
        runs: drawn_ok.runs.clone(),
        ..Default::default()
    };
    let err = verify_drawn_continuations_inner(&graph, &drawn_narrow, &rows)
        .expect_err("narrowed continuation run must fail independent of via pad");
    assert!(
        err.contains("s1") && err.contains("does not match strip"),
        "{err}"
    );

    // Disjoint drawn run starting past x = 1000 fails full-width join check!
    let drawn_gap = Drawn {
        shapes: vec![drawn_shape("s1", "m1", "vdd", 1050, 100, 1800, 600)],
        runs: drawn_ok.runs,
        ..Default::default()
    };
    let err_gap = verify_drawn_continuations_inner(&graph, &drawn_gap, &rows)
        .expect_err("gapped run not reaching strip end must fail");
    assert!(err_gap.contains("full-width join"), "{err_gap}");
}

#[test]
fn continuable_along_rail_matches_exported_rail_extension_segments() {
    use circuit_rust_proto::ledare::port;
    use expansion_rust_proto::ledare::stick::AuthoredRail;

    let module = module_with_ports(&["vdd"]);
    let rules = rules_5nm();
    let outline = Rect::new(0, 0, 2600, 1000);
    let rows = Rows {
        rows: vec![Row {
            name: "vdd".into(),
            rail: MessageField::some(Contact {
                name: "vdd.rail".into(),
                shape: MessageField::some(shape("m1", "vdd", 800, 200, 1800, 580)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = Graph {
        segments: vec![
            seg_decl("vdd_to_l", "m1", Direction::LEFT),
            seg_decl("vdd_to_r", "m1", Direction::RIGHT),
            seg_decl("other_m1", "m1", Direction::LEFT),
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("vdd_to_l", "m1", "vdd", 0, 200, 1000, 580),
            drawn_shape("vdd_to_r", "m1", "vdd", 1600, 200, 2600, 580),
            drawn_shape("other_m1", "m1", "vdd", 0, 620, 1000, 960),
        ],
        runs: vec![
            Run {
                name: "vdd_to_l".into(),
                segments: vec!["vdd_to_l".into()],
                ..Default::default()
            },
            Run {
                name: "vdd_to_r".into(),
                segments: vec!["vdd_to_r".into()],
                ..Default::default()
            },
            Run {
                name: "other_m1".into(),
                segments: vec!["other_m1".into()],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let along_rail = AuthoredAccessLeaf {
        label: "vdd".into(),
        kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
            row: "vdd".into(),
            extra_segments: vec!["vdd_to_l".into(), "vdd_to_r".into()],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // 1. Exporting only the left extension segment with `along = vdd` succeeds
    //    for both `continuable` and `reaches`, offering a LEFT end matching the
    //    extension's geometry via the shared `resolve_along_contribution` helper.
    let ext_port = AuthoredPort {
        name: "vdd".into(),
        sites: vec![AuthoredSite {
            leaves: vec![seg_leaf(
                "run_at_end(vdd, left)",
                &["vdd_to_l"],
                Axis::AXIS_HORIZONTAL,
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let ext_only = AuthoredInterface {
        explicit_interface: true,
        ports: vec![ext_port.clone()],
        continuables: vec![continuable_decl(
            "vdd",
            "",
            "left",
            Some(along_rail.clone()),
        )],
        ..Default::default()
    };
    let emitted = check_and_emit_with_rules(
        &ext_only,
        &module,
        None,
        &graph,
        &drawn,
        &rows,
        outline,
        Some(&rules),
    )
    .expect("continuable along = rail must match exported rail extension segment")
    .expect("emitted");
    let des = emitted.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!((des.x0, des.y0, des.x1, des.y1), (0, 200, 1000, 580));
    let ends: Vec<_> = des
        .mating_ends
        .iter()
        .filter(|e| e.continuable)
        .filter_map(|e| e.side.as_known())
        .collect();
    assert_eq!(ends, vec![port::Edge::LEFT]);

    let ext_reaches = AuthoredInterface {
        explicit_interface: true,
        ports: vec![ext_port],
        reaches: vec![expansion_rust_proto::ledare::stick::AuthoredReaches {
            port: "vdd".into(),
            to_edges: vec!["left".into()],
            along: MessageField::some(along_rail.clone()),
            label: "reaches(port(\"vdd\"), to = \"left\", along = vdd)".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let emitted_reaches = check_and_emit_with_rules(
        &ext_reaches,
        &module,
        None,
        &graph,
        &drawn,
        &rows,
        outline,
        Some(&rules),
    )
    .expect("reaches along = rail must match exported rail extension segment")
    .expect("emitted");
    let des_r = emitted_reaches.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(
        (des_r.x0, des_r.y0, des_r.x1, des_r.y1),
        (0, 200, 1000, 580)
    );
    assert_eq!(des_r.mating_ends.len(), 1);
    assert_eq!(des_r.mating_ends[0].side.as_known(), Some(port::Edge::LEFT));
    assert!(!des_r.mating_ends[0].continuable);

    // 2. Exporting an unrelated segment with `along = vdd` must still fail for
    //    both `continuable` and `reaches`.
    let unrelated = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![seg_leaf("other_m1", &["other_m1"], Axis::AXIS_HORIZONTAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![continuable_decl(
            "vdd",
            "",
            "left",
            Some(along_rail.clone()),
        )],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &unrelated,
        &module,
        None,
        &graph,
        &drawn,
        &rows,
        outline,
        Some(&rules),
    )
    .expect_err("unrelated segment must not match continuable along = rail");
    assert!(err.contains("does not contribute"), "{err}");

    let unrelated_reaches = AuthoredInterface {
        explicit_interface: true,
        ports: unrelated.ports,
        reaches: vec![expansion_rust_proto::ledare::stick::AuthoredReaches {
            port: "vdd".into(),
            to_edges: vec!["left".into()],
            along: MessageField::some(along_rail),
            label: "reaches(port(\"vdd\"), to = \"left\", along = vdd)".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &unrelated_reaches,
        &module,
        None,
        &graph,
        &drawn,
        &rows,
        outline,
        Some(&rules),
    )
    .expect_err("unrelated segment must not match reaches along = rail");
    assert!(err.contains("does not contribute"), "{err}");
}

#[test]
fn drawn_continuation_verification_traces_across_via_aliased_junction() {
    use circuit_rust_proto::ledare::port;

    let rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.X1.vdd".into(),
                device: "X1".into(),
                terminal: "vdd".into(),
                checked_site: true,
                shape: MessageField::some(shape("m1", "vdd", 0, 100, 1000, 600)),
                site_region: MessageField::some(
                    Region::from_rects([Rect::new(0, 100, 1000, 600)])
                        .unwrap()
                        .to_proto(),
                ),
                site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: 0,
                    y0: 100,
                    x1: 1000,
                    y1: 600,
                    ..Default::default()
                }),
                site_mating_ends: vec![MatingEnd {
                    side: EnumValue::from(port::Edge::RIGHT),
                    continuable: true,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    for reversed_tail in [false, true] {
        let tail = if reversed_tail {
            Segment {
                name: "tail".into(),
                layer: "m1".into(),
                start: "east".into(),
                end: "lift".into(),
                direction: EnumValue::from(Direction::LEFT),
                ..Default::default()
            }
        } else {
            Segment {
                name: "tail".into(),
                layer: "m1".into(),
                start: "lift".into(),
                end: "east".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            }
        };
        let graph = Graph {
            nodes: vec![
                Node {
                    kind: Some(node::Kind::Pin(Box::new(GraphPin {
                        name: "p_right".into(),
                        source: "r0.X1.vdd".into(),
                        continues: true,
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Junction(Box::new(
                        graph_rust_proto::ledare::routing::Junction {
                            name: "j".into(),
                            layer: "m1".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Via(Box::new(Via {
                        name: "lift".into(),
                        bottom: "m1".into(),
                        top: "m2".into(),
                        at: Some("j".into()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                Node {
                    kind: Some(node::Kind::Boundary(Box::new(Boundary {
                        name: "east".into(),
                        layer: "m1".into(),
                        side: EnumValue::from(boundary::Side::RIGHT),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            segments: vec![
                Segment {
                    name: "head".into(),
                    layer: "m1".into(),
                    start: "p_right".into(),
                    end: "j".into(),
                    direction: EnumValue::from(Direction::RIGHT),
                    ..Default::default()
                },
                tail,
            ],
            ..Default::default()
        };

        let drawn_ok = Drawn {
            shapes: vec![
                drawn_shape("head", "m1", "vdd", 500, 100, 1400, 600),
                drawn_shape("tail", "m1", "vdd", 1400, 100, 2200, 600),
            ],
            runs: vec![
                Run {
                    name: "head".into(),
                    segments: vec!["head".into()],
                    ..Default::default()
                },
                Run {
                    name: "tail".into(),
                    segments: vec!["tail".into()],
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        verify_drawn_continuations_inner(&graph, &drawn_ok, &rows).unwrap_or_else(|e| {
            panic!("reversed_tail={reversed_tail}: matching tail width must pass: {e}")
        });

        let drawn_narrow_tail = Drawn {
            shapes: vec![
                drawn_shape("head", "m1", "vdd", 500, 100, 1400, 600),
                drawn_shape("tail", "m1", "vdd", 1400, 150, 2200, 550),
            ],
            runs: drawn_ok.runs,
            ..Default::default()
        };
        let err = verify_drawn_continuations_inner(&graph, &drawn_narrow_tail, &rows)
            .expect_err("narrowed tail reached via junction alias must fail verification");
        assert!(
            err.contains("tail") && err.contains("does not match strip"),
            "reversed_tail={reversed_tail}: {err}"
        );
    }
}

#[test]
fn continuable_along_rail_rejects_unrelated_collinear_segment_past_stopping_terminal() {
    use expansion_rust_proto::ledare::stick::{AuthoredContinuable, AuthoredRail};
    use lowering_rust_proto::ledare::lowering::DrawnPoint;
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let module = module_with_ports(&["vss"]);
    // Cell spans x = 0..5000, y = 0..2000; `vss` tap rail spans x = 0..1000, y = 0..500.
    // `vss_cont` continues `vss.rail` right to an ordinary m1 terminal `t_stop` at (2000, 250).
    // Two ordinary 500 nm collinear segments `ord_mid` and `ord_right` extend from `t_stop`
    // to the right cell boundary (4750, 250) and share one equal-width straight run in `drawn.runs`.
    // Because `t_stop` ended the continuation, `AuthoredRail.extra_segments` contains ONLY
    // `["vss_cont"]`. Exporting ONLY `ord_right` must NOT satisfy `along = vss_rail`.
    let outline = Rect::new(0, 0, 5000, 2000);
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "p_rail".into(),
                    source: "vss.rail".into(),
                    continues: true,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(GraphPin {
                    name: "t_stop".into(),
                    source: "r0.X1.vss".into(),
                    continues: false,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Junction(Box::new(
                    graph_rust_proto::ledare::routing::Junction {
                        name: "j_mid".into(),
                        layer: "m1".into(),
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Boundary(Box::new(Boundary {
                    name: "b_r".into(),
                    layer: "m1".into(),
                    side: EnumValue::from(boundary::Side::RIGHT),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "vss_cont".into(),
                layer: "m1".into(),
                start: "p_rail".into(),
                end: "t_stop".into(),
                direction: EnumValue::from(Direction::RIGHT),
                ..Default::default()
            },
            Segment {
                name: "ord_mid".into(),
                layer: "m1".into(),
                start: "t_stop".into(),
                end: "j_mid".into(),
                direction: EnumValue::from(Direction::RIGHT),
                width: 500,
                ..Default::default()
            },
            Segment {
                name: "ord_right".into(),
                layer: "m1".into(),
                start: "j_mid".into(),
                end: "b_r".into(),
                direction: EnumValue::from(Direction::RIGHT),
                width: 500,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![drawn_shape("vss_cont", "m1", "vss", 750, 0, 5000, 500)],
        runs: vec![Run {
            name: "vss_cont".into(),
            segments: vec!["vss_cont".into(), "ord_mid".into(), "ord_right".into()],
            ..Default::default()
        }],
        points: vec![
            DrawnPoint {
                name: "p_rail".into(),
                x: 1000,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "t_stop".into(),
                x: 2000,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "j_mid".into(),
                x: 3500,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "b_r".into(),
                x: 4750,
                y: 250,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "vss".into(),
            rail: MessageField::some(Contact {
                name: "vss.rail".into(),
                kind: EnumValue::from(ContactKind::RAIL),
                shape: MessageField::some(shape("m1", "vss", 0, 0, 1000, 500)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vss".into(),
            sites: vec![AuthoredSite {
                leaves: vec![AuthoredAccessLeaf {
                    label: "ord_right".into(),
                    kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                        AuthoredSegments {
                            segments: vec!["ord_right".into()],
                            expand_whole_run: false,
                            straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![AuthoredContinuable {
            port: "vss".into(),
            to_edge: "right".into(),
            along: MessageField::some(AuthoredAccessLeaf {
                label: "vss".into(),
                kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                    row: "vss".into(),
                    extra_segments: vec!["vss_cont".into()],
                    ..Default::default()
                }))),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let err = check_and_emit_inner(&authored, &module, &graph, &drawn, &rows, outline)
        .expect_err("ordinary segment beyond a stopping terminal must not satisfy along = rail");
    assert!(
        err.contains("does not contribute"),
        "expected non-contributing along = rail error, got: {err}"
    );
}

#[test]
fn continuable_along_rejects_disjoint_run_contribution_bridged_by_another_source() {
    use expansion_rust_proto::ledare::stick::{AuthoredContinuable, AuthoredRail};
    use lowering_rust_proto::ledare::lowering::DrawnPoint;
    use placed_rust_proto::ledare::rows::contact::Kind as ContactKind;

    let module = module_with_ports(&["vss"]);
    // Three collinear m1 segments `bridge`, `mid_pt`, `ordinary` form one straight
    // run across x = 0..5000, y = 0..500, while tap rail `rr` occupies the middle
    // span x = 1000..3600, y = 0..500. Exporting `union(bridge, rr, ordinary)`
    // leaves a gap between `bridge` ([0, 1000]) and `ordinary` ([3600, 5000]) in
    // `run(bridge)`'s own contribution, even though `rr` fills the gap in the site.
    let outline = Rect::new(0, 0, 5000, 2000);
    let graph = Graph {
        segments: vec![
            Segment {
                name: "bridge".into(),
                layer: "m1".into(),
                start: "p0".into(),
                end: "p1".into(),
                direction: EnumValue::from(Direction::RIGHT),
                width: 500,
                ..Default::default()
            },
            Segment {
                name: "mid_pt".into(),
                layer: "m1".into(),
                start: "p1".into(),
                end: "p2".into(),
                direction: EnumValue::from(Direction::RIGHT),
                width: 500,
                ..Default::default()
            },
            Segment {
                name: "ordinary".into(),
                layer: "m1".into(),
                start: "p2".into(),
                end: "p3".into(),
                direction: EnumValue::from(Direction::RIGHT),
                width: 500,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![drawn_shape("bridge", "m1", "vss", 0, 0, 5000, 500)],
        runs: vec![Run {
            name: "bridge".into(),
            segments: vec!["bridge".into(), "mid_pt".into(), "ordinary".into()],
            ..Default::default()
        }],
        points: vec![
            DrawnPoint {
                name: "p0".into(),
                x: 250,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "p1".into(),
                x: 750,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "p2".into(),
                x: 3850,
                y: 250,
                ..Default::default()
            },
            DrawnPoint {
                name: "p3".into(),
                x: 4750,
                y: 250,
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let rows = Rows {
        rows: vec![Row {
            name: "rr".into(),
            rail: MessageField::some(Contact {
                name: "rr.rail".into(),
                kind: EnumValue::from(ContactKind::RAIL),
                shape: MessageField::some(shape("m1", "vss", 1000, 0, 3600, 500)),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let make_authored = |along: Option<AuthoredAccessLeaf>| AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vss".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    AuthoredAccessLeaf {
                        label: "bridge".into(),
                        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                            AuthoredSegments {
                                segments: vec!["bridge".into()],
                                expand_whole_run: false,
                                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    },
                    AuthoredAccessLeaf {
                        label: "rr".into(),
                        kind: Some(authored_access_leaf::Kind::Rail(Box::new(AuthoredRail {
                            row: "rr".into(),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    },
                    AuthoredAccessLeaf {
                        label: "ordinary".into(),
                        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
                            AuthoredSegments {
                                segments: vec!["ordinary".into()],
                                expand_whole_run: false,
                                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                                ..Default::default()
                            },
                        ))),
                        ..Default::default()
                    },
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        continuables: vec![AuthoredContinuable {
            port: "vss".into(),
            to_edge: "right".into(),
            along: along.map_or_else(MessageField::none, MessageField::some),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Selecting `along = run(bridge)` must be refused because `run(bridge)`'s own
    // exported pieces (`bridge` and `ordinary`) have a gap bridged only by `rr`.
    let disjoint_along = AuthoredAccessLeaf {
        label: "run(bridge)".into(),
        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: vec!["bridge".into()],
                expand_whole_run: true,
                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let err = check_and_emit_inner(
        &make_authored(Some(disjoint_along)),
        &module,
        &graph,
        &drawn,
        &rows,
        outline,
    )
    .expect_err("disjoint along = run(bridge) must not be bridged by another source");
    assert!(
        err.contains("disjoint"),
        "expected disjoint along error, got: {err}"
    );

    // Selecting a single continuous piece `along = ordinary` succeeds and extends
    // continuously through the site's full rectangle to the right edge.
    let single_piece_along = AuthoredAccessLeaf {
        label: "ordinary".into(),
        kind: Some(authored_access_leaf::Kind::Segments(Box::new(
            AuthoredSegments {
                segments: vec!["ordinary".into()],
                expand_whole_run: false,
                straight_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    check_and_emit_inner(
        &make_authored(Some(single_piece_along)),
        &module,
        &graph,
        &drawn,
        &rows,
        outline,
    )
    .expect("single continuous along piece must publish")
    .expect("physical interface");

    // Omitting `along` also succeeds because the site's own union is one collinear strip.
    check_and_emit_inner(
        &make_authored(None),
        &module,
        &graph,
        &drawn,
        &rows,
        outline,
    )
    .expect("collinear full-width union without along must publish")
    .expect("physical interface");
}

#[test]
fn reaches_geometric_only_single_designation_reconciliation_and_line_at_diagnostics() {
    use std::collections::BTreeMap;

    use circuit_rust_proto::ledare::port;
    use expansion_rust_proto::ledare::stick::AuthoredReaches;
    use physical_interface_rust_proto::ledare::DesignatedConductor;

    let outline = Rect::new(0, 0, 2000, 2000);
    let rules = OfferRules {
        grid_nm: 5,
        min_widths: BTreeMap::from([("m1".into(), 230), ("m2".into(), 280)]),
    };

    // 1. Plain `reaches` allows odd-grid width (255 nm on 5 nm grid) and shallow depth (< width/2)
    //    because router-support limits apply ONLY to `continuable`, NOT `reaches`.
    let graph_narrow = Graph {
        segments: vec![seg_decl("col_s", "m2", Direction::UP)],
        ..Default::default()
    };
    let drawn_narrow_shallow = Drawn {
        shapes: vec![drawn_shape("col_s", "m2", "a", 500, 1900, 755, 2000)],
        ..Default::default()
    };
    let authored_reaches = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "a".into(),
            sites: vec![AuthoredSite {
                key: String::new(),
                leaves: vec![seg_leaf("col_s", &["col_s"], Axis::AXIS_VERTICAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        reaches: vec![AuthoredReaches {
            port: "a".into(),
            to_edges: vec!["top".into()],
            label: "reaches(port(\"a\"))".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pi = check_and_emit_with_rules(
        &authored_reaches,
        &module_with_ports(&["a"]),
        None,
        &graph_narrow,
        &drawn_narrow_shallow,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect("plain reaches must pass without router-support depth/even-grid restrictions")
    .expect("interface");
    let des = pi.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(des.orientation.as_known(), Some(Axis::AXIS_VERTICAL));
    assert_eq!((des.x0, des.y0, des.x1, des.y1), (500, 1900, 755, 2000));
    assert_eq!(des.mating_ends.len(), 1);
    assert_eq!(des.mating_ends[0].side.as_known(), Some(port::Edge::TOP));
    assert!(!des.mating_ends[0].continuable);

    // Strip stopping short of top edge fails `reaches`.
    let drawn_short = Drawn {
        shapes: vec![drawn_shape("col_s", "m2", "a", 500, 1500, 755, 1990)],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &authored_reaches,
        &module_with_ports(&["a"]),
        None,
        &graph_narrow,
        &drawn_short,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("reaches stopping short of outline edge must fail");
    assert!(err.contains("top") && err.contains("reach"), "{err}");

    // Horizontal strip flush with top edge fails `reaches(..., to = "top")` (perpendicular).
    let graph_h = Graph {
        segments: vec![seg_decl("w_h", "m2", Direction::RIGHT)],
        ..Default::default()
    };
    let drawn_h = Drawn {
        shapes: vec![drawn_shape("w_h", "m2", "a", 200, 1700, 1800, 2000)],
        ..Default::default()
    };
    let authored_perp = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "a".into(),
            sites: vec![AuthoredSite {
                key: String::new(),
                leaves: vec![seg_leaf("w_h", &["w_h"], Axis::AXIS_HORIZONTAL)],
                ..Default::default()
            }],
            ..Default::default()
        }],
        reaches: vec![AuthoredReaches {
            port: "a".into(),
            to_edges: vec!["top".into()],
            label: "reaches(port(\"a\"))".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let err = check_and_emit_with_rules(
        &authored_perp,
        &module_with_ports(&["a"]),
        None,
        &graph_h,
        &drawn_h,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("horizontal strip flush with top must not satisfy reaches(to = \"top\")");
    assert!(err.contains("horizontal") && err.contains("top"), "{err}");

    // 2. Single-designation reconciliation:
    //    - `reaches` + `continuable` on the SAME vertical strip merge cleanly (`continuable = true`).
    //    - Conflicting designations on two arms of a U-shaped site fail naming BOTH declarations.
    //    - Duplicate explicit `reaches` on the same `(port, site, side)` fail naming BOTH declarations.
    let graph_u = Graph {
        segments: vec![
            seg_decl("left_arm", "m2", Direction::UP),
            seg_decl("bridge", "m2", Direction::RIGHT),
            seg_decl("right_arm", "m2", Direction::UP),
        ],
        ..Default::default()
    };
    let drawn_u = Drawn {
        shapes: vec![
            drawn_shape("left_arm", "m2", "vref", 200, 0, 500, 2000),
            drawn_shape("bridge", "m2", "vref", 500, 800, 1200, 1100),
            drawn_shape("right_arm", "m2", "vref", 1200, 0, 1500, 2000),
            // Wider via pad on a different owner must NOT distort `midline(left_arm)`!
            drawn_shape("via_pad_extra", "m2", "vref", 150, 900, 650, 1200),
        ],
        ..Default::default()
    };
    let u_port = AuthoredPort {
        name: "vref".into(),
        sites: vec![AuthoredSite {
            key: String::new(),
            leaves: vec![
                seg_leaf("left_arm", &["left_arm"], Axis::AXIS_VERTICAL),
                seg_leaf("bridge", &["bridge"], Axis::AXIS_HORIZONTAL),
                seg_leaf("right_arm", &["right_arm"], Axis::AXIS_VERTICAL),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Agreement: `continuable(port("vref"), along = left_arm, to = "top")` + `reaches(port("vref"), along = left_arm, to = ["top", "bottom"])`.
    let agreed = AuthoredInterface {
        explicit_interface: true,
        ports: vec![u_port.clone()],
        continuables: vec![AuthoredContinuable {
            port: "vref".into(),
            to_edge: "top".into(),
            along: MessageField::some(seg_leaf("left_arm", &["left_arm"], Axis::AXIS_VERTICAL)),
            label: "continuable(port(\"vref\"))".into(),
            ..Default::default()
        }],
        reaches: vec![AuthoredReaches {
            port: "vref".into(),
            to_edges: vec!["top".into(), "bottom".into()],
            along: MessageField::some(seg_leaf("left_arm", &["left_arm"], Axis::AXIS_VERTICAL)),
            label: "reaches(port(\"vref\"))".into(),
            ..Default::default()
        }],
        line_positions: vec![AuthoredLineAt {
            label: "midline(left_arm)".into(),
            axis: EnumValue::from(Axis::AXIS_VERTICAL),
            at_nm: 350, // exact midpoint of [200, 500], unaffected by via pad [150, 650]
            line: MessageField::some(AuthoredLine {
                label: "midline(left_arm)".into(),
                axis: EnumValue::from(Axis::AXIS_VERTICAL),
                kind: Some(authored_line::Kind::Single(Box::new(seg_source(
                    "left_arm",
                    Axis::AXIS_VERTICAL,
                )))),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let pi_u = check_and_emit_with_rules(
        &agreed,
        &module_with_ports(&["vref"]),
        None,
        &graph_u,
        &drawn_u,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect("agreed continuable + reaches on left_arm + via-pad-immune line_at must pass")
    .expect("interface");
    let des_u = pi_u.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(
        (des_u.x0, des_u.y0, des_u.x1, des_u.y1),
        (200, 0, 500, 2000)
    );
    let mut ends: Vec<(port::Edge, bool)> = des_u
        .mating_ends
        .iter()
        .map(|e| (e.side.as_known().unwrap(), e.continuable))
        .collect();
    ends.sort_by_key(|(s, _)| *s as i32);
    assert_eq!(
        ends,
        vec![(port::Edge::TOP, true), (port::Edge::BOTTOM, false)]
    );

    // Conflict: `continuable` on `left_arm` + `reaches` on `right_arm` fails naming BOTH!
    let mut conflict = agreed.clone();
    conflict.reaches[0].along =
        MessageField::some(seg_leaf("right_arm", &["right_arm"], Axis::AXIS_VERTICAL));
    conflict.reaches[0].label = "reaches(port(\"vref\"), along = right_arm)".into();
    let err = check_and_emit_with_rules(
        &conflict,
        &module_with_ports(&["vref"]),
        None,
        &graph_u,
        &drawn_u,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("conflicting designations on two arms must fail");
    assert!(
        err.contains("continuable(port(\"vref\"))")
            && err.contains("reaches(port(\"vref\"), along = right_arm)"),
        "{err}"
    );

    // Duplicate explicit `reaches` on same `(port, site, side)` fails naming BOTH!
    let mut dup_r = agreed.clone();
    dup_r.continuables.clear();
    dup_r.reaches.push(AuthoredReaches {
        port: "vref".into(),
        to_edges: vec!["top".into()],
        along: MessageField::some(seg_leaf("left_arm", &["left_arm"], Axis::AXIS_VERTICAL)),
        label: "reaches(port_group(\"refs\")) (member \"vref\")".into(),
        ..Default::default()
    });
    let err = check_and_emit_with_rules(
        &dup_r,
        &module_with_ports(&["vref"]),
        None,
        &graph_u,
        &drawn_u,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("duplicate explicit reaches on same side must fail");
    assert!(
        err.contains("reaches(port(\"vref\"))")
            && err.contains("reaches(port_group(\"refs\")) (member \"vref\")"),
        "{err}"
    );

    // 3. `line_at` diagnostics distinguish missing support from wrong coordinate (including
    //    odd eighth-nm midpoints) and report declaration, frame, request, and measured value.
    let mut wrong_coord = agreed.clone();
    wrong_coord.line_positions[0].at_nm = 360;
    let err = check_and_emit_with_rules(
        &wrong_coord,
        &module_with_ports(&["vref"]),
        None,
        &graph_u,
        &drawn_u,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("wrong coordinate must fail");
    assert!(
        err.contains("wrong coordinate")
            && err.contains("midline(left_arm)")
            && err.contains("block `top` frame")
            && err.contains("360 nm")
            && err.contains("350 nm"),
        "{err}"
    );

    let mut missing_sup = agreed.clone();
    missing_sup.line_positions[0].line = MessageField::some(AuthoredLine {
        label: "midline(missing_seg)".into(),
        axis: EnumValue::from(Axis::AXIS_VERTICAL),
        kind: Some(authored_line::Kind::Single(Box::new(seg_source(
            "missing_seg",
            Axis::AXIS_VERTICAL,
        )))),
        ..Default::default()
    });
    missing_sup.line_positions[0].label = "midline(missing_seg)".into();
    let err = check_and_emit_with_rules(
        &missing_sup,
        &module_with_ports(&["vref"]),
        None,
        &graph_u,
        &drawn_u,
        &Rows::default(),
        outline,
        Some(&rules),
    )
    .expect_err("missing support must fail");
    assert!(
        err.contains("missing support")
            && err.contains("midline(missing_seg)")
            && err.contains("block `top` frame"),
        "{err}"
    );

    // 4. Intact forwarded child site preserves `Site.designated` strip with cleared `mating_ends`
    //    and lets the wrapper re-offer the opposite end along the same strip.
    let child_strip = Rect::new(200, 0, 500, 2000);
    let child_u_reg = Region::from_rects([
        child_strip,
        Rect::new(500, 800, 1200, 1100),
        Rect::new(1200, 0, 1500, 2000),
    ])
    .unwrap();
    let fwd_rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![Contact {
                name: "r0.X1.vref".into(),
                device: "X1".into(),
                terminal: "vref".into(),
                shape: MessageField::some(shape("m2", "vref", 200, 0, 1500, 2000)),
                checked_site: true,
                site_region: MessageField::some(child_u_reg.to_proto()),
                site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                site_designated_rect: MessageField::some(ProtoRect {
                    x0: child_strip.x0,
                    y0: child_strip.y0,
                    x1: child_strip.x1,
                    y1: child_strip.y1,
                    ..Default::default()
                }),
                site_mating_ends: vec![MatingEnd {
                    side: EnumValue::from(port::Edge::TOP),
                    continuable: false,
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let child_leaf = AuthoredAccessLeaf {
        label: "site(port(\"X1.vref\"))".into(),
        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
            AuthoredChildSite {
                contact: "r0.X1.vref".into(),
                row: "r0".into(),
                instance: "X1".into(),
                child_port: "vref".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    // Without wrapper `reaches`: designated strip preserved, `mating_ends` cleared!
    let wrapper_plain = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vref".into(),
            sites: vec![AuthoredSite {
                key: String::new(),
                leaves: vec![child_leaf.clone()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let pi_w = check_and_emit_inner(
        &wrapper_plain,
        &module_with_ports(&["vref"]),
        &Graph::default(),
        &Drawn::default(),
        &fwd_rows,
        outline,
    )
    .expect("forwarded U-site wrapper must pass")
    .expect("interface");
    let w_des = pi_w.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated strip preserved through intact forward");
    assert_eq!(
        (w_des.x0, w_des.y0, w_des.x1, w_des.y1),
        (200, 0, 500, 2000)
    );
    assert!(
        w_des.mating_ends.is_empty(),
        "intact forward must clear child mating_ends at wrapper boundary"
    );

    // With wrapper `reaches(port("vref"), to = "bottom")`: wrapper re-offers opposite end along same strip!
    let mut wrapper_reoffer = wrapper_plain;
    wrapper_reoffer.reaches.push(AuthoredReaches {
        port: "vref".into(),
        to_edges: vec!["bottom".into()],
        label: "reaches(port(\"vref\"))".into(),
        ..Default::default()
    });
    let pi_w2 = check_and_emit_inner(
        &wrapper_reoffer,
        &module_with_ports(&["vref"]),
        &Graph::default(),
        &Drawn::default(),
        &fwd_rows,
        outline,
    )
    .expect("wrapper re-offering bottom end along forwarded designated strip must pass")
    .expect("interface");
    let w2_des = pi_w2.ports[0].sites[0]
        .designated
        .as_option()
        .expect("designated");
    assert_eq!(w2_des.mating_ends.len(), 1);
    assert_eq!(
        w2_des.mating_ends[0].side.as_known(),
        Some(port::Edge::BOTTOM)
    );
    let _ = DesignatedConductor::default();
}

#[test]
fn checked_abutment_policy_records_in_span_forwarded_instances_only() {
    use expansion_rust_proto::ledare::stick::AuthoredReaches;
    use geometry::Side;

    let outline = Rect::new(0, 0, 2000, 2000);
    // Partial top column site from X1 at x = [200, 500], y = [1200, 2000], plus
    // a second child X2 at x = [1200, 1500], y = [1200, 2000] in a bridged union
    // where only X1 is offered via `along = site(port("X1.a"))`.
    let rows = Rows {
        rows: vec![Row {
            name: "r0".into(),
            contacts: vec![
                Contact {
                    name: "r0.X1.a".into(),
                    device: "X1".into(),
                    terminal: "a".into(),
                    shape: MessageField::some(shape("m3", "a", 200, 1200, 500, 2000)),
                    checked_site: true,
                    site_region: MessageField::some(
                        Region::from_rects([Rect::new(200, 1200, 500, 2000)])
                            .unwrap()
                            .to_proto(),
                    ),
                    site_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    site_designated_rect: MessageField::some(ProtoRect {
                        x0: 200,
                        y0: 1200,
                        x1: 500,
                        y1: 2000,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                Contact {
                    name: "r0.X2.a".into(),
                    device: "X2".into(),
                    terminal: "a".into(),
                    shape: MessageField::some(shape("m3", "a", 1200, 1200, 1500, 2000)),
                    checked_site: true,
                    site_region: MessageField::some(
                        Region::from_rects([Rect::new(1200, 1200, 1500, 2000)])
                            .unwrap()
                            .to_proto(),
                    ),
                    site_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    site_designated_orientation: EnumValue::from(Axis::AXIS_VERTICAL),
                    site_designated_rect: MessageField::some(ProtoRect {
                        x0: 1200,
                        y0: 1200,
                        x1: 1500,
                        y1: 2000,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = Graph {
        segments: vec![seg_decl("bridge", "m3", Direction::RIGHT)],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![drawn_shape("bridge", "m3", "a", 500, 1400, 1200, 1700)],
        ..Default::default()
    };
    let x1_leaf = AuthoredAccessLeaf {
        label: "site(port(\"X1.a\"))".into(),
        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
            AuthoredChildSite {
                contact: "r0.X1.a".into(),
                row: "r0".into(),
                instance: "X1".into(),
                child_port: "a".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let x2_leaf = AuthoredAccessLeaf {
        label: "site(port(\"X2.a\"))".into(),
        kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
            AuthoredChildSite {
                contact: "r0.X2.a".into(),
                row: "r0".into(),
                instance: "X2".into(),
                child_port: "a".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    };
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "a".into(),
            sites: vec![AuthoredSite {
                leaves: vec![
                    x1_leaf.clone(),
                    seg_leaf("bridge", &["bridge"], Axis::AXIS_HORIZONTAL),
                    x2_leaf,
                ],
                ..Default::default()
            }],
            ..Default::default()
        }],
        reaches: vec![AuthoredReaches {
            port: "a".into(),
            to_edges: vec!["top".into()],
            along: MessageField::some(x1_leaf),
            label: "reaches(port(\"a\"), to = \"top\", along = site(port(\"X1.a\")))".into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let policy = checked_abutment_policy_inner(&authored, &graph, &drawn, &rows, outline);
    let top_ends = policy
        .sides
        .iter()
        .find(|(s, _)| *s == Side::Top)
        .map(|(_, ends)| ends.as_slice())
        .unwrap_or(&[]);
    assert_eq!(top_ends.len(), 1);
    assert_eq!(top_ends[0].strip, Rect::new(200, 1200, 500, 2000));
    assert_eq!(
        top_ends[0].forwarded_instances,
        vec!["X1".to_string()],
        "only the in-span forwarded instance X1 must be recorded, not out-of-span X2"
    );
}

#[test]
fn checked_abutment_policy_excludes_continuations_of_forwarded_and_exported_sources() {
    use circuit_rust_proto::ledare::port;
    use geometry::Side;
    use graph_rust_proto::ledare::routing::{Node, Pin, node};
    use lowering_rust_proto::ledare::lowering::ToEdge;

    let outline = Rect::new(0, 0, 2000, 2000);
    // Row `body` places child site `body.X1.vdd` (forwarded as `vdd`) and tap
    // row `vss` places unexported local tap rail `vss.rail` (not exported).
    let rows = Rows {
        rows: vec![
            Row {
                name: "body".into(),
                contacts: vec![Contact {
                    name: "body.X1.vdd".into(),
                    device: "X1".into(),
                    terminal: "vdd".into(),
                    shape: MessageField::some(shape("m1", "vdd", 400, 1500, 1600, 1800)),
                    checked_site: true,
                    site_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    site_designated_orientation: EnumValue::from(Axis::AXIS_HORIZONTAL),
                    site_designated_rect: MessageField::some(ProtoRect {
                        x0: 400,
                        y0: 1500,
                        x1: 1600,
                        y1: 1800,
                        ..Default::default()
                    }),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Row {
                name: "vss".into(),
                rail: MessageField::some(Contact {
                    name: "vss.rail".into(),
                    shape: MessageField::some(shape("m1", "vss", 400, 200, 1600, 500)),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![
            Node {
                kind: Some(node::Kind::Pin(Box::new(Pin {
                    name: "p_vdd_l".into(),
                    source: "body.X1.vdd".into(),
                    continues: true,
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Node {
                kind: Some(node::Kind::Pin(Box::new(Pin {
                    name: "p_vss_l".into(),
                    source: "vss.rail".into(),
                    continues: true,
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        segments: vec![
            Segment {
                name: "vdd_l".into(),
                start: "p_vdd_l".into(),
                end: "b_vdd_l".into(),
                layer: "m1".into(),
                direction: EnumValue::from(Direction::LEFT),
                ..Default::default()
            },
            Segment {
                name: "vss_l".into(),
                start: "p_vss_l".into(),
                end: "b_vss_l".into(),
                layer: "m1".into(),
                direction: EnumValue::from(Direction::LEFT),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let drawn = Drawn {
        shapes: vec![
            drawn_shape("vdd_l", "m1", "vdd", 0, 1500, 400, 1800),
            drawn_shape("vss_l", "m1", "vss", 0, 200, 400, 500),
        ],
        to_edges: vec![
            ToEdge {
                segment: "vdd_l".into(),
                side: EnumValue::from(port::Edge::LEFT),
                shape: MessageField::some(shape("m1", "vdd", 0, 1500, 400, 1800)),
                ..Default::default()
            },
            ToEdge {
                segment: "vss_l".into(),
                side: EnumValue::from(port::Edge::LEFT),
                shape: MessageField::some(shape("m1", "vss", 0, 200, 400, 500)),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let authored = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![AuthoredAccessLeaf {
                    label: "site(port(\"X1.vdd\"))".into(),
                    kind: Some(authored_access_leaf::Kind::ChildSite(Box::new(
                        AuthoredChildSite {
                            contact: "body.X1.vdd".into(),
                            row: "body".into(),
                            instance: "X1".into(),
                            child_port: "vdd".into(),
                            ..Default::default()
                        },
                    ))),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let policy = checked_abutment_policy_inner(&authored, &graph, &drawn, &rows, outline);
    let left_ends = policy
        .sides
        .iter()
        .find(|(s, _)| *s == Side::Left)
        .map(|(_, ends)| ends.as_slice())
        .unwrap_or(&[]);
    assert_eq!(
        left_ends.len(),
        1,
        "only the genuinely unexported tap-rail continuation (vss_l) may be exempted, not the \
         unoffered continuation of forwarded site body.X1.vdd: {left_ends:?}"
    );
    assert_eq!(left_ends[0].net, "vss");
    assert_eq!(left_ends[0].strip, Rect::new(0, 200, 400, 500));
    assert!(
        left_ends[0]
            .contributors
            .contains(&Rect::new(400, 200, 1600, 500)),
        "unexported tap-rail continuation must recover its in-span tap rail body"
    );

    // An exported PinNode whose terminal *name* collides with an unrelated
    // unexported rail's source (`"vss.rail"`), while its own `Pin.source` is
    // `"body.X1.vdd"`, must suppress ONLY `"body.X1.vdd"` and leave
    // `"vss.rail"`'s unexported continuation exempted.
    let mut graph_alias = graph.clone();
    graph_alias.nodes.push(Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: "vss.rail".into(),
            source: "body.X1.vdd".into(),
            continues: false,
            ..Default::default()
        }))),
        ..Default::default()
    });
    let authored_pin_node = AuthoredInterface {
        explicit_interface: true,
        ports: vec![AuthoredPort {
            name: "vdd".into(),
            sites: vec![AuthoredSite {
                leaves: vec![AuthoredAccessLeaf {
                    label: "terminal(\"vss.rail\")".into(),
                    kind: Some(authored_access_leaf::Kind::PinNode("vss.rail".into())),
                    ..Default::default()
                }],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let policy_alias =
        checked_abutment_policy_inner(&authored_pin_node, &graph_alias, &drawn, &rows, outline);
    let left_ends_alias = policy_alias
        .sides
        .iter()
        .find(|(s, _)| *s == Side::Left)
        .map(|(_, ends)| ends.as_slice())
        .unwrap_or(&[]);
    assert_eq!(
        left_ends_alias.len(),
        1,
        "exporting a PinNode named `vss.rail` with source `body.X1.vdd` must suppress only \
         `body.X1.vdd`, leaving unrelated unexported `vss.rail` continuation exempted: \
         {left_ends_alias:?}"
    );
    assert_eq!(left_ends_alias[0].net, "vss");
}
