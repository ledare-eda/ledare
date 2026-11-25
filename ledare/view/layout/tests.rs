//! Unit tests for `layout_view`: orthogonal rectangle union, logical
//! placement, scene construction, JSON safety and fragment CSS isolation.

use std::path::Path;

use buffa::{EnumValue, Message, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::{
    Caller, ColumnIndex, Expanded, FrameIndex, Origin, TrackIndex, UnpairedPin, WireIndex,
};
use graph_rust_proto::ledare::routing::{Distance, Graph, Node, Pin, Segment, Via, node, segment};
use lowering_rust_proto::ledare::lowering::{
    Choices, CutKept, Drawn, OrderTaken, Owned, RoomTaken, RoomVia, SideTaken, cut_choice,
    room_taken,
};
use placed_rust_proto::ledare::rows::{Contact, NoCut, Reach, Row, Rows, contact};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Taps, declared_row,
};
use statements_rust_proto::ledare::{Ordered, ordered};

use crate::html;
use crate::scene;
use crate::svg;
use crate::union::{self, Loop};

fn signed_area(ring: &Loop) -> i64 {
    let n = ring.len();
    let mut sum: i64 = 0;
    for i in 0..n {
        let (x0, y0) = ring[i];
        let (x1, y1) = ring[(i + 1) % n];
        sum += x0 * y1 - x1 * y0;
    }
    sum / 2
}

#[test]
fn union_merges_abutting_rectangles_with_zero_interior_seams() {
    // Two horizontal abutting rectangles [0,0,10,5] and [10,0,20,5] merge into
    // one 4-vertex rectangle [0,0,20,5].
    let loops = union::union_rects(&[[0, 0, 10, 5], [10, 0, 20, 5]]);
    assert_eq!(loops.len(), 1);
    assert_eq!(loops[0].len(), 4);
    assert_eq!(signed_area(&loops[0]), 100);

    // Two vertical abutting rectangles merge into one 4-vertex rectangle.
    let vloops = union::union_rects(&[[0, 0, 5, 10], [0, 10, 5, 25]]);
    assert_eq!(vloops.len(), 1);
    assert_eq!(vloops[0].len(), 4);
    assert_eq!(signed_area(&vloops[0]), 125);
}

#[test]
fn union_produces_clean_l_and_t_shapes() {
    // L-shape: 6 vertices, area = 20*10 + 10*10 = 300.
    let l = union::union_rects(&[[0, 0, 20, 10], [0, 10, 10, 20]]);
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].len(), 6);
    assert_eq!(signed_area(&l[0]), 300);

    // T-shape: 8 vertices, area = 30*10 + 10*10 = 400.
    let t = union::union_rects(&[[0, 10, 30, 20], [10, 0, 20, 15]]);
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].len(), 8);
    assert_eq!(signed_area(&t[0]), 400);
}

#[test]
fn union_handles_hole_with_opposite_winding() {
    // Frame around [10,10,20,20]: outer area = 900 (+), hole area = -100 (-).
    let frame = union::union_rects(&[
        [0, 0, 30, 10],
        [0, 20, 30, 30],
        [0, 10, 10, 20],
        [20, 10, 30, 20],
    ]);
    assert_eq!(frame.len(), 2);
    let mut areas: Vec<i64> = frame.iter().map(signed_area).collect();
    areas.sort_unstable();
    assert_eq!(areas, vec![-100, 900]);
}

#[test]
fn union_separates_corner_touching_checkerboard_squares() {
    let loops = union::union_rects(&[[0, 0, 10, 10], [10, 10, 20, 20]]);
    assert_eq!(loops.len(), 2);
    for ring in &loops {
        assert_eq!(ring.len(), 4);
        assert_eq!(signed_area(ring), 100);
    }
}

#[test]
fn union_ignores_empty_and_degenerate_inputs() {
    assert!(union::union_rects(&[]).is_empty());
    assert!(union::union_rects(&[[5, 5, 5, 10], [10, 0, 5, 5]]).is_empty());
}

