// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for post-lowering authored interface assembly, exact-region
//! invariants, directed straight-conductor orientation preservation, exact
//! quarter-nm landmark evaluation, and `line_at` checking.

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect as ProtoRect, Shape};
use circuit_rust_proto::ledare::{Module, Port};
use draw_authored_interface::check_and_emit_inner;
use expansion_rust_proto::ledare::stick::{
    AuthoredAccessLeaf, AuthoredChildSite, AuthoredConnect, AuthoredInterface, AuthoredLandmark,
    AuthoredLine, AuthoredLineAt, AuthoredLineMidpoint, AuthoredLineSource, AuthoredPort,
    AuthoredSegments, AuthoredSite, AuthoredSiteKeys, authored_access_leaf, authored_connect,
    authored_line, authored_line_source,
};
use geometry::Rect;
use graph_rust_proto::ledare::routing::{Graph, Segment, segment::Direction};
use lowering_rust_proto::ledare::lowering::{Drawn, Owned, Run};
use physical_interface::Region;
use physical_interface_rust_proto::ledare::{Axis, ConnectForm, guarantee, requirement};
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
                        label: "site(X1.out, main)".into(),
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
                        label: "forward(\"XD.vss\")".into(),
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
                        label: "contact_set(s_row, \"mid\")".into(),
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
                        label: "forward(\"X1.d\")".into(),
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
                    label: "midline(contact_set(cut_row, \"d\"))".into(),
                    axis: EnumValue::from(expected_des_axis),
                    kind: Some(authored_line::Kind::Single(Box::new(AuthoredLineSource {
                        label: "contact_set(cut_row, \"d\")".into(),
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
