// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Continued rails and strips: their widths, their anchors and what of them
//! is refused.

use graph_rust_proto::ledare::routing::boundary::Side;
use placing::Footprint;

use crate::checked::checked;
use crate::conductor::{RailSides, continued_runs, held, one_conductor};
use crate::name;
use crate::testing::request_testing::graph::pin::NativeArea;
use crate::testing::request_testing::graph::segment::Direction::{LEFT, RIGHT, UP};
use crate::testing::request_testing::{
    boundary, first, junction, pin, rect, request, segment, via,
};
use crate::testing::{fixed_box, request_testing, tech};

use super::*;

#[test]
fn opposing_rail_continuations_share_run_identity_and_via_holding() {
    // Two equal-width aligned rails (`tap.left`, `tap.right`) continued into a
    // shared via `v` chain into one straight run `[c_left, c_right]`:
    // `continued_runs` records both rail sources under the run's owner `c_left`,
    // `holding`/`held` record both rails covering `v`, and `one_conductor`
    // treats both the merged run and `v`'s covered pad as one conductor with
    // straps on either rail (while keeping the two rails' straps separate).
    use request_testing::graph::segment::Direction::LEFT;
    use request_testing::{request_pin, shape};
    let mut m = first("gf180mcuD");
    let rail_l = rect(-2000, -180, -1000, 180);
    let rail_r = rect(1000, -180, 2000, 180);
    *m.placed
        .get_or_insert_default()
        .native_rows
        .get_or_insert_default() = placed_rust_proto::ledare::rows::Rows {
        rows: vec![
            placed_rust_proto::ledare::rows::Row {
                name: "left".into(),
                envelope: buffa::MessageField::some(rail_l.clone()),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "tap.left".into(),
                    shape: buffa::MessageField::some(shape("m1", "vss", rail_l.clone())),
                    region: buffa::MessageField::some(rail_l.clone()),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
            placed_rust_proto::ledare::rows::Row {
                name: "right".into(),
                envelope: buffa::MessageField::some(rail_r.clone()),
                contacts: vec![placed_rust_proto::ledare::rows::Contact {
                    name: "tap.right".into(),
                    shape: buffa::MessageField::some(shape("m1", "vss", rail_r.clone())),
                    region: buffa::MessageField::some(rail_r.clone()),
                    kind: buffa::EnumValue::from(
                        placed_rust_proto::ledare::rows::contact::Kind::RAIL,
                    ),
                    ..Default::default()
                }],
                ..Default::default()
            },
        ],
        least: vec![0],
        ..Default::default()
    };
    m.pins
        .push(request_pin("tap.left", shape("m1", "vss", rail_l.clone())));
    m.pins
        .push(request_pin("tap.right", shape("m1", "vss", rail_r.clone())));
    let req = request(&m);

    let mut graph = Graph {
        nodes: vec![
            pin("rl", "tap.left", NativeArea::OFF),
            pin("rr", "tap.right", NativeArea::OFF),
            via("v", "m1", "m2", None, None),
        ],
        segments: vec![
            segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
            segment("c_right", "m1", "rr", "v", LEFT, 360, true),
        ],
        ..Default::default()
    };
    let mut terminals = Ordered::new();
    terminals.insert(
        "rl".into(),
        Shape::new("m1", Rect::new(-2000, -180, -1000, 180), "vss"),
    );
    terminals.insert(
        "rr".into(),
        Shape::new("m1", Rect::new(1000, -180, 2000, 180), "vss"),
    );
    let mut sources = Ordered::new();
    sources.insert("rl".into(), "tap.left".into());
    sources.insert("rr".into(), "tap.right".into());
    sources.insert("sl".into(), "tap.left".into());
    sources.insert("sr".into(), "tap.right".into());

    let mut continued = Ordered::new();
    continued.insert("c_left".into(), vec!["tap.left".into()]);
    continued.insert("c_right".into(), vec!["tap.right".into()]);

    let runs = vec![vec![
        segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
        segment("c_right", "m1", "v", "rr", RIGHT, 360, true),
    ]];
    let run_map = continued_runs(&runs, &continued);
    assert_eq!(
        run_map.get("c_left"),
        Some(&vec!["tap.left".to_string(), "tap.right".to_string()])
    );

    let run_fp = fixed_box(
        "c_left",
        "m1",
        "vss",
        (-1180, -180, 1180, 180),
        &["rl", "v", "rr"],
    );
    let via_pad = fixed_box("v", "m1", "vss", (-130, -130, 130, 130), &["v"]);
    let strap_l = fixed_box("strap_l", "m1", "vss", (-1600, 0, -1360, 600), &["sl"]);
    let strap_r = fixed_box("strap_r", "m1", "vss", (1360, 0, 1600, 600), &["sr"]);
    let held_map = held(
        &req,
        &graph,
        &terminals,
        &sources,
        &[
            run_fp.clone(),
            via_pad.clone(),
            strap_l.clone(),
            strap_r.clone(),
        ],
        &continued,
    );
    assert_eq!(
        held_map.get("v"),
        Some(&vec![
            ("tap.left".to_string(), "m1".to_string()),
            ("tap.right".to_string(), "m1".to_string()),
        ])
    );

    let pieces = Ordered::new();
    let rail_sides = RailSides::new();
    let check = |a: &Footprint, b: &Footprint| {
        one_conductor(a, b, &run_map, &sources, &held_map, &pieces, &rail_sides)
    };
    assert!(check(&run_fp, &strap_l));
    assert!(check(&run_fp, &strap_r));
    assert!(check(&via_pad, &strap_l));
    assert!(check(&via_pad, &strap_r));
    assert!(!check(&strap_l, &strap_r));

    // A third continuing segment leaving `v`, where two continuations already meet,
    // is refused cleanly rather than silently picking one rail.
    graph.nodes.push(via("v2", "m1", "m2", None, None));
    graph
        .segments
        .push(segment("c_extra", "m1", "v", "v2", RIGHT, 360, true));
    let mut nodes_map = Ordered::new();
    let mut alias_map = Ordered::new();
    for n in &graph.nodes {
        nodes_map.insert(name(n).to_string(), n.clone());
        alias_map.insert(name(n).to_string(), name(n).to_string());
    }
    let mut terminals_mut = terminals.clone();
    let err = super::continuing(
        &req,
        &graph,
        &nodes_map,
        &mut terminals_mut,
        &alias_map,
        &tech("gf180mcuD"),
    )
    .unwrap_err();
    assert!(
        format!("{err:?}").contains("where 2 rail continuations already meet"),
        "{err:?}"
    );

    // Asymmetric chain lengths (`rl -> v` in 1 hop vs `rr -> a -> b -> v` in 3 hops),
    // with `c_extra` listed before the multi-hop chain and tested in both directions,
    // must still reject `c_extra` at the meeting point regardless of traversal order.
    for extra_dir in [RIGHT, LEFT] {
        let asym = Graph {
            nodes: vec![
                pin("rl", "tap.left", NativeArea::OFF),
                pin("rr", "tap.right", NativeArea::OFF),
                via("a", "m1", "m2", None, None),
                via("b", "m1", "m2", None, None),
                via("v", "m1", "m2", None, None),
                via("v2", "m1", "m2", None, None),
            ],
            segments: vec![
                segment("c_left", "m1", "rl", "v", RIGHT, 360, true),
                segment("c_extra", "m1", "v", "v2", extra_dir, 360, true),
                segment("c_r1", "m1", "rr", "a", LEFT, 360, true),
                segment("c_r2", "m1", "a", "b", LEFT, 360, true),
                segment("c_r3", "m1", "b", "v", LEFT, 360, true),
            ],
            ..Default::default()
        };
        let mut asym_nodes = Ordered::new();
        let mut asym_alias = Ordered::new();
        for n in &asym.nodes {
            asym_nodes.insert(name(n).to_string(), n.clone());
            asym_alias.insert(name(n).to_string(), name(n).to_string());
        }
        let mut asym_terms = terminals.clone();
        let err = super::continuing(
            &req,
            &asym,
            &asym_nodes,
            &mut asym_terms,
            &asym_alias,
            &tech("gf180mcuD"),
        )
        .unwrap_err();
        assert!(
            format!("{err:?}").contains("where 2 rail continuations already meet"),
            "dir={extra_dir:?}: {err:?}"
        );
    }
}

#[test]
fn explicit_pin_continuations_trace_before_straight_runs_and_anchor_both_ends() {
    use buffa::{EnumValue, MessageField};
    use circuit_rust_proto::ledare::port;
    use physical_interface_rust_proto::ledare::{
        Axis, CanonicalRegion, MatingEnd, RegionSlab, YInterval,
    };
    use placed_rust_proto::ledare::rows::{
        Contact as ProtoContact, Row as ProtoRow, Rows as ProtoRows,
        contact::Kind as ProtoContactKind,
    };
    use request_testing::{request_pin, shape as proto_shape};

    let make_checked_contact = |name: &str,
                                device: &str,
                                layer: &str,
                                net: &str,
                                strip: Rect,
                                upright: bool,
                                ends: &[port::Edge]|
     -> ProtoContact {
        let r = rect(strip.x0, strip.y0, strip.x1, strip.y1);
        ProtoContact {
            name: name.to_string(),
            device: device.to_string(),
            terminal: net.to_string(),
            shape: MessageField::some(proto_shape(layer, net, r.clone())),
            region: MessageField::some(r.clone()),
            kind: EnumValue::from(ProtoContactKind::TERMINAL),
            checked_site: true,
            site_region: MessageField::some(CanonicalRegion {
                slabs: vec![RegionSlab {
                    x0: strip.x0,
                    x1: strip.x1,
                    y_intervals: vec![YInterval {
                        y0: strip.y0,
                        y1: strip.y1,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }),
            site_designated_rect: if ends.is_empty() {
                MessageField::none()
            } else {
                MessageField::some(r)
            },
            site_designated_orientation: EnumValue::from(if ends.is_empty() {
                Axis::AXIS_UNSPECIFIED
            } else if upright {
                Axis::AXIS_VERTICAL
            } else {
                Axis::AXIS_HORIZONTAL
            }),
            site_mating_ends: ends
                .iter()
                .map(|&side| MatingEnd {
                    side: EnumValue::from(side),
                    continuable: true,
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        }
    };
    let cont_pin = |name: &str, source: &str| -> Node {
        Node {
            kind: Some(Kind::Pin(Box::new(request_testing::graph::Pin {
                name: name.to_string(),
                source: source.to_string(),
                native_area: EnumValue::from(NativeArea::OFF),
                continues: true,
                ..Default::default()
            }))),
            ..Default::default()
        }
    };
    let build_req = |contacts: Vec<ProtoContact>, graph: Graph| -> Request {
        let mut m = first("sky130A");
        m.pins.clear();
        for c in &contacts {
            m.pins
                .push(request_pin(&c.name, c.shape.as_option().unwrap().clone()));
        }
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = ProtoRows {
            rows: vec![ProtoRow {
                name: "r0".into(),
                envelope: MessageField::some(rect(0, 0, 4000, 2000)),
                contacts,
                ..Default::default()
            }],
            ..Default::default()
        };
        m.graph = MessageField::some(graph);
        request(&m)
    };

    let tech_sky = tech("sky130A");

    // 1. Straddling m2 path: X4 offers continuable m2 strip (width 1000, depth 600 -> inset 100!).
    //    Path passes via `v_x1` at m1 pin `x1_p`, continues to ordinary m2 pin `x6_p` and STOPS there
    //    (segment after `x6_p` stays un-continued at width 0!). A side branch on m3 from `v_x1`
    //    neither inherits the constraint nor breaks the straight m2 path.
    let req_straddle = build_req(
        vec![
            make_checked_contact(
                "r0.X4.vss",
                "X4",
                "m2",
                "vss",
                Rect::new(0, 0, 600, 1000),
                false,
                &[port::Edge::RIGHT],
            ),
            make_checked_contact(
                "r0.X1.vss",
                "X1",
                "m1",
                "vss",
                Rect::new(1000, 0, 1400, 400),
                false,
                &[],
            ),
            make_checked_contact(
                "r0.X6.vss",
                "X6",
                "m2",
                "vss",
                Rect::new(2000, 0, 2400, 1000),
                false,
                &[],
            ),
            make_checked_contact(
                "r0.X2.vss",
                "X2",
                "m1",
                "vss",
                Rect::new(3000, 0, 3400, 400),
                false,
                &[],
            ),
        ],
        Graph {
            nodes: vec![
                cont_pin("x4_r", "r0.X4.vss"),
                pin("x1_p", "r0.X1.vss", NativeArea::OFF),
                via("v_x1", "m1", "m2", Some("x1_p"), None),
                junction("j_branch", "m2", false),
                pin("x6_p", "r0.X6.vss", NativeArea::OFF),
                pin("x2_p", "r0.X2.vss", NativeArea::OFF),
                via("v_x2", "m1", "m2", Some("x2_p"), None),
                via("v_branch", "m2", "m3", Some("j_branch"), None),
                boundary("top_m3", "m3", Side::TOP),
            ],
            segments: vec![
                segment("s1", "m2", "x4_r", "v_x1", RIGHT, 0, false),
                segment("s2a", "m2", "v_x1", "j_branch", RIGHT, 0, false),
                segment("s2", "m2", "j_branch", "x6_p", RIGHT, 0, false),
                segment("s3", "m2", "x6_p", "v_x2", RIGHT, 0, false),
                segment("branch_m3", "m3", "v_branch", "top_m3", UP, 0, false),
            ],
            ..Default::default()
        },
    );
    let res = checked(
        &req_straddle,
        &req_straddle.graph,
        &req_straddle.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("straddling explicit continuation must check cleanly");
    assert_eq!(
        res.continued.get("s1"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert_eq!(
        res.continued.get("s2a"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert_eq!(
        res.continued.get("s2"),
        Some(&vec!["r0.X4.vss".to_string()])
    );
    assert!(
        res.continued.get("s3").is_none(),
        "continuation must stop at ordinary m2 pin x6_p"
    );
    assert!(
        res.continued.get("branch_m3").is_none(),
        "side branch on m3 must not inherit constraint"
    );
    let seg_w = |n: &str| {
        res.graph
            .segments
            .iter()
            .find(|s| s.name == n)
            .unwrap()
            .width
    };
    assert_eq!(seg_w("s1"), 1000);
    assert_eq!(seg_w("s2"), 1000);
    assert_eq!(seg_w("s3"), 0);
    assert_eq!(seg_w("branch_m3"), 0);
    // Depth 600, width 1000 -> inset = min(500, 600 - 500) = 100!
    assert_eq!(res.continuation_anchors.len(), 1);
    assert_eq!(res.continuation_anchors[0].depth, 600);
    assert_eq!(res.continuation_anchors[0].width, 1000);

    // 2. Both endpoints pointing into an intermediate via `v_mid`: BOTH origins are kept
    //    on BOTH pieces, reversed order yields identical origins, and unequal widths produce
    //    the exact same conflict regardless of segment order.
    let run_meeting_via = |w_left: i64, w_right: i64, reversed: bool| {
        let segs = if !reversed {
            vec![
                segment("from_x1", "m1", "x1_r", "v_mid", RIGHT, 0, false),
                segment("from_x2", "m1", "x2_l", "v_mid", LEFT, 0, false),
            ]
        } else {
            vec![
                segment("from_x2", "m1", "v_mid", "x2_l", RIGHT, 0, false),
                segment("from_x1", "m1", "v_mid", "x1_r", LEFT, 0, false),
            ]
        };
        let req = build_req(
            vec![
                make_checked_contact(
                    "r0.X1.vss",
                    "X1",
                    "m1",
                    "vss",
                    Rect::new(0, 0, 1000, w_left),
                    false,
                    &[port::Edge::LEFT, port::Edge::RIGHT],
                ),
                make_checked_contact(
                    "r0.X2.vss",
                    "X2",
                    "m1",
                    "vss",
                    Rect::new(2000, 0, 3000, w_right),
                    false,
                    &[port::Edge::LEFT, port::Edge::RIGHT],
                ),
            ],
            Graph {
                nodes: vec![
                    cont_pin("x1_r", "r0.X1.vss"),
                    cont_pin("x2_l", "r0.X2.vss"),
                    via("v_mid", "m1", "m2", None, None),
                ],
                segments: segs,
                ..Default::default()
            },
        );
        checked(&req, &req.graph, &req.pins, &Ordered::new(), &tech_sky)
    };
    let ok_fwd = run_meeting_via(500, 500, false).expect("matching strips meeting at via");
    let ok_rev = run_meeting_via(500, 500, true).expect("reversed matching strips meeting at via");
    for ok in [&ok_fwd, &ok_rev] {
        for seg_name in ["from_x1", "from_x2"] {
            let mut origins = ok.continued.get(seg_name).cloned().unwrap_or_default();
            origins.sort();
            assert_eq!(
                origins,
                vec!["r0.X1.vss".to_string(), "r0.X2.vss".to_string()]
            );
        }
        assert_eq!(ok.continuation_anchors.len(), 2);
    }
    let err_a = format!(
        "{:?}",
        run_meeting_via(500, 600, false).expect_err("unequal widths must fail")
    );
    let err_b = format!(
        "{:?}",
        run_meeting_via(500, 600, true).expect_err("reversed unequal widths must fail")
    );
    fn body(s: &str) -> &str {
        s.split_once(": ").map_or(s, |(_, rest)| rest)
    }
    assert_eq!(
        body(&err_a),
        body(&err_b),
        "width conflict must be order-independent"
    );
    assert!(
        err_a.contains("X1.vss")
            && err_a.contains("x1_r")
            && err_a.contains("X2.vss")
            && err_a.contains("x2_l"),
        "{err_a}"
    );
    assert!(err_a.contains("x1_r") && err_a.contains("x2_l"), "{err_a}");

    // 3. Stopping at a via placed AT an ordinary m2 pin (alias check on m2):
    let req_via_m2 = build_req(
        vec![
            make_checked_contact(
                "r0.X4.vss",
                "X4",
                "m2",
                "vss",
                Rect::new(0, 0, 1000, 500),
                false,
                &[port::Edge::RIGHT],
            ),
            make_checked_contact(
                "r0.X6.vss",
                "X6",
                "m2",
                "vss",
                Rect::new(1500, 0, 2000, 500),
                false,
                &[],
            ),
        ],
        Graph {
            nodes: vec![
                cont_pin("x4_r", "r0.X4.vss"),
                pin("x6_p", "r0.X6.vss", NativeArea::OFF),
                via("v_x6", "m2", "m3", Some("x6_p"), None),
                boundary("east", "m2", Side::RIGHT),
            ],
            segments: vec![
                segment("before_via", "m2", "x4_r", "v_x6", RIGHT, 0, false),
                segment("after_via", "m2", "v_x6", "east", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let res_via_m2 = checked(
        &req_via_m2,
        &req_via_m2.graph,
        &req_via_m2.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("via at ordinary m2 pin check");
    assert!(res_via_m2.continued.contains_key("before_via"));
    assert!(
        !res_via_m2.continued.contains_key("after_via"),
        "via placed at ordinary m2 pin must stop m2 continuation trace"
    );

    // 4. Reject unoffered end (LEFT when only RIGHT is offered), duplicate requests on
    //    the same (source, end), and competing collinear successors.
    let one_end_contact = || {
        vec![make_checked_contact(
            "r0.X1.vss",
            "X1",
            "m1",
            "vss",
            Rect::new(0, 0, 1000, 500),
            false,
            &[port::Edge::RIGHT],
        )]
    };
    let req_wrong_end = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_l", "r0.X1.vss"),
                boundary("west", "m1", Side::LEFT),
            ],
            segments: vec![segment("s_l", "m1", "p_l", "west", LEFT, 0, false)],
            ..Default::default()
        },
    );
    let err = checked(
        &req_wrong_end,
        &req_wrong_end.graph,
        &req_wrong_end.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("unoffered left end must fail");
    assert!(format!("{err:?}").contains("left"), "{err:?}");

    let req_dup = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_r1", "r0.X1.vss"),
                cont_pin("p_r2", "r0.X1.vss"),
                boundary("e1", "m1", Side::RIGHT),
                boundary("e2", "m1", Side::RIGHT),
            ],
            segments: vec![
                segment("s1", "m1", "p_r1", "e1", RIGHT, 0, false),
                segment("s2", "m1", "p_r2", "e2", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let err = checked(
        &req_dup,
        &req_dup.graph,
        &req_dup.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("duplicate request on same end must fail");
    assert!(
        format!("{err:?}").contains("both request a continuation"),
        "{err:?}"
    );

    let req_compete = build_req(
        one_end_contact(),
        Graph {
            nodes: vec![
                cont_pin("p_r", "r0.X1.vss"),
                junction("j", "m1", false),
                boundary("e1", "m1", Side::RIGHT),
                boundary("e2", "m1", Side::RIGHT),
            ],
            segments: vec![
                segment("s0", "m1", "p_r", "j", RIGHT, 0, false),
                segment("s1", "m1", "j", "e1", RIGHT, 0, false),
                segment("s2", "m1", "j", "e2", RIGHT, 0, false),
            ],
            ..Default::default()
        },
    );
    let err = checked(
        &req_compete,
        &req_compete.graph,
        &req_compete.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect_err("competing collinear successors must fail");
    assert!(format!("{err:?}").contains("competing"), "{err:?}");
}

#[test]
fn mixed_pin_and_segment_continuation_syntax_enforces_width_conflicts_and_duplicate_ends() {
    use buffa::{EnumValue, MessageField};
    use placed_rust_proto::ledare::rows::{
        Contact as ProtoContact, Row as ProtoRow, Rows as ProtoRows,
        contact::Kind as ProtoContactKind,
    };
    use request_testing::{request_pin, shape as proto_shape};

    let make_tap_row =
        |row_name: &str, x0: i64, x1: i64, height: i64| -> (ProtoRow, ProtoContact) {
            let r = rect(x0, 0, x1, height);
            let contact = ProtoContact {
                name: format!("{row_name}.rail"),
                shape: MessageField::some(proto_shape("m1", "vss", r.clone())),
                region: MessageField::some(r.clone()),
                kind: EnumValue::from(ProtoContactKind::RAIL),
                ..Default::default()
            };
            let row = ProtoRow {
                name: row_name.into(),
                envelope: MessageField::some(r),
                rail: MessageField::some(contact.clone()),
                ..Default::default()
            };
            (row, contact)
        };
    let cont_pin = |name: &str, source: &str, continues: bool| -> Node {
        Node {
            kind: Some(Kind::Pin(Box::new(request_testing::graph::Pin {
                name: name.into(),
                source: source.into(),
                native_area: EnumValue::from(NativeArea::OFF),
                continues,
                ..Default::default()
            }))),
            ..Default::default()
        }
    };
    let build_req = |rows: Vec<(ProtoRow, ProtoContact)>, graph: Graph| -> Request {
        let mut m = first("sky130A");
        m.pins.clear();
        let mut proto_rows = Vec::new();
        for (row, contact) in rows {
            m.pins.push(request_pin(
                &contact.name,
                contact.shape.as_option().unwrap().clone(),
            ));
            proto_rows.push(row);
        }
        let gaps_n = proto_rows.len().saturating_sub(1);
        *m.placed
            .get_or_insert_default()
            .native_rows
            .get_or_insert_default() = ProtoRows {
            rows: proto_rows,
            least: vec![0; gaps_n],
            stated: vec![
                placed_rust_proto::ledare::rows::Gap {
                    gap: Some(placed_rust_proto::ledare::rows::gap::Gap::AtLeast(0)),
                    ..Default::default()
                };
                gaps_n
            ],
            ..Default::default()
        };
        m.graph = MessageField::some(graph);
        request(&m)
    };

    let tech_sky = tech("sky130A");

    // 1. Mixed-syntax opposing bridge between a 320 nm rail and a 600 nm rail
    //    must reject the width conflict whether the bridge is one segment or two
    //    segments meeting at a junction, and regardless of which side uses
    //    `Pin.continues` vs legacy `Segment.continues`.
    for (left_explicit, split_at_junc) in
        [(true, false), (false, false), (true, true), (false, true)]
    {
        let (nodes, segs) = if split_at_junc {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", left_explicit),
                    cont_pin("p_r", "right_tap.rail", !left_explicit),
                    junction("j_mid", "m1", false),
                ],
                vec![
                    segment("s_l", "m1", "p_l", "j_mid", RIGHT, 0, !left_explicit),
                    segment("s_r", "m1", "p_r", "j_mid", LEFT, 0, left_explicit),
                ],
            )
        } else if left_explicit {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", true),
                    cont_pin("p_r", "right_tap.rail", false),
                ],
                vec![segment("bridge", "m1", "p_r", "p_l", LEFT, 0, true)],
            )
        } else {
            (
                vec![
                    cont_pin("p_l", "left_tap.rail", false),
                    cont_pin("p_r", "right_tap.rail", true),
                ],
                vec![segment("bridge", "m1", "p_l", "p_r", RIGHT, 0, true)],
            )
        };
        let req = build_req(
            vec![
                make_tap_row("left_tap", 0, 1000, 320),
                make_tap_row("right_tap", 2000, 3000, 600),
            ],
            Graph {
                nodes,
                segments: segs,
                ..Default::default()
            },
        );
        let err = format!(
            "{:?}",
            checked(&req, &req.graph, &req.pins, &Ordered::new(), &tech_sky).expect_err(
                &format!(
                    "mixed-syntax width mismatch (left_explicit={left_explicit}, split={split_at_junc}) must fail"
                )
            )
        );
        assert!(
            err.contains("left_tap.rail")
                && err.contains("right_tap.rail")
                && err.contains("0.32")
                && err.contains("0.6"),
            "left_explicit={left_explicit} split={split_at_junc}: {err}"
        );
    }

    // 2. Matching 340 nm widths under mixed syntax succeed, recording BOTH rail
    //    origins on the bridge and linking opposing `meets_pin` anchors.
    let req_match = build_req(
        vec![
            make_tap_row("left_tap", 0, 1000, 340),
            make_tap_row("right_tap", 2000, 3000, 340),
        ],
        Graph {
            nodes: vec![
                cont_pin("p_l", "left_tap.rail", true),
                cont_pin("p_r", "right_tap.rail", false),
            ],
            segments: vec![segment("bridge", "m1", "p_r", "p_l", LEFT, 0, true)],
            ..Default::default()
        },
    );
    let ok = checked(
        &req_match,
        &req_match.graph,
        &req_match.pins,
        &Ordered::new(),
        &tech_sky,
    )
    .expect("matching mixed-syntax bridge must succeed");
    let mut origins = ok.continued.get("bridge").cloned().unwrap_or_default();
    origins.sort();
    assert_eq!(
        origins,
        vec!["left_tap.rail".to_string(), "right_tap.rail".to_string()]
    );
    assert_eq!(ok.continuation_anchors.len(), 2);
    assert!(
        ok.continuation_anchors
            .iter()
            .any(|a| a.pin == "p_l" && a.meets_pin.as_ref().map(|(p, _)| p.as_str()) == Some("p_r"))
            && ok.continuation_anchors.iter().any(|a| {
                a.pin == "p_r" && a.meets_pin.as_ref().map(|(p, _)| p.as_str()) == Some("p_l")
            }),
        "opposing mixed-syntax anchors must link meets_pin: {:?}",
        ok.continuation_anchors
    );

    // 3. Mixed-syntax duplicate requests on the SAME rail end (one via
    //    `Pin.continues` and one via legacy `Segment.continues`) must be refused
    //    in both declaration orders.
    for explicit_first in [true, false] {
        let (nodes, segs) = if explicit_first {
            (
                vec![
                    cont_pin("p_exp", "tap.rail", true),
                    cont_pin("p_leg", "tap.rail", false),
                    boundary("e1", "m1", Side::RIGHT),
                    boundary("e2", "m1", Side::RIGHT),
                ],
                vec![
                    segment("s_exp", "m1", "p_exp", "e1", RIGHT, 0, false),
                    segment("s_leg", "m1", "p_leg", "e2", RIGHT, 0, true),
                ],
            )
        } else {
            (
                vec![
                    cont_pin("p_leg", "tap.rail", false),
                    cont_pin("p_exp", "tap.rail", true),
                    boundary("e1", "m1", Side::RIGHT),
                    boundary("e2", "m1", Side::RIGHT),
                ],
                vec![
                    segment("s_leg", "m1", "p_leg", "e1", RIGHT, 0, true),
                    segment("s_exp", "m1", "p_exp", "e2", RIGHT, 0, false),
                ],
            )
        };
        let req_dup = build_req(
            vec![make_tap_row("tap", 0, 1000, 340)],
            Graph {
                nodes,
                segments: segs,
                ..Default::default()
            },
        );
        let err = format!(
            "{:?}",
            checked(
                &req_dup,
                &req_dup.graph,
                &req_dup.pins,
                &Ordered::new(),
                &tech_sky,
            )
            .expect_err("mixed-syntax duplicate end request must fail")
        );
        assert!(
            err.contains("both request a continuation") && err.contains("right"),
            "explicit_first={explicit_first}: {err}"
        );
    }
}