fn minimal_expanded_and_rows() -> (Expanded, Rows) {
    let mut rows = Rows::default();
    rows.rows.push(Row {
        name: "pair".to_owned(),
        offset: 0,
        envelope: MessageField::some(Rect {
            x0: -1000,
            y0: 0,
            x1: 1000,
            y1: 1200,
            ..Default::default()
        }),
        contacts: vec![
            Contact {
                name: "pair.x.sd.0".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m1".to_owned(),
                    net: "x".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: -500,
                        y0: 200,
                        x1: -300,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                kind: EnumValue::from(contact::Kind::SD),
                up: Some(true),
                ..Default::default()
            },
            Contact {
                name: "pair.out.sd.1".to_owned(),
                shape: MessageField::some(Shape {
                    layer: "m1".to_owned(),
                    net: "out".to_owned(),
                    rect: MessageField::some(Rect {
                        x0: 300,
                        y0: 200,
                        x1: 500,
                        y1: 1000,
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                kind: EnumValue::from(contact::Kind::SD),
                up: Some(true),
                ..Default::default()
            },
        ],
        ..Default::default()
    });
    for c in &rows.rows[0].contacts {
        rows.pins.push(placed_rust_proto::ledare::rows::Pin {
            name: c.name.clone(),
            shape: c.shape.clone(),
            ..Default::default()
        });
    }

    let mut graph = Graph::default();
    graph.nodes.push(Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: "pair.x.sd.0".to_owned(),
            source: "pair.x.sd.0".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.nodes.push(Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: "x@t0".to_owned(),
            bottom: "m1".to_owned(),
            top: "m2".to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    graph.segments.push(Segment {
        name: "esc".to_owned(),
        layer: "m1".to_owned(),
        start: "pair.x.sd.0".to_owned(),
        end: "x@t0".to_owned(),
        direction: EnumValue::from(segment::Direction::UP),
        ..Default::default()
    });

    let expanded = Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![TrackIndex {
                label: "t0".to_owned(),
                wires: vec![WireIndex {
                    name: "t0.x".to_owned(),
                    net: "x".to_owned(),
                    layer: "m2".to_owned(),
                    stops: vec!["x@t0".to_owned()],
                    ..Default::default()
                }],
                ..Default::default()
            }],
            columns: vec![ColumnIndex {
                label: "x".to_owned(),
                net: "x".to_owned(),
                layer: "m3".to_owned(),
                nodes: vec!["x@t0".to_owned()],
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };
    (expanded, rows)
}

#[test]
fn fragment_css_is_strictly_scoped_under_root_id() {
    let (expanded, rows) = minimal_expanded_and_rows();
    let expanded_bytes = expanded.encode_to_vec();
    let rows_bytes = rows.encode_to_vec();
    let id = "rv-test-one";
    let frag = crate::render(
        &crate::RawInputs {
            title: "tiny</script>",
            pdk_name: "demo",
            expanded: Some(&expanded_bytes),
            rows_initial: Some(&rows_bytes),
            ..Default::default()
        },
        Path::new("tiny.stk"),
        true,
        &html::Options {
            id: Some(id.to_owned()),
            height: 520,
        },
    )
    .expect("fragment renders");

    // Must escape `</script>` inside embedded JSON.
    assert!(frag.contains("tiny\\u003c/script>"));
    assert!(!frag.contains("tiny</script>"));

    // Extract `<style>...</style>` and verify every single selector starts with `#rv-test-one`.
    let start = frag.find("<style>").expect("style tag") + "<style>".len();
    let end = frag[start..].find("</style>").expect("closing style") + start;
    let css = &frag[start..end];
    let prefix = format!("#{id}");
    for rule in css.split('}') {
        let rule = rule.trim();
        if rule.is_empty() {
            continue;
        }
        let selector = rule.split('{').next().unwrap().trim();
        assert!(
            selector == prefix
                || selector.starts_with(&format!("{prefix}>"))
                || selector.starts_with(&format!("{prefix}."))
                || selector.starts_with(&format!("{prefix}:")),
            "unscoped CSS selector: {selector}"
        );
    }

    // Mode segmented buttons and sidebar tabs must not let `:hover` override
    // `.active` while the cursor stays over the newly clicked button.
    assert!(css.contains(&format!(
        "#{id}>.bar>.seg>button:hover:not(:disabled):not(.active)"
    )));
    assert!(css.contains(&format!(
        "#{id}>.body>.sidebar>.tabs>button:hover:not(.active)"
    )));
}

#[test]
fn parse_validates_required_and_optional_flags() {
    assert!(crate::parse(std::iter::empty()).is_err());
    let parsed = crate::parse([
        "--expanded=a.binpb".to_owned(),
        "--rows=b.binpb".to_owned(),
        "--output=out.html".to_owned(),
        "--summary=out.txt".to_owned(),
        "--svg=out.svg".to_owned(),
        "--svg-mode=prop".to_owned(),
        "--gds=filled.gds".to_owned(),
        "--fragment".to_owned(),
        "--id=view_1".to_owned(),
        "--height=480".to_owned(),
    ])
    .expect("valid args");
    assert!(parsed.fragment);
    assert!(parsed.svg_proportional);
    assert_eq!(parsed.options.height, 480);
    assert_eq!(parsed.options.id.as_deref(), Some("view_1"));
    assert_eq!(parsed.gds.as_deref(), Some(Path::new("filled.gds")));
    assert_eq!(parsed.summary.as_deref(), Some(Path::new("out.txt")));
    assert_eq!(parsed.svg.as_deref(), Some(Path::new("out.svg")));
}

#[test]
fn full_ir_coverage_summary_svg_and_mask_mode() {
    let (mut expanded, mut rows) = minimal_expanded_and_rows();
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
    let rendered = crate::render_all(
        &crate::RawInputs {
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
        &html::Options {
            id: Some("rv-full".to_owned()),
            height: 600,
        },
    )
    .expect("full render succeeds");

    // Mask GDS embedded alongside scene JSON.
    assert!(rendered.html.contains("\"mask\":{"));
    // Summary includes all Phase 3 coverage sections.
    assert!(rendered.summary.contains("demo_block (demo_pdk)"));
    assert!(rendered.summary.contains("Mask"));
    assert!(rendered.summary.contains("top_to_bottom"));
    assert!(rendered.summary.contains("Unpaired pin: pair.out.sd.1"));
    assert!(rendered.summary.contains("short_esc"));
    assert!(rendered.summary.contains("Guard ring guard"));
    assert!(rendered.summary.contains("Kept 1-cut: x@t0"));
    assert!(rendered.summary.contains("Solver via-cut choices"));
    assert!(rendered.summary.contains("Solver-chosen open orders"));
    assert!(rendered.summary.contains("Solver via-pad sides"));
    assert!(rendered.summary.contains("via :1"));

    // Deterministic pure-Rust SVG in both Logical and Proportional modes.
    let svg_logical = svg::render(&rendered.scene, false, 640, 480).expect("logical svg");
    let svg_prop = svg::render(&rendered.scene, true, 640, 480).expect("proportional svg");
    assert!(svg_logical.starts_with("<svg "));
    assert!(svg_logical.ends_with("</svg>\n"));
    assert!(svg_prop.starts_with("<svg "));
    assert_eq!(
        svg_logical,
        svg::render(&rendered.scene, false, 640, 480).expect("deterministic logical svg")
    );
}

#[test]
fn pure_ir_discovery_and_constraint_headers() {
    // Procedural layout with empty `Expanded.frames`: pure-IR discovery must
    // synthesize vertical columns, horizontal lanes, freedom analysis, margin
    // headers, static via glyphs, and 2-column `held_by`/`left_open` items.
    let (mut expanded, rows) = minimal_expanded_and_rows();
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

    let rendered = crate::render_all(
        &crate::RawInputs {
            title: "proc_demo",
            pdk_name: "demo",
            expanded: Some(&expanded.encode_to_vec()),
            rows_initial: Some(&rows.encode_to_vec()),
            ..Default::default()
        },
        Path::new("proc_demo.stk.star"),
        true,
        &html::Options {
            id: Some("rv-proc".to_owned()),
            height: 540,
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
            .any(|ov| matches!(ov, crate::scene::OverlayKind::RangeBand { .. })),
        "free column has RangeBand constraint overlay"
    );
}

#[test]
fn proportional_mode_uses_exact_placed_poly_diff_runs_and_multicut_vias() {
    use lowering_rust_proto::ledare::lowering::{DrawnPoint, Run};
    use placed_rust_proto::ledare::rows::Owner;

    let (mut expanded, mut rows) = minimal_expanded_and_rows();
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

    let rendered = crate::render_all(
        &crate::RawInputs {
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
        &html::Options {
            id: Some("rv-exact".to_owned()),
            height: 540,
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

#[test]
fn parse_supports_mask_only_and_bare_gds() {
    let bare = crate::parse([
        "--gds=filled.gds".to_owned(),
        "--output=out.html".to_owned(),
    ])
    .expect("bare --gds parses");
    assert!(bare.expanded.is_none());
    assert!(bare.rows.is_none());
    assert!(!bare.mask_only);
    assert_eq!(bare.gds.as_deref(), Some(Path::new("filled.gds")));

    let forced = crate::parse([
        "--mask-only".to_owned(),
        "--gds=filled.gds".to_owned(),
        "--output=out.html".to_owned(),
    ])
    .expect("--mask-only parses");
    assert!(forced.mask_only);

    // Invalid combinations are rejected clearly.
    assert!(crate::parse(["--mask-only".to_owned(), "--output=out.html".to_owned()]).is_err());
    assert!(
        crate::parse([
            "--expanded=a.binpb".to_owned(),
            "--output=out.html".to_owned()
        ])
        .is_err()
    );
}

#[test]
fn mask_only_bare_gds_and_hierarchical_cell_metadata() {
    use cell_rust_proto::ledare::{
        Cell, Geometry, Library, Placement, RowGroup, TransistorRow, cell,
    };
    use circuit_rust_proto::ledare::{
        Connection, Device, Instance, Intent, MatchGroup, Module, Mosfet, Netlist, Package,
        Polarity, Port, SymmetryPair, device, intent, module, port,
    };

    let square_gds = include_bytes!("gds/testdata/square.gds");

    // 1. Bare GDS with zero cell/circuit metadata.
    let bare = crate::render_all(
        &crate::RawInputs {
            title: "square",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("square.gds"),
        true,
        &html::Options {
            id: Some("rv-bare-mask".to_owned()),
            height: 500,
        },
    )
    .expect("bare mask render succeeds");
    assert!(!bare.scene.has_logical);
    assert!(!bare.scene.has_proportional);
    assert!(bare.scene.devices.is_empty());
    assert!(bare.scene.nets.is_empty());
    assert!(bare.html.contains("\"hasLogical\":false"));
    assert!(bare.html.contains("\"initialMode\":\"mask\""));
    assert!(bare.html.contains("\"mask\":{"));
    assert!(bare.summary.contains("Modes: Mask"));

    // 2. Mask-only with `cells.binpb` + `circuit.binpb`, including a MOSFET row
    //    and a 90°-rotated, X-mirrored child cell placement (`X1`).
    let child_geom = Geometry {
        shapes: vec![Shape {
            layer: "m1".to_owned(),
            net: "in_p".to_owned(),
            rect: MessageField::some(Rect {
                x0: 100,
                y0: 200,
                x1: 500,
                y1: 400,
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    };
    let top_geom = Geometry {
        shapes: vec![
            Shape {
                layer: "diff".to_owned(),
                net: "vss".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 0,
                    y0: 0,
                    x1: 200,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "diff".to_owned(),
                net: String::new(),
                rect: MessageField::some(Rect {
                    x0: 200,
                    y0: 0,
                    x1: 400,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "diff".to_owned(),
                net: "out".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 400,
                    y0: 0,
                    x1: 600,
                    y1: 600,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "poly".to_owned(),
                net: "inp".to_owned(),
                rect: MessageField::some(Rect {
                    x0: 200,
                    y0: -100,
                    x1: 400,
                    y1: 700,
                    ..Default::default()
                }),
                ..Default::default()
            },
            Shape {
                layer: "nwell".to_owned(),
                net: "vdd".to_owned(),
                rect: MessageField::some(Rect {
                    x0: -1000,
                    y0: -1000,
                    x1: 5000,
                    y1: 5000,
                    ..Default::default()
                }),
                ..Default::default()
            },
        ],
        transistor_rows: vec![TransistorRow {
            active: MessageField::some(Rect {
                x0: 0,
                y0: 0,
                x1: 600,
                y1: 600,
                ..Default::default()
            }),
            groups: vec![RowGroup {
                device: "M1".to_owned(),
                fingers: 1,
                ..Default::default()
            }],
            ..Default::default()
        }],
        placements: vec![Placement {
            name: "X1".to_owned(),
            cell: "sub".to_owned(),
            x: 2000,
            y: 1000,
            rotation: 90,
            mirror: true,
            ..Default::default()
        }],
        ..Default::default()
    };
    let library = Library {
        top: "top".to_owned(),
        cells: vec![
            Cell {
                name: "sub".to_owned(),
                body: Some(cell::Body::Geometry(Box::new(child_geom))),
                ..Default::default()
            },
            Cell {
                name: "top".to_owned(),
                body: Some(cell::Body::Geometry(Box::new(top_geom))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let circuit = Package {
        top: "top".to_owned(),
        modules: vec![
            Module {
                name: "sub".to_owned(),
                ports: vec![Port {
                    name: "in_p".to_owned(),
                    direction: EnumValue::from(port::Direction::INPUT),
                    role: EnumValue::from(port::Role::SIGNAL),
                    ..Default::default()
                }],
                ..Default::default()
            },
            Module {
                name: "top".to_owned(),
                ports: vec![
                    Port {
                        name: "vdd".to_owned(),
                        role: EnumValue::from(port::Role::SUPPLY),
                        ..Default::default()
                    },
                    Port {
                        name: "vss".to_owned(),
                        role: EnumValue::from(port::Role::GROUND),
                        ..Default::default()
                    },
                    Port {
                        name: "inp".to_owned(),
                        direction: EnumValue::from(port::Direction::INPUT),
                        role: EnumValue::from(port::Role::SIGNAL),
                        edge: EnumValue::from(port::Edge::LEFT),
                        ..Default::default()
                    },
                    Port {
                        name: "out".to_owned(),
                        direction: EnumValue::from(port::Direction::OUTPUT),
                        role: EnumValue::from(port::Role::SIGNAL),
                        edge: EnumValue::from(port::Edge::RIGHT),
                        ..Default::default()
                    },
                ],
                body: Some(module::Body::Netlist(Box::new(Netlist {
                    nets: vec![
                        "inp".to_owned(),
                        "out".to_owned(),
                        "vdd".to_owned(),
                        "vss".to_owned(),
                    ],
                    devices: vec![Device {
                        name: "M1".to_owned(),
                        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
                            d: "out".to_owned(),
                            g: "inp".to_owned(),
                            s: "vss".to_owned(),
                            b: "vss".to_owned(),
                            polarity: EnumValue::from(Polarity::NMOS),
                            finger_width_nm: 600,
                            length_nm: 200,
                            fingers: 1,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    instances: vec![Instance {
                        name: "X1".to_owned(),
                        module: "sub".to_owned(),
                        connections: vec![Connection {
                            port: "in_p".to_owned(),
                            net: "inp".to_owned(),
                            ..Default::default()
                        }],
                        ..Default::default()
                    }],
                    intents: vec![
                        Intent {
                            kind: Some(intent::Kind::Match(Box::new(MatchGroup {
                                members: vec!["M1".to_owned()],
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                        Intent {
                            kind: Some(intent::Kind::Symmetry(Box::new(SymmetryPair {
                                a: "M1".to_owned(),
                                b: "X1".to_owned(),
                                ..Default::default()
                            }))),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let rich = crate::render_all(
        &crate::RawInputs {
            title: "hier_mask",
            pdk_name: "demo",
            gds: Some(square_gds),
            cells: Some(&library.encode_to_vec()),
            circuit: Some(&circuit.encode_to_vec()),
            mask_only: true,
            ..Default::default()
        },
        Path::new("hier_mask.gds"),
        true,
        &html::Options {
            id: Some("rv-rich-mask".to_owned()),
            height: 500,
        },
    )
    .expect("rich mask render succeeds");

    let s = &rich.scene;
    assert!(!s.has_logical);
    assert_eq!(s.devices.len(), 2);
    let m1 = s.devices.iter().find(|d| d.name == "M1").expect("M1");
    assert_eq!(m1.kind, "NMOS");
    assert!(m1.matched);
    assert_eq!(m1.mate, "X1");
    assert_eq!(m1.p_box, [0.0, -100.0, 600.0, 700.0]);

    // Child placement `X1` transforms `(100,200)-(500,400)`:
    // mirror X -> `(100,-400)-(500,-200)`, rot 90 CCW -> `(200,100)-(400,500)`,
    // translate +(2000,1000) -> `(2200,1100)-(2400,1500)`.
    let x1 = s.devices.iter().find(|d| d.name == "X1").expect("X1");
    assert_eq!(x1.kind, "CELL");
    assert_eq!(x1.p_box, [2200.0, 1100.0, 2400.0, 1500.0]);

    // Net `inp` has both top-cell `poly` AND transformed child-cell `m1` polygons.
    let inp_ni = s
        .nets
        .iter()
        .position(|n| n.name == "inp")
        .expect("inp net");
    let m1_li = *s.palette.by_name.get("m1").expect("m1 layer");
    let poly_li = *s.palette.by_name.get("poly").expect("poly layer");
    assert!(
        s.mask_polys
            .iter()
            .any(|p| p.net == Some(inp_ni) && p.layer == poly_li),
        "top-cell poly shape attributed to net inp"
    );
    assert!(
        s.mask_polys
            .iter()
            .any(|p| p.net == Some(inp_ni) && p.layer == m1_li),
        "transformed child-cell m1 shape attributed to parent net inp"
    );

    // Giant `nwell` is excluded from net highlight polygons so `vdd` stays crisp.
    assert!(
        !s.palette.by_name.contains_key("nwell"),
        "nwell excluded from Mask net-highlight polygons"
    );
}

fn html_attributes<'a>(html: &'a str, name: &str) -> Vec<&'a str> {
    let marker = format!(" {name}=\"");
    html.match_indices(&marker)
        .map(|(start, _)| {
            let value = &html[start + marker.len()..];
            &value[..value.find('"').unwrap()]
        })
        .collect()
}

fn css_selectors(fragment: &str) -> Vec<String> {
    let style =
        &fragment[fragment.find("<style>").unwrap() + 7..fragment.find("</style>").unwrap()];
    style
        .split('}')
        .filter(|rule| !rule.trim().is_empty())
        .map(|rule| rule[..rule.find('{').unwrap()].trim().to_owned())
        .collect()
}

#[test]
fn mask_fragment_isolation_page_skeleton_default_ids_and_invalid_lyp() {
    use std::collections::BTreeSet;

    let hierarchy_gds = include_bytes!("gds/testdata/hierarchy.gds");
    let square_gds = include_bytes!("gds/testdata/square.gds");

    // 1. Single Mask-only fragment: self-contained, flat `#id` selectors, safe inline script.
    let frag = crate::render(
        &crate::RawInputs {
            title: "hierarchy.gds",
            gds: Some(hierarchy_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("hierarchy.gds"),
        true,
        &html::Options {
            id: Some("view-a".to_owned()),
            height: 600,
        },
    )
    .expect("mask fragment renders");
    assert!(
        frag.starts_with("<div id=\"view-a\" class=\"layout-view\">"),
        "{frag}"
    );
    assert!(frag.ends_with("</script></div>"));
    let lower = frag.to_ascii_lowercase();
    for tag in ["<html", "<head", "<body", "<!doctype", "<link", " src="] {
        assert!(!lower.contains(tag), "{tag} in fragment");
    }
    assert_eq!(html_attributes(&frag, "id"), ["view-a"]);
    for selector in css_selectors(&frag) {
        for part in selector.split(',') {
            let trimmed = part.trim();
            assert!(
                trimmed == "#view-a"
                    || trimmed.starts_with("#view-a>")
                    || trimmed.starts_with("#view-a.")
                    || trimmed.starts_with("#view-a:"),
                "{selector}"
            );
        }
    }
    assert!(frag.contains("direction:ltr"));
    assert!(frag.contains("overscroll-behavior:auto"));
    assert!(frag.contains("input:focus-visible+.swatch{outline:"));
    assert!(frag.contains("height:600px"));
    assert!(!html::SCRIPT.to_ascii_lowercase().contains("</script"));
    assert!(!html::SCRIPT.contains("<!--"));
    let composed = gds_view::html::compose_script(html::SCRIPT);
    assert_eq!(frag.matches(&composed).count(), 1);

    // 2. Full page wraps the fragment identically without extra `<style>`.
    let sq_opts = html::Options {
        id: Some("gds-view-square".to_owned()),
        height: 600,
    };
    let sq_frag = crate::render(
        &crate::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("dir/square.gds"),
        true,
        &sq_opts,
    )
    .expect("square fragment");
    let sq_page = crate::render(
        &crate::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            ..Default::default()
        },
        Path::new("dir/square.gds"),
        false,
        &sq_opts,
    )
    .expect("square page");
    assert!(sq_page.starts_with("<!DOCTYPE html><html lang=\"en\">"));
    assert!(sq_page.contains("<title>square.gds</title>"));
    assert_eq!(sq_page.matches(&sq_frag).count(), 1);
    assert!(sq_page.ends_with("</body></html>"));
    assert_eq!(sq_page.matches("<style>").count(), 1);

    // 3. Default IDs distinguish same file at two heights and two files of one name,
    //    while identical inputs produce the exact same ID.
    let default_frag = |bytes: &[u8], path: &str, height: u32| {
        crate::render(
            &crate::RawInputs {
                title: path,
                gds: Some(bytes),
                mask_only: true,
                ..Default::default()
            },
            Path::new(path),
            true,
            &html::Options { id: None, height },
        )
        .expect("default id fragment")
    };
    let tall = default_frag(square_gds, "square.gds", 300);
    let short = default_frag(square_gds, "square.gds", 200);
    let before = default_frag(square_gds, "before/cell.gds", 300);
    let after = default_frag(hierarchy_gds, "after/cell.gds", 300);
    let combined = html::page(
        "all",
        &[&tall, &short, &before, &after]
            .map(String::as_str)
            .concat(),
    );
    let ids = html_attributes(&combined, "id");
    assert_eq!(ids.len(), 4);
    assert_eq!(ids.iter().collect::<BTreeSet<_>>().len(), 4, "{ids:?}");
    for (fragment, height) in [(&tall, 300), (&short, 200), (&before, 300), (&after, 300)] {
        let id = html_attributes(fragment, "id")[0];
        assert!(id.starts_with("gds-view-"), "{id}");
        assert!(fragment.contains(&format!("height:{height}px")), "{id}");
    }
    assert_eq!(
        html_attributes(&default_frag(square_gds, "square.gds", 300), "id"),
        html_attributes(&tall, "id")
    );

    // 4. Invalid `.lyp` XML is refused with a clear `layer properties:` error.
    let err = crate::render(
        &crate::RawInputs {
            title: "square.gds",
            gds: Some(square_gds),
            mask_only: true,
            layer_properties: Some("<svg/>"),
            ..Default::default()
        },
        Path::new("square.gds"),
        false,
        &sq_opts,
    )
    .unwrap_err();
    assert!(err.starts_with("layer properties: "), "{err}");
}

#[test]
fn passive_rows_attribute_each_device_individually() {
    use circuit_rust_proto::ledare::{
        Device, Module, Package, PdkCapacitor, PdkResistor, device, module,
    };
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Capacitors, Declarations, DeclaredFrame, DeclaredRow, Resistors, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_high_po".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            body: "vss".to_owned(),
            width_nm: 350,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let cap_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: 2000,
            length_nm: 2000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "passives".to_owned(),
        modules: vec![Module {
            name: "passives".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec![
                        "vin".to_owned(),
                        "mid1".to_owned(),
                        "mid2".to_owned(),
                        "vss".to_owned(),
                        "top".to_owned(),
                        "b0".to_owned(),
                        "b1".to_owned(),
                    ],
                    devices: vec![
                        res_dev("R0", "vin", "mid1"),
                        res_dev("R1", "mid1", "mid2"),
                        res_dev("R2", "mid2", "vss"),
                        cap_dev("C0", "top", "b0"),
                        cap_dev("C1", "top", "b1"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![
                DeclaredRow {
                    row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                        name: MessageField::some(Value {
                            value: Some(value::Value::Str("chain".to_owned())),
                            ..Default::default()
                        }),
                        left: vec!["R0".to_owned(), "R1".to_owned(), "R2".to_owned()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                DeclaredRow {
                    row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                        name: MessageField::some(Value {
                            value: Some(value::Value::Str("caps".to_owned())),
                            ..Default::default()
                        }),
                        names: vec!["C0".to_owned(), "C1".to_owned()],
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let mut shapes = Vec::new();
    let mut owners = Vec::new();
    let mut push_owned = |row: &str, s: Shape| {
        let idx = shapes.len() as i32;
        shapes.push(s);
        owners.push(Owner {
            shape: idx,
            row: row.to_owned(),
            ..Default::default()
        });
    };
    let mut res_contacts = Vec::new();
    for (k, (name, a, b)) in [
        ("R0", "vin", "mid1"),
        ("R1", "mid1", "mid2"),
        ("R2", "mid2", "vss"),
    ]
    .into_iter()
    .enumerate()
    {
        let x0 = (k as i64) * 1000;
        let x1 = x0 + 400;
        push_owned("chain", shape("resistor", "", x0, 0, x1, 2000));
        push_owned("chain", shape("poly", a, x0, 2000, x1, 2500));
        push_owned("chain", shape("poly", b, x0, -500, x1, 0));
        res_contacts.push(Contact {
            name: format!("chain.{name}.a"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m1", a, x0 + 50, 2100, x1 - 50, 2400)),
            ..Default::default()
        });
        res_contacts.push(Contact {
            name: format!("chain.{name}.b"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m1", b, x0 + 50, -400, x1 - 50, -100)),
            ..Default::default()
        });
    }

    let mut cap_contacts = Vec::new();
    for (k, (name, b)) in [("C0", "b0"), ("C1", "b1")].into_iter().enumerate() {
        let x0 = (k as i64) * 3000;
        let x1 = x0 + 2000;
        push_owned("caps", shape("m3", b, x0 - 100, 4900, x1 + 100, 7100));
        push_owned("caps", shape("capm", "top", x0, 5000, x1, 7000));
        cap_contacts.push(Contact {
            name: format!("caps.{name}.a"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m4", "top", x0 + 200, 5200, x1 - 200, 6800)),
            ..Default::default()
        });
        cap_contacts.push(Contact {
            name: format!("caps.{name}.b"),
            kind: EnumValue::from(contact::Kind::TERMINAL),
            shape: MessageField::some(shape("m3", b, x0 + 800, 4600, x0 + 1200, 4900)),
            ..Default::default()
        });
    }

    let rows = Rows {
        rows: vec![
            Row {
                name: "chain".to_owned(),
                envelope: MessageField::some(Rect {
                    x0: 0,
                    y0: -500,
                    x1: 2400,
                    y1: 2500,
                    ..Default::default()
                }),
                contacts: res_contacts,
                ..Default::default()
            },
            Row {
                name: "caps".to_owned(),
                envelope: MessageField::some(Rect {
                    x0: -100,
                    y0: 4600,
                    x1: 5100,
                    y1: 7100,
                    ..Default::default()
                }),
                contacts: cap_contacts,
                ..Default::default()
            },
        ],
        shapes,
        owners,
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };

    let built = scene::build(&scene::Inputs {
        title: "passives",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: None,
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("scene builds");

    for (name, expected_x0, expected_x1) in [
        ("R0", 0.0, 400.0),
        ("R1", 1000.0, 1400.0),
        ("R2", 2000.0, 2400.0),
        ("C0", -100.0, 2100.0),
        ("C1", 2900.0, 5100.0),
    ] {
        let (di, dev) = built
            .devices
            .iter()
            .enumerate()
            .find(|(_, d)| d.name == name)
            .unwrap_or_else(|| panic!("missing device {name}"));
        assert!(
            dev.l_box[2] > dev.l_box[0] && dev.l_box[3] > dev.l_box[1],
            "{name} has non-zero logical bounds: {:?}",
            dev.l_box
        );
        assert_eq!(dev.p_box[0], expected_x0, "{name} p_box x0");
        assert_eq!(dev.p_box[2], expected_x1, "{name} p_box x1");
        assert!(
            built.l_polys.iter().any(|p| p.device == Some(di)),
            "{name} has logical selection polygons"
        );
        assert!(
            built.p_polys.iter().any(|p| p.device == Some(di)),
            "{name} has proportional selection polygons"
        );
        assert!(
            built
                .labels
                .iter()
                .any(|l| l.kind == "device" && l.device == Some(di)),
            "{name} has its own device label"
        );
    }
}

#[test]
fn mask_only_passives_disambiguate_shared_nets_and_omit_ambiguous() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{
        Device, Module, Package, PdkCapacitor, PdkResistor, device, module,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let cap_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            width_nm: 1000,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let res_dev = |name: &str, a: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_po".to_owned(),
            a: a.to_owned(),
            b: b.to_owned(),
            body: "vss".to_owned(),
            width_nm: 350,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "mix".to_owned(),
        modules: vec![Module {
            name: "mix".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices: vec![
                        // Two distinct capacitors sharing `top`, distinguished by `b0` vs `b1`.
                        cap_dev("C0", "top", "b0"),
                        cap_dev("C1", "top", "b1"),
                        // Two parallel capacitors sharing BOTH `ptop` and `pbot` (ambiguous).
                        cap_dev("CP0", "ptop", "pbot"),
                        cap_dev("CP1", "ptop", "pbot"),
                        // Two ladder resistors sharing `mid` (`R0`: vin-mid, `R1`: mid-vss).
                        res_dev("R0", "vin", "mid"),
                        res_dev("R1", "mid", "vss"),
                        // Two parallel resistors sharing BOTH `ra` and `rb` (ambiguous).
                        res_dev("RP0", "ra", "rb"),
                        res_dev("RP1", "ra", "rb"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let cells = Library {
        top: "mix".to_owned(),
        cells: vec![Cell {
            name: "mix".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // C0 plate & bottom metal
                    shape("m3", "b0", 0, 0, 1200, 1200),
                    shape("capm", "top", 100, 100, 1100, 1100),
                    // C1 plate & bottom metal
                    shape("m3", "b1", 2000, 0, 3200, 1200),
                    shape("capm", "top", 2100, 100, 3100, 1100),
                    // Ambiguous CP0/CP1 plates
                    shape("m3", "pbot", 4000, 0, 5200, 1200),
                    shape("capm", "ptop", 4100, 100, 5100, 1100),
                    shape("m3", "pbot", 6000, 0, 7200, 1200),
                    shape("capm", "ptop", 6100, 100, 7100, 1100),
                    // R0 body + heads
                    shape("resistor", "", 0, 3000, 400, 4000),
                    shape("poly", "vin", 0, 4000, 400, 4500),
                    shape("poly", "mid", 0, 2500, 400, 3000),
                    // R1 body + heads
                    shape("resistor", "", 1000, 3000, 1400, 4000),
                    shape("poly", "mid", 1000, 4000, 1400, 4500),
                    shape("poly", "vss", 1000, 2500, 1400, 3000),
                    // Ambiguous RP0/RP1 bodies + heads
                    shape("resistor", "", 3000, 3000, 3400, 4000),
                    shape("poly", "ra", 3000, 4000, 3400, 4500),
                    shape("poly", "rb", 3000, 2500, 3400, 3000),
                    shape("resistor", "", 4000, 3000, 4400, 4000),
                    shape("poly", "ra", 4000, 4000, 4400, 4500),
                    shape("poly", "rb", 4000, 2500, 4400, 3000),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let built = scene::build_mask_scene(&scene::MaskInputs {
        title: "mix",
        pdk_name: "demo",
        gds_extent_nm: [0.0, 0.0, 8000.0, 5000.0],
        circuit: Some(&circuit),
        cells: Some(&cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("mask scene builds");

    let dev_box = |name: &str| {
        built
            .devices
            .iter()
            .find(|d| d.name == name)
            .expect(name)
            .p_box
    };
    let dev_idx = |name: &str| {
        built
            .devices
            .iter()
            .position(|d| d.name == name)
            .expect(name)
    };

    assert_eq!(dev_box("C0"), [0.0, 0.0, 1200.0, 1200.0]);
    assert_eq!(dev_box("C1"), [2000.0, 0.0, 3200.0, 1200.0]);
    assert_eq!(dev_box("R0"), [0.0, 2500.0, 400.0, 4500.0]);
    assert_eq!(dev_box("R1"), [1000.0, 2500.0, 1400.0, 4500.0]);

    for ambig in ["CP0", "CP1", "RP0", "RP1"] {
        let di = dev_idx(ambig);
        assert_eq!(
            dev_box(ambig),
            [0.0; 4],
            "{ambig} must leave bounds empty when ownership is ambiguous"
        );
        assert!(
            !built.mask_polys.iter().any(|p| p.device == Some(di)),
            "{ambig} must have no mask_polys when ownership is ambiguous"
        );
    }
}

#[test]
fn no_end_pads_respects_at_and_layers_and_excludes_kept_end_rooms() {
    use cell_rust_proto::ledare::RelaxationStatement;
    use lowering_rust_proto::ledare::lowering::{Drawn, Owned};
    use statements_rust_proto::ledare::{Statement, statement};

    let (mut expanded, rows) = minimal_expanded_and_rows();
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

    let built = scene::build(&scene::Inputs {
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

    let rendered = crate::render_all(
        &crate::RawInputs {
            title: "wildcard",
            gds: Some(square_gds),
            mask_only: true,
            layer_properties: Some(wildcard_lyp),
            ..Default::default()
        },
        Path::new("square.gds"),
        true,
        &html::Options {
            id: Some("wc-test".to_owned()),
            height: 400,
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
    assert!(svg::render(&rendered.scene, false, 640, 480).is_err());
    assert!(svg::render(&rendered.scene, true, 640, 480).is_err());

    // SVG export must also reject proportional mode on a logical-only scene.
    let (expanded, rows) = minimal_expanded_and_rows();
    let logical_only = scene::build(&scene::Inputs {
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
    })
    .expect("logical-only scene builds");
    assert!(svg::render(&logical_only, false, 640, 480).is_ok());
    assert!(svg::render(&logical_only, true, 640, 480).is_err());
}

#[test]
fn full_view_without_lowered_rows_uses_finished_cell_coordinates_for_mask() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkCapacitor, device, module};
    use lowering_rust_proto::ledare::lowering::Drawn;
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Capacitors, Declarations, DeclaredFrame, DeclaredRow, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };

    let circuit = Package {
        top: "cdac_like".to_owned(),
        modules: vec![Module {
            name: "cdac_like".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec!["top".to_owned(), "b0".to_owned()],
                    devices: vec![Device {
                        name: "C0".to_owned(),
                        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
                            cell: "cap_mim_2f0fF".to_owned(),
                            a: "top".to_owned(),
                            b: "b0".to_owned(),
                            width_nm: 5000,
                            length_nm: 5000,
                            multiplier: 1,
                            ..Default::default()
                        }))),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Capacitors(Box::new(Capacitors {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("bank".to_owned())),
                        ..Default::default()
                    }),
                    names: vec!["C0".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    // Pre-lowering `rows_initial` places C0 at y = 29_390..34_390.
    let rows_initial = Rows {
        rows: vec![Row {
            name: "bank".to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0: 29_000,
                x1: 6000,
                y1: 35_000,
                ..Default::default()
            }),
            contacts: vec![Contact {
                name: "bank.C0.a".to_owned(),
                kind: EnumValue::from(contact::Kind::TERMINAL),
                shape: MessageField::some(shape("m5", "top", 500, 29_500, 4500, 34_200)),
                ..Default::default()
            }],
            ..Default::default()
        }],
        shapes: vec![
            shape("m4", "b0", 0, 29_000, 6000, 35_000),
            shape("capm", "top", 500, 29_390, 5500, 34_390),
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "bank".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "bank".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    // Finished `cells` places C0 at lowered y = 36_570..41_570.
    let cells = Library {
        top: "cdac_like".to_owned(),
        cells: vec![Cell {
            name: "cdac_like".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    shape("m4", "b0", 0, 36_100, 6000, 42_000),
                    shape("capm", "top", 500, 36_570, 5500, 41_570),
                    shape("m5", "top", 700, 36_800, 5300, 41_300),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };
    let drawn = Drawn::default();

    let built = scene::build(&scene::Inputs {
        title: "cdac_like",
        pdk_name: "gf180mcuD",
        expanded: &expanded,
        rows_initial: &rows_initial,
        rows_lowered: None,
        drawn: Some(&drawn),
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("scene builds");

    let c0_idx = built
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    let cap_layer = built
        .palette
        .by_name
        .get("capm")
        .copied()
        .expect("capm layer");
    let c0_cap_polys: Vec<_> = built
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c0_idx) && p.layer == cap_layer)
        .collect();
    assert_eq!(c0_cap_polys.len(), 1);
    let ys: Vec<f64> = c0_cap_polys[0]
        .loops
        .iter()
        .flat_map(|ring| ring.iter().map(|&(_, y)| y))
        .collect();
    let min_y = ys.iter().copied().fold(f64::INFINITY, f64::min);
    let max_y = ys.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    assert_eq!(min_y, 36_570.0, "Mask must use finished cell y0");
    assert_eq!(max_y, 41_570.0, "Mask must use finished cell y1");
}

#[test]
fn resistor_fallback_skips_bodies_claimed_by_row_placement() {
    use cell_rust_proto::ledare::{Cell, Geometry, Library, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkResistor, device, module};
    use placed_rust_proto::ledare::rows::{Contact, Owner, Row, Rows, contact};
    use placement_rust_proto::ledare::rows::{
        Declarations, DeclaredFrame, DeclaredRow, Resistors, Value, declared_row, value,
    };

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let res_dev = |name: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkResistor(Box::new(PdkResistor {
            cell: "res_po".to_owned(),
            a: "ra".to_owned(),
            b: "rb".to_owned(),
            body: "vss".to_owned(),
            width_nm: 400,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "par_res".to_owned(),
        modules: vec![Module {
            name: "par_res".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    nets: vec!["ra".to_owned(), "rb".to_owned(), "vss".to_owned()],
                    devices: vec![res_dev("RP0"), res_dev("RP1")],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    // Only RP0 is placed via a Resistors row; RP1 is placed outside the row.
    let declarations = Declarations {
        frames: vec![DeclaredFrame {
            name: String::new(),
            rows: vec![DeclaredRow {
                row: Some(declared_row::Row::Resistors(Box::new(Resistors {
                    name: MessageField::some(Value {
                        value: Some(value::Value::Str("r_row".to_owned())),
                        ..Default::default()
                    }),
                    left: vec!["RP0".to_owned()],
                    ..Default::default()
                }))),
                ..Default::default()
            }],
            ..Default::default()
        }],
        ..Default::default()
    };

    let rows = Rows {
        rows: vec![Row {
            name: "r_row".to_owned(),
            envelope: MessageField::some(Rect {
                x0: 0,
                y0: -500,
                x1: 400,
                y1: 1500,
                ..Default::default()
            }),
            contacts: vec![
                Contact {
                    name: "r_row.RP0.a".to_owned(),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    shape: MessageField::some(shape("m1", "ra", 50, 1100, 350, 1400)),
                    ..Default::default()
                },
                Contact {
                    name: "r_row.RP0.b".to_owned(),
                    kind: EnumValue::from(contact::Kind::TERMINAL),
                    shape: MessageField::some(shape("m1", "rb", 50, -400, 350, -100)),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        shapes: vec![
            shape("resistor", "", 0, 0, 400, 1000),
            shape("poly", "ra", 0, 1000, 400, 1500),
            shape("poly", "rb", 0, -500, 400, 0),
        ],
        owners: vec![
            Owner {
                shape: 0,
                row: "r_row".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 1,
                row: "r_row".to_owned(),
                ..Default::default()
            },
            Owner {
                shape: 2,
                row: "r_row".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let cells = Library {
        top: "par_res".to_owned(),
        cells: vec![Cell {
            name: "par_res".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // RP0 body + heads (claimed by row placement)
                    shape("resistor", "", 0, 0, 400, 1000),
                    shape("poly", "ra", 0, 1000, 400, 1500),
                    shape("poly", "rb", 0, -500, 400, 0),
                    // RP1 body + heads (unclaimed; fallback must take ONLY x = 1000..1400)
                    shape("resistor", "", 1000, 0, 1400, 1000),
                    shape("poly", "ra", 1000, 1000, 1400, 1500),
                    shape("poly", "rb", 1000, -500, 1400, 0),
                ],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(Graph::default()),
        ..Default::default()
    };

    let built = scene::build(&scene::Inputs {
        title: "par_res",
        pdk_name: "demo",
        expanded: &expanded,
        rows_initial: &rows,
        rows_lowered: Some(&rows),
        drawn: None,
        declarations: Some(&declarations),
        rows_statements: None,
        circuit: Some(&circuit),
        cells: Some(&cells),
        source_name: "",
        source_text: None,
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("scene builds");

    let x_bounds_for = |name: &str| {
        let di = built
            .devices
            .iter()
            .position(|d| d.name == name)
            .expect(name);
        let xs: Vec<f64> = built
            .mask_polys
            .iter()
            .filter(|p| p.device == Some(di))
            .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
            .collect();
        assert!(!xs.is_empty(), "{name} missing mask_polys");
        (
            xs.iter().copied().fold(f64::INFINITY, f64::min),
            xs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        )
    };
    assert_eq!(x_bounds_for("RP0"), (0.0, 400.0));
    assert_eq!(x_bounds_for("RP1"), (1000.0, 1400.0));
}

#[test]
fn mask_only_capacitor_filters_bottom_plate_layer_and_includes_turned_bottom_plate() {
    use std::collections::{BTreeMap, BTreeSet};

    use cell_rust_proto::ledare::{Cell, Geometry, Library, TurnedDevice, cell};
    use circuit_rust_proto::ledare::{Device, Module, Package, PdkCapacitor, device, module};
    use gds_view::PdkLayers;

    let shape = |layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64| Shape {
        layer: layer.to_owned(),
        net: net.to_owned(),
        rect: MessageField::some(Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let cap_dev = |name: &str, b: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::PdkCapacitor(Box::new(PdkCapacitor {
            cell: "cap_mim_2f0fF".to_owned(),
            a: "top".to_owned(),
            b: b.to_owned(),
            width_nm: 1000,
            length_nm: 1000,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    };

    let circuit = Package {
        top: "gf_caps".to_owned(),
        modules: vec![Module {
            name: "gf_caps".to_owned(),
            body: Some(module::Body::Netlist(Box::new(
                circuit_rust_proto::ledare::Netlist {
                    devices: vec![
                        cap_dev("C0", "b0"),
                        cap_dev("C1", "b1"),
                        cap_dev("C_turn", "bt"),
                    ],
                    ..Default::default()
                },
            ))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let cells = Library {
        top: "gf_caps".to_owned(),
        cells: vec![Cell {
            name: "gf_caps".to_owned(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes: vec![
                    // Unrelated wide M2 conductor carrying `b1` running under C0
                    // plus an overlapping M3 wire carrying `top` (that does NOT
                    // cover C0's `capm_via` cuts).
                    shape("m2", "b1", -200, -200, 1600, 1600),
                    shape("m3", "top", 100, 100, 300, 1100),
                    // C0: real M4 bottom plate (`b0`) + capm (`top`) + capm_via + M5 landing (`top`)
                    shape("m4", "b0", 0, 0, 1200, 1200),
                    shape("capm", "top", 100, 100, 1100, 1100),
                    shape("capm_via", "top", 450, 450, 750, 750),
                    shape("m5", "top", 400, 400, 800, 800),
                    // C1: M4 bottom plate (`b1`) + capm (`top`) + capm_via + M5 landing (`top`)
                    shape("m4", "b1", 3000, 0, 4200, 1200),
                    shape("capm", "top", 3100, 100, 4100, 1100),
                    shape("capm_via", "top", 3450, 450, 3750, 750),
                    shape("m5", "top", 3400, 400, 3800, 800),
                    // C_turn: recorded in `Geometry.turned`; must get BOTH capm AND M4!
                    shape("m4", "bt", 6000, 0, 7200, 1200),
                    shape("capm", "top", 6100, 100, 7100, 1100),
                    shape("capm_via", "top", 6450, 450, 6750, 750),
                    shape("m5", "top", 6400, 400, 6800, 800),
                ],
                turned: vec![TurnedDevice {
                    device: "C_turn".to_owned(),
                    rotation: 90,
                    plates: vec![Rect {
                        x0: 6100,
                        y0: 100,
                        x1: 7100,
                        y1: 1100,
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };

    let gf_pdk = PdkLayers {
        cap_bottom_by_cell: BTreeMap::from([("cap_mim_2f0fF".to_owned(), "m4".to_owned())]),
        cap_bottom_by_plate: BTreeMap::from([(
            "capm".to_owned(),
            BTreeSet::from(["m4".to_owned()]),
        )]),
        ..Default::default()
    };

    for pdk_opt in [Some(&gf_pdk), None] {
        let built = scene::build_mask_scene(&scene::MaskInputs {
            title: "gf_caps",
            pdk_name: "gf180mcuD",
            gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
            circuit: Some(&circuit),
            cells: Some(&cells),
            pdk_layers: pdk_opt,
            layer_properties: None,
        })
        .expect("mask scene builds");

        let layers_for = |name: &str| -> BTreeSet<String> {
            let di = built
                .devices
                .iter()
                .position(|d| d.name == name)
                .expect(name);
            built
                .mask_polys
                .iter()
                .filter(|p| p.device == Some(di))
                .map(|p| built.palette.look.layers[p.layer].name.clone())
                .collect()
        };

        assert_eq!(
            layers_for("C0"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
            "C0 must match M4 bottom plate despite enclosing M2 and overlapping M3 (pdk={})",
            pdk_opt.is_some()
        );
        assert_eq!(
            layers_for("C1"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
        );
        assert_eq!(
            layers_for("C_turn"),
            BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
            "Turned capacitor unit must include its M4 bottom plate too"
        );
    }

    // Without a PDK descriptor, when an M3 `top` conductor ALSO covers C0's
    // `capm_via` cuts (making M2/M3 and M4/M5 genuinely ambiguous), C0 must
    // remain unresolved rather than being reassigned to C1 OR to a separate
    // shorted capacitor whose terminals are both `top`. With the PDK
    // descriptor, C0 still resolves cleanly to M4 (`b0`).
    let mut ambig_circuit = circuit.clone();
    if let Some(module::Body::Netlist(nl)) = &mut ambig_circuit.modules[0].body {
        nl.devices.push(cap_dev("C_short", "top"));
    }
    let mut ambig_cells = cells;
    if let Some(cell::Body::Geometry(geom)) = &mut ambig_cells.cells[0].body {
        geom.shapes.push(shape("m3", "top", 350, 350, 850, 850));
    }
    let no_pdk_ambig = scene::build_mask_scene(&scene::MaskInputs {
        title: "gf_caps_ambig",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
        circuit: Some(&ambig_circuit),
        cells: Some(&ambig_cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("ambiguous no-pdk mask scene builds");
    let c0_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    let c1_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C1")
        .expect("C1");
    let c_short_di = no_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C_short")
        .expect("C_short");
    assert!(
        !no_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c0_di)),
        "ambiguous no-PDK C0 must stay unresolved"
    );
    assert!(
        !no_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c_short_di)),
        "ambiguous no-PDK C0 plate must NEVER fall back to shorted C_short(top, top)"
    );
    let c1_xs: Vec<f64> = no_pdk_ambig
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c1_di))
        .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
        .collect();
    assert!(
        c1_xs.iter().all(|&x| x >= 3000.0),
        "C0 plate must NEVER be reassigned to C1: {c1_xs:?}"
    );

    let with_pdk_ambig = scene::build_mask_scene(&scene::MaskInputs {
        title: "gf_caps_ambig",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 7500.0, 1600.0],
        circuit: Some(&circuit),
        cells: Some(&ambig_cells),
        pdk_layers: Some(&gf_pdk),
        layer_properties: None,
    })
    .expect("with-pdk mask scene builds");
    let c0_with_pdk = with_pdk_ambig
        .devices
        .iter()
        .position(|d| d.name == "C0")
        .expect("C0");
    assert!(
        with_pdk_ambig
            .mask_polys
            .iter()
            .any(|p| p.device == Some(c0_with_pdk)),
        "with PDK descriptor, C0 still resolves cleanly"
    );

    // Without a PDK descriptor, a shorted capacitor `C_short(top, top)` on M4
    // with an M5 landing over its `capm_via` and an unrelated enclosing M2
    // wire on `b1` underneath must match `C_short` (including its M4 bottom
    // plate) and NEVER be reassigned to `C1(top, b1)`.
    let mut short_cells = ambig_cells;
    if let Some(cell::Body::Geometry(geom)) = &mut short_cells.cells[0].body {
        geom.shapes.extend([
            shape("m2", "b1", 8800, -200, 10_600, 1600),
            shape("m4", "top", 9000, 0, 10_200, 1200),
            shape("capm", "top", 9100, 100, 10_100, 1100),
            shape("capm_via", "top", 9450, 450, 9750, 750),
            shape("m5", "top", 9400, 400, 9800, 800),
        ]);
    }
    let no_pdk_short = scene::build_mask_scene(&scene::MaskInputs {
        title: "gf_caps_short",
        pdk_name: "gf180mcuD",
        gds_extent_nm: [-200.0, -200.0, 11_000.0, 1600.0],
        circuit: Some(&ambig_circuit),
        cells: Some(&short_cells),
        pdk_layers: None,
        layer_properties: None,
    })
    .expect("shorted no-pdk mask scene builds");
    let c1_s = no_pdk_short
        .devices
        .iter()
        .position(|d| d.name == "C1")
        .expect("C1");
    let c_short_s = no_pdk_short
        .devices
        .iter()
        .position(|d| d.name == "C_short")
        .expect("C_short");
    let c1_s_xs: Vec<f64> = no_pdk_short
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c1_s))
        .flat_map(|p| p.loops.iter().flat_map(|r| r.iter().map(|&(x, _)| x)))
        .collect();
    assert!(
        !c1_s_xs.is_empty(),
        "C1 must still own its own mask geometry in the shorted fixture"
    );
    assert!(
        c1_s_xs.iter().all(|&x| (3000.0..=4200.0).contains(&x)),
        "C_short plate must NEVER be assigned to C1: {c1_s_xs:?}"
    );
    let c_short_layers: BTreeSet<String> = no_pdk_short
        .mask_polys
        .iter()
        .filter(|p| p.device == Some(c_short_s))
        .map(|p| no_pdk_short.palette.look.layers[p.layer].name.clone())
        .collect();
    assert_eq!(
        c_short_layers,
        BTreeSet::from(["capm".to_owned(), "m4".to_owned()]),
        "C_short(top, top) resolves cleanly to its capm + M4 bottom plate"
    );
}
