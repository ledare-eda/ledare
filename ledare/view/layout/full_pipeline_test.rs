// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Integration tests for the full `layout_view` pipeline: IR coverage,
//! plain-text summary, static SVG export, pure-IR discovery, `no_end_pads`,
//! and wildcard `.lyp` mask key mapping.

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::{Caller, Origin, UnpairedPin};
use graph_rust_proto::ledare::routing::{Distance, Graph, Node, Segment, Via, node, segment};
use lowering_rust_proto::ledare::lowering::{
    Choices, CutKept, Drawn, OrderTaken, Owned, RoomTaken, RoomVia, SideTaken, cut_choice,
    room_taken,
};
use placed_rust_proto::ledare::rows::{NoCut, Reach};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Taps, declared_row,
};
use statements_rust_proto::ledare::{Ordered, ordered};

#[test]
fn full_ir_coverage_summary_svg_and_mask_mode() {
    let (mut expanded, mut rows) = layout_view_testing::minimal_expanded_and_rows();
    expanded.top_to_bottom = true;
    expanded.unpaired.push(UnpairedPin {
        pin: "pair.out.sd.1".to_owned(),
        contact: "pair.out.sd.1".to_owned(),
        statement: "mirror_x".to_owned(),
        start: 12,
        end: 20,
        ..Default::default()
    });
    expanded.provenance.push(Origin {
        name: "dist_1".to_owned(),
        start: 10,
        end: 18,
        callers: vec![Caller {
            start: 0,
            end: 5,
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut g = expanded.graph.into_option().unwrap_or_default();
    g.distances.push(Distance {
        name: "dist_1".to_owned(),
        first: "pair.x.sd.0".to_owned(),
        second: "x@t0".to_owned(),
        most: 5000,
        label: "short_esc".to_owned(),
        ..Default::default()
    });
    // The same two points held up and down, which the detail says.
    g.distances.push(Distance {
        name: "dist_2".to_owned(),
        first: "pair.x.sd.0".to_owned(),
        second: "x@t0".to_owned(),
        most: 2000,
        label: "short_rise".to_owned(),
        across_y: true,
        ..Default::default()
    });
    expanded.graph = MessageField::some(g);
    rows.reaches.push(Reach {
        lower: "pair".to_owned(),
        upper: "pair".to_owned(),
        most: 15000,
        reason: "latch-up".to_owned(),
        ..Default::default()
    });
    rows.rows[0].contacts[0].no_cuts.push(NoCut {
        cut: "m1_m2".to_owned(),
        why: "tight pitch".to_owned(),
        ..Default::default()
    });

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: "core".to_owned(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Taps(Box::new(Taps {
                    name: "ring_bot".to_owned(),
                    net: "vss".to_owned(),
                    ring: "guard".to_owned(),
                    around: "pair".to_owned(),
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let drawn = Drawn {
        cuts_kept: vec![CutKept {
            choice: "x@t0".to_owned(),
            why: "single cut sufficient".to_owned(),
            ..Default::default()
        }],
        end_rooms: vec![Owned {
            owner: "t0.x".to_owned(),
            shape: MessageField::some(Shape {
                layer: "m2".to_owned(),
                net: "x".to_owned(),
                rect: MessageField::some(Rect {
                    x0: -600,
                    y0: 1400,
                    x1: -200,
                    y1: 1600,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }],
        choices: MessageField::some(Choices {
            rooms: vec![RoomTaken {
                choice: "cut_x".to_owned(),
                vias: vec![RoomVia {
                    via: "x@t0".to_owned(),
                    ..Default::default()
                }],
                way: EnumValue::from(cut_choice::Way::X),
                mode: EnumValue::from(room_taken::Mode::AUTO),
                free: String::new(),
                stated: false,
                ..Default::default()
            }],
            orders: vec![OrderTaken {
                order: MessageField::some(Ordered {
                    first: "x".to_owned(),
                    second: "out".to_owned(),
                    relation: EnumValue::from(ordered::Relation::LEFT_OF),
                    ..Default::default()
                }),
                open: true,
                stated: false,
                ..Default::default()
            }],
            sides: vec![SideTaken {
                via: "x@t0".to_owned(),
                layer: "m2".to_owned(),
                other: "t0.x".to_owned(),
                relation: EnumValue::from(ordered::Relation::LEFT_OF),
                ..Default::default()
            }],
            ..Default::default()
        }),
        ..Default::default()
    };

    let square_gds = include_bytes!("gds/testdata/square.gds");
    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "demo_block",
            pdk_name: "demo_pdk",
            expanded: Some(&expanded.encode_to_vec()),
            rows_initial: Some(&rows.encode_to_vec()),
            rows_lowered: Some(&rows.encode_to_vec()),
            drawn: Some(&drawn.encode_to_vec()),
            declarations: Some(&declarations.encode_to_vec()),
            gds: Some(square_gds),
            source_name: "demo.stk.star",
            source_text: Some("line1\nline2\nline3\n"),
            ..Default::default()
        },
        Path::new("demo.stk.star"),
        false,
        &layout_view::html::Options {
            id: Some("rv-full".to_owned()),
            height: Some(600),
        },
    )
    .expect("full render succeeds");

    // Mask GDS embedded alongside scene JSON.
    assert!(rendered.html.contains("\"mask\":{"));
    // Summary includes all Phase 3 coverage sections.
    assert!(rendered.summary.contains("demo_block (demo_pdk)"));
    assert!(rendered.summary.contains("Mask"));
    assert!(rendered.summary.contains("Fill mirrored across the middle"));
    assert!(rendered.summary.contains("Unpaired pin: pair.out.sd.1"));
    assert!(rendered.summary.contains("short_esc"));
    // Each distance's detail names its own axis.
    let detail = |title: &str| {
        rendered
            .scene
            .statements
            .iter()
            .find(|s| s.title == title)
            .unwrap_or_else(|| panic!("the statement {title}"))
            .detail
            .clone()
    };
    assert_eq!(
        detail("short_esc"),
        "Holds `pair.x.sd.0` and `x@t0` within 5.000 µm across x."
    );
    assert_eq!(
        detail("short_rise"),
        "Holds `pair.x.sd.0` and `x@t0` within 2.000 µm across y."
    );
    assert!(rendered.summary.contains("Guard ring guard"));
    assert!(rendered.summary.contains("Kept 1-cut: x@t0"));
    assert!(rendered.summary.contains("Solver via-cut choices"));
    assert!(rendered.summary.contains("Solver-chosen open orders"));
    assert!(rendered.summary.contains("Solver via-pad sides"));
    assert!(rendered.summary.contains("via :1"));

    // Deterministic pure-Rust SVG in both Logical and Proportional modes.
    let svg_logical =
        layout_view::svg::render(&rendered.scene, false, 640, 480).expect("logical svg");
    let svg_prop =
        layout_view::svg::render(&rendered.scene, true, 640, 480).expect("proportional svg");
    assert!(svg_logical.starts_with("<svg "));
    assert!(svg_logical.ends_with("</svg>\n"));
    assert!(svg_prop.starts_with("<svg "));
    assert_eq!(
        svg_logical,
        layout_view::svg::render(&rendered.scene, false, 640, 480)
            .expect("deterministic logical svg")
    );

    // Frames' names stand together under the drawing, apart, and end within it.
    let mut scene = rendered.scene;
    let frame = |name: &str, l: [f64; 4], p: [f64; 4]| layout_view::scene::FrameBox {
        name: name.to_owned(),
        l,
        p,
        l_axis_x: 0.0,
        p_axis_x: 0.0,
    };
    scene.frames = vec![
        frame(
            "a_long_name",
            [0.0, 0.0, 10.0, 90.0],
            [0.0, 0.0, 300.0, 2000.0],
        ),
        frame(
            "one_at_the_edge",
            [12.0, 40.0, 30.0, 60.0],
            [400.0, 900.0, 900.0, 1500.0],
        ),
    ];
    scene.cell_l = [0.0, 0.0, 30.0, 90.0];
    scene.cell_p = [0.0, 0.0, 900.0, 2000.0];
    for prop in [false, true] {
        let svg = layout_view::svg::render(&scene, prop, 640, 480).expect("svg");
        let number = |line: &str, key: &str| -> f64 {
            let at = line.split(key).nth(1).and_then(|s| s.split('"').next());
            at.expect(key).parse().expect("a number")
        };
        let names = svg.lines().filter(|line| line.contains(">frame: "));
        let names: Vec<&str> = names.collect();
        let heights = [names[0], names[1]].map(|line| number(line, " y=\""));
        assert_eq!(heights[1] - heights[0], 11.0);
        let cell = svg.lines().find(|l| l.contains("stroke-dasharray=\"4 4\""));
        let cell = cell.expect("the cell's outline");
        let right = number(cell, " x=\"") + number(cell, " width=\"");
        let wide = 5.4 * "frame: one_at_the_edge".len() as f64;
        assert!((number(names[1], " x=\"") + wide - right).abs() < 0.2);
    }
}

#[test]
fn pure_ir_discovery_and_constraint_headers() {
    // Procedural layout with empty `Expanded.frames`: pure-IR discovery must
    // synthesize vertical columns, horizontal lanes, freedom analysis, margin
    // headers, static via glyphs, and 2-column `held_by`/`left_open` items.
    let (mut expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    expanded.frames.clear();
    let mut g = expanded.graph.into_option().unwrap_or_default();
    g.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "free_col@t0".to_owned(),
            bottom: "m1".to_owned(),
            top: "m2".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "free_col@t1".to_owned(),
            bottom: "m2".to_owned(),
            top: "m3".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.segments.push(Segment {
        name: "h_run".to_owned(),
        layer: "m2".to_owned(),
        start: "x@t0".to_owned(),
        end: "free_col@t0".to_owned(),
        direction: EnumValue::from(segment::Direction::RIGHT),
        ..Default::default()
    });
    g.segments.push(Segment {
        name: "v_free".to_owned(),
        layer: "m3".to_owned(),
        start: "free_col@t0".to_owned(),
        end: "free_col@t1".to_owned(),
        direction: EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });
    expanded.graph = MessageField::some(g);

    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "proc_demo",
            pdk_name: "demo",
            expanded: Some(&expanded.encode_to_vec()),
            rows_initial: Some(&rows.encode_to_vec()),
            ..Default::default()
        },
        Path::new("proc_demo.stk.star"),
        true,
        &layout_view::html::Options {
            id: Some("rv-proc".to_owned()),
            height: Some(540),
        },
    )
    .expect("pure-IR render succeeds");

    let s = &rendered.scene;
    assert!(
        !s.col_headers.is_empty(),
        "pure-IR discovery finds vertical columns"
    );
    assert!(
        !s.track_headers.is_empty(),
        "pure-IR discovery finds horizontal lanes"
    );
    assert!(!s.row_headers.is_empty(), "row margin headers emitted");
    assert!(!s.vias.is_empty(), "static via glyphs emitted");
    assert!(
        s.col_headers.iter().any(|c| c.freedom == "free"),
        "free vertical column classified as free"
    );
    let free_col_ent = s
        .entities
        .iter()
        .find(|e| e.kind == "column" && e.freedom == "free")
        .expect("free column entity");
    assert!(!free_col_ent.held_by.is_empty());
    assert!(!free_col_ent.left_open.is_empty());
    assert!(
        free_col_ent
            .overlays
            .iter()
            .any(|ov| matches!(ov, layout_view::scene::OverlayKind::RangeBand { .. })),
        "free column has RangeBand constraint overlay"
    );
}

#[test]
fn no_end_pads_respects_at_and_layers_and_excludes_kept_end_rooms() {
    use cell_rust_proto::ledare::RelaxationStatement;
    use lowering_rust_proto::ledare::lowering::{Drawn, Owned};
    use statements_rust_proto::ledare::{Statement, statement};

    let (mut expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let mut g = expanded.graph.into_option().unwrap_or_default();
    let add_via = |g: &mut Graph, name: &str, bottom: &str, top: &str| {
        g.nodes.push(Node {
            kind: Some(node::Kind::Via(Box::new(Via {
                name: name.to_owned(),
                bottom: bottom.to_owned(),
                top: top.to_owned(),
                ..Default::default()
            }))),
            ..Default::default()
        });
        g.segments.push(Segment {
            name: format!("seg_{name}"),
            start: "pair.x.sd.0".to_owned(),
            end: name.to_owned(),
            layer: bottom.to_owned(),
            direction: EnumValue::from(segment::Direction::UP),
            ..Default::default()
        });
    };
    add_via(&mut g, "v_kept", "m1", "m2");
    add_via(&mut g, "v_target", "m1", "m2");
    add_via(&mut g, "v_other_at", "m1", "m2");
    add_via(&mut g, "v_other_layer", "m3", "m4");
    expanded.graph = MessageField::some(g);
    expanded.statements.push(Statement {
        kind: Some(statement::Kind::NoEndPads(Box::new(RelaxationStatement {
            nets: vec!["x".to_owned()],
            layers: vec!["m2".to_owned()],
            at: vec!["v_target".to_owned()],
            why: "tight at v_target".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });

    let drawn = Drawn {
        end_rooms: vec![Owned {
            owner: "v_kept".to_owned(),
            shape: MessageField::some(Shape {
                layer: "m2".to_owned(),
                net: "x".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 0,
                    y0: 0,
                    x1: 300,
                    y1: 300,
                    ..Default::default()
                }),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };

    let built = layout_view::scene::build(&layout_view::scene::Inputs {
        title: "pads",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: Some(&drawn),
        declarations: None,
        rows_statements: None,
        circuit: None,
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: None,
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("scene builds");

    let via_no_end_pad = |name: &str| {
        let ei = built
            .entities
            .iter()
            .position(|e| e.name == name)
            .unwrap_or_else(|| panic!("missing via {name}"));
        built
            .vias
            .iter()
            .find(|v| v.entity == ei)
            .unwrap_or_else(|| panic!("missing glyph {name}"))
            .no_end_pad
    };
    assert!(
        !via_no_end_pad("v_kept"),
        "kept Drawn.end_rooms must NOT set noEndPad"
    );
    assert!(
        via_no_end_pad("v_target"),
        "matching no_end_pads(net, layer, at) must set noEndPad"
    );
    assert!(
        !via_no_end_pad("v_other_at"),
        "via outside `at` must NOT set noEndPad"
    );
    assert!(
        !via_no_end_pad("v_other_layer"),
        "via outside `layers` must NOT set noEndPad"
    );

    let rlx_stmt = built
        .statements
        .iter()
        .find(|s| s.kind == "no_end_pads")
        .expect("no_end_pads statement");
    assert!(
        rlx_stmt.title.contains("at=[v_target]"),
        "{}",
        rlx_stmt.title
    );
    assert!(rlx_stmt.title.contains("layers=[m2]"), "{}", rlx_stmt.title);
    assert_eq!(rlx_stmt.entities.len(), 1);
    assert!(rlx_stmt.nets.is_empty());
}

#[test]
fn wildcard_lyp_populates_mask_key_layers_and_svg_rejects_unavailable_modes() {
    let square_gds = include_bytes!("gds/testdata/square.gds");
    // Wildcard `.lyp` `1/*` matches both GDS keys `(1, 0)` and `(1, 1)` in square.gds.
    let wildcard_lyp = r#"<?xml version="1.0" encoding="utf-8"?>
<layer-properties>
  <properties>
    <frame-color>#ff0000</frame-color>
    <fill-color>#ff0000</fill-color>
    <dither-pattern>I0</dither-pattern>
    <width>1</width>
    <visible>true</visible>
    <transparent>false</transparent>
    <name>all_layer_1</name>
    <source>1/*@1</source>
  </properties>
</layer-properties>"#;

    let rendered = layout_view::render_all(
        &layout_view::RawInputs {
            title: "wildcard",
            gds: Some(square_gds),
            mask_only: true,
            layer_properties: Some(wildcard_lyp),
            ..Default::default()
        },
        Path::new("square.gds"),
        true,
        &layout_view::html::Options {
            id: Some("wc-test".to_owned()),
            height: Some(400),
        },
    )
    .expect("wildcard mask view renders");
    // Both `(1, 0)` and `(1, 1)` (if present) or `(2, 0)` appear in maskKeyLayers,
    // and `(1, 0)` maps to layer index 0.
    assert!(
        rendered.html.contains("\"maskKeyLayers\":{"),
        "maskKeyLayers emitted"
    );
    assert!(rendered.html.contains("\"1/0\":[0]"), "1/0 maps to [0]");

    // SVG export must reject Mask-only scenes (both logical and prop).
    assert!(layout_view::svg::render(&rendered.scene, false, 640, 480).is_err());
    assert!(layout_view::svg::render(&rendered.scene, true, 640, 480).is_err());

    // SVG export must also reject proportional mode on a logical-only scene.
    let (expanded, rows) = layout_view_testing::minimal_expanded_and_rows();
    let logical_only = layout_view::scene::build(&layout_view::scene::Inputs {
        title: "log_only",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: None,
        drawn: None,
        declarations: None,
        rows_statements: None,
        circuit: None,
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
        physical_interface: None,
        drawing_bindings: None,
        interface_report: None,
        child_interfaces: None,
        private_subcell: None,
        enclosing_wiring_check: None,
    })
    .expect("logical-only scene builds");
    assert!(layout_view::svg::render(&logical_only, false, 640, 480).is_ok());
    assert!(layout_view::svg::render(&logical_only, true, 640, 480).is_err());
}
