// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration test for Proportional scene synthesis: exact placed poly,
//! diffusion runs, and multi-cut vias.

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use graph_rust_proto::ledare::routing::{Node, Segment, Via, node, segment};
use lowering_rust_proto::ledare::lowering::{Drawn, Owned};
use placement_rust_proto::ledare::rows::{Declarations, DeclaredFrame, DeclaredRow, declared_row};

#[test]
fn proportional_mode_uses_exact_placed_poly_diff_runs_and_multicut_vias() {
    use lowering_rust_proto::ledare::lowering::{DrawnPoint, Run};
    use placed_rust_proto::ledare::rows::Owner;

    let (mut expanded, mut rows) = layout_view_testing::minimal_expanded_and_rows();
    // Add two real transistor fingers on `pair` with a split-diffusion gap
    // (-100..100), exact 300 nm channel length, real poly overhang (100..1150),
    // and a horizontal poly gate strap on `inp`.
    let row_shapes = vec![
        ("diff", "s", [-800, 250, -500, 950]),
        ("diff", "", [-500, 250, -200, 950]),
        ("diff", "x", [-200, 250, -100, 950]),
        ("diff", "out", [100, 250, 200, 950]),
        ("diff", "", [200, 250, 500, 950]),
        ("diff", "s", [500, 250, 800, 950]),
        ("poly", "inp", [-500, 100, -200, 1150]),
        ("poly", "inp", [-500, 100, -120, 320]),
        ("poly", "inn", [200, 100, 500, 1150]),
        ("m1", "x", [-530, 200, -270, 1000]),
    ];
    for (idx, (layer, net, r)) in row_shapes.into_iter().enumerate() {
        rows.shapes.push(Shape {
            layer: layer.to_owned(),
            net: net.to_owned(),
            rect: MessageField::some(Rect {
                x0: r[0],
                y0: r[1],
                x1: r[2],
                y1: r[3],
                ..Default::default()
            }),
            ..Default::default()
        });
        rows.owners.push(Owner {
            shape: idx as i32,
            row: "pair".to_owned(),
            ..Default::default()
        });
    }

    // Add a 2-segment straight run on m2, a 2-cut via on `x@t0`, a stacked
    // `m1` -> `m3` via on `x_end@t0`, and a `$pad_join` bridge in `Drawn`.
    let mut g = expanded.graph.into_option().unwrap_or_default();
    g.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "x_mid@t0".to_owned(),
            bottom: "m1".to_owned(),
            top: "m2".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "x_end@t0".to_owned(),
            bottom: "m1".to_owned(),
            top: "m3".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.segments.push(Segment {
        name: "run_s0".to_owned(),
        layer: "m2".to_owned(),
        start: "x@t0".to_owned(),
        end: "x_mid@t0".to_owned(),
        direction: EnumValue::from(segment::Direction::RIGHT),
        ..Default::default()
    });
    g.segments.push(Segment {
        name: "run_s1".to_owned(),
        layer: "m2".to_owned(),
        start: "x_mid@t0".to_owned(),
        end: "x_end@t0".to_owned(),
        direction: EnumValue::from(segment::Direction::RIGHT),
        ..Default::default()
    });
    expanded.graph = MessageField::some(g);

    let drawn = Drawn {
        points: vec![
            DrawnPoint {
                name: "x@t0".to_owned(),
                x: -400,
                y: 1600,
                ..Default::default()
            },
            DrawnPoint {
                name: "x_mid@t0".to_owned(),
                x: 0,
                y: 1600,
                ..Default::default()
            },
            DrawnPoint {
                name: "x_end@t0".to_owned(),
                x: 400,
                y: 1600,
                ..Default::default()
            },
        ],
        runs: vec![Run {
            name: "run_s0".to_owned(),
            segments: vec!["run_s0".to_owned(), "run_s1".to_owned()],
            ..Default::default()
        }],
        shapes: vec![
            Owned {
                owner: "run_s0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -470,
                        y0: 1530,
                        x1: 470,
                        y1: 1670,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via1".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -475,
                        y0: 1525,
                        x1: -325,
                        y1: 1675,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via1".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -155,
                        y0: 1525,
                        x1: -5,
                        y1: 1675,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -470,
                        y0: 1530,
                        x1: -330,
                        y1: 1670,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x_mid@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -70,
                        y0: 1530,
                        x1: 70,
                        y1: 1670,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x_end@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 330,
                        y0: 1530,
                        x1: 470,
                        y1: 1670,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "x_end@t0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "via2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 300,
                        y0: 1500,
                        x1: 500,
                        y1: 1700,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Owned {
                owner: "$pad_join:x@t0:x_mid@t0:0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m2".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -325,
                        y0: 1530,
                        x1: -155,
                        y1: 1670,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Provide a 2-finger declaration so `finger_plan_for_row` matches the 2 channels.
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Transistors(Box::new(
                    placement_rust_proto::ledare::rows::Transistors {
                        name: "pair".to_owned(),
                        left: vec!["M1".to_owned(), "M2".to_owned()],
                        ..Default::default()
                    },
                ))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    let mut circuit = circuit_rust_proto::ledare::Package::default();
    let mut nl = circuit_rust_proto::ledare::Netlist::default();
    for (name, g_net) in [("M1", "inp"), ("M2", "inn")] {
        nl.devices.push(circuit_rust_proto::ledare::Device {
            name: name.to_owned(),
            kind: Some(circuit_rust_proto::ledare::device::Kind::Mosfet(Box::new(
                circuit_rust_proto::ledare::Mosfet {
                    d: "x".to_owned(),
                    g: g_net.to_owned(),
                    s: "s".to_owned(),
                    b: "s".to_owned(),
                    fingers: 1,
                    multiplier: 1,
                    ..Default::default()
                },
            ))),
            ..Default::default()
        });
    }
    circuit.top = "top".to_owned();
    circuit.modules.push(circuit_rust_proto::ledare::Module {
        name: "top".to_owned(),
        body: Some(circuit_rust_proto::ledare::module::Body::Netlist(Box::new(
            nl,
        ))),
        ..Default::default()
    });

    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "exact_prop",
            pdk_name: "demo",
            expanded: Some(&expanded.encode_to_vec()),
            rows_initial: Some(&rows.encode_to_vec()),
            rows_lowered: Some(&rows.encode_to_vec()),
            drawn: Some(&drawn.encode_to_vec()),
            declarations: Some(&declarations.encode_to_vec()),
            circuit: Some(&circuit.encode_to_vec()),
            ..Default::default()
        },
        Path::new("exact_prop.stk"),
        true,
        &layout_view::html::Options {
            id: Some("rv-exact".to_owned()),
            height: Some(540),
        },
    )
    .expect("exact proportional render succeeds");

    let s = &rendered.scene;
    let poly_li = *s.palette.by_name.get("poly").expect("poly layer");
    let diff_li = *s.palette.by_name.get("diff").expect("diff layer");
    let m2_li = *s.palette.by_name.get("m2").expect("m2 layer");
    let via1_li = *s.palette.by_name.get("via1").expect("via1 layer");

    let loop_bbox = |ring: &[(f64, f64)]| {
        let mut b = [
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ];
        for &(x, y) in ring {
            b[0] = b[0].min(x);
            b[1] = b[1].min(y);
            b[2] = b[2].max(x);
            b[3] = b[3].max(y);
        }
        b
    };

    // 1. Gate poly uses exact 300 nm channel length, exact Y=100..1150, and
    //    unions the horizontal gate strap (-500..-120, 100..320) seamlessly.
    let poly_boxes: Vec<[f64; 4]> = s
        .p_merged
        .iter()
        .filter(|p| p.layer == poly_li)
        .flat_map(|p| p.loops.iter().map(|r| loop_bbox(r)))
        .collect();
    assert!(
        poly_boxes.contains(&[-500.0, 100.0, -120.0, 1150.0]),
        "left gate poly unions finger + strap at exact nm coordinates: {poly_boxes:?}"
    );
    assert!(
        poly_boxes.contains(&[200.0, 100.0, 500.0, 1150.0]),
        "right gate poly has exact 300 nm width and Y=100..1150: {poly_boxes:?}"
    );

    // 2. Split diffusion gap (-100..100) is preserved (two disjoint diff polys).
    let diff_boxes: Vec<[f64; 4]> = s
        .p_merged
        .iter()
        .filter(|p| p.layer == diff_li)
        .flat_map(|p| p.loops.iter().map(|r| loop_bbox(r)))
        .collect();
    assert_eq!(
        diff_boxes,
        vec![[-800.0, 250.0, -100.0, 950.0], [100.0, 250.0, 800.0, 950.0]],
        "split diffusion gap is preserved cleanly"
    );

    // 3. Multi-segment m2 run keeps exact 140 nm thickness (y=1530..1670) with
    //    no synthetic 220 nm fallback bloat.
    let m2_boxes: Vec<[f64; 4]> = s
        .p_merged
        .iter()
        .filter(|p| p.layer == m2_li)
        .flat_map(|p| p.loops.iter().map(|r| loop_bbox(r)))
        .collect();
    assert!(
        m2_boxes
            .iter()
            .all(|b| (b[1] - 1530.0).abs() < 1e-3 && (b[3] - 1670.0).abs() < 1e-3),
        "m2 multi-segment run uses exact 140 nm width from Drawn.runs: {m2_boxes:?}"
    );

    // 4. 2-cut via `x@t0` emits two separate 150x150 cut squares (not one merged blob),
    //    and stacked `m1` -> `m3` via `x_end@t0` preserves its intermediate `via2` cut.
    let via1_boxes: Vec<[f64; 4]> = s
        .p_merged
        .iter()
        .filter(|p| p.layer == via1_li)
        .flat_map(|p| p.loops.iter().map(|r| loop_bbox(r)))
        .collect();
    assert!(
        via1_boxes.contains(&[-475.0, 1525.0, -325.0, 1675.0])
            && via1_boxes.contains(&[-155.0, 1525.0, -5.0, 1675.0]),
        "2-cut via keeps both individual 150x150 cuts separate: {via1_boxes:?}"
    );
    let via2_li = *s.palette.by_name.get("via2").expect("via2 layer");
    let via2_boxes: Vec<[f64; 4]> = s
        .p_merged
        .iter()
        .filter(|p| p.layer == via2_li)
        .flat_map(|p| p.loops.iter().map(|r| loop_bbox(r)))
        .collect();
    assert!(
        via2_boxes.contains(&[300.0, 1500.0, 500.0, 1700.0]),
        "stacked m1->m3 via preserves its intermediate via2 cut: {via2_boxes:?}"
    );
}
