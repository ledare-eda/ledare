// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::{EnumValue, MessageField};
use cell_rust_proto::ledare::{Rect, Shape};
use expansion_rust_proto::ledare::stick::{Expanded, FrameIndex, TrackIndex, WireIndex};
use graph_rust_proto::ledare::routing::{Graph, Node, Pin, Segment, Via, node, segment};
use placed_rust_proto::ledare::rows::{Contact, Frame, Row, Rows, contact};
use placement_rust_proto::ledare::rows::{
    Declarations, DeclaredFrame, DeclaredRow, Instances, Value, declared_row, value,
};

use super::PiecewiseMonotoneMap;
use crate::logical::{
    ChildFeatureInput, ChildPlacementInput, PromisedAxisCoincidence, place_with_children,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn pin_contact(name: &str, device: &str, terminal: &str, net: &str, r: [i64; 4]) -> Contact {
    Contact {
        name: name.to_owned(),
        kind: EnumValue::from(contact::Kind::TERMINAL),
        device: device.to_owned(),
        terminal: terminal.to_owned(),
        shape: MessageField::some(Shape {
            layer: "m3".to_owned(),
            net: net.to_owned(),
            rect: MessageField::some(rect(r[0], r[1], r[2], r[3])),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn pin_node(name: &str, source: &str) -> Node {
    Node {
        kind: Some(node::Kind::Pin(Box::new(Pin {
            name: name.to_owned(),
            source: source.to_owned(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn via_at_node(name: &str, at: &str) -> Node {
    Node {
        kind: Some(node::Kind::Via(Box::new(Via {
            name: name.to_owned(),
            bottom: "m3".to_owned(),
            top: "m4".to_owned(),
            at: Some(at.to_owned()),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn h_seg(name: &str, start: &str, end: &str) -> Segment {
    Segment {
        name: name.to_owned(),
        start: start.to_owned(),
        end: end.to_owned(),
        layer: "m4".to_owned(),
        direction: EnumValue::from(segment::Direction::RIGHT),
        ..Default::default()
    }
}

fn v_seg(name: &str, start: &str, end: &str) -> Segment {
    Segment {
        name: name.to_owned(),
        start: start.to_owned(),
        end: end.to_owned(),
        layer: "m3".to_owned(),
        direction: EnumValue::from(segment::Direction::UP),
        ..Default::default()
    }
}

fn instances_decl(frame_rows: &[(&str, &[&str])]) -> Declarations {
    Declarations {
        frames: frame_rows
            .iter()
            .map(|(fname, rnames)| DeclaredFrame {
                name: (*fname).to_owned(),
                rows: rnames
                    .iter()
                    .map(|rn| DeclaredRow {
                        row: Some(declared_row::Row::Instances(Box::new(Instances {
                            name: MessageField::some(Value {
                                value: Some(value::Value::Str((*rn).to_owned())),
                                ..Default::default()
                            }),
                            ..Default::default()
                        }))),
                        ..Default::default()
                    })
                    .collect(),
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

#[allow(clippy::too_many_arguments)]
fn site_feature(
    port: &str,
    rect_nm: [i64; 4],
    attached_contacts: &[&str],
    on_bottom: bool,
    on_top: bool,
    spans_x: bool,
    spans_y: bool,
) -> ChildFeatureInput {
    ChildFeatureInput {
        id: format!("site:{port}:"),
        port: port.to_owned(),
        site_key: String::new(),
        landmark: String::new(),
        rect_nm,
        landmark_qnm: None,
        is_vertical_landmark: false,
        is_horizontal_landmark: false,
        attached_contacts: attached_contacts.iter().map(|s| (*s).to_owned()).collect(),
        on_left: spans_x,
        on_right: spans_x,
        on_bottom,
        on_top,
        spans_x,
        spans_y,
    }
}

fn h_landmark(name: &str, outline: [i64; 4], y_nm: i64) -> ChildFeatureInput {
    ChildFeatureInput {
        id: format!("lm:{name}"),
        port: String::new(),
        site_key: String::new(),
        landmark: name.to_owned(),
        rect_nm: [outline[0], y_nm, outline[2], y_nm],
        landmark_qnm: Some(y_nm * 4),
        is_vertical_landmark: false,
        is_horizontal_landmark: true,
        attached_contacts: Vec::new(),
        on_left: false,
        on_right: false,
        on_bottom: false,
        on_top: false,
        spans_x: true,
        spans_y: false,
    }
}

fn v_landmark(name: &str, outline: [i64; 4], x_nm: i64) -> ChildFeatureInput {
    ChildFeatureInput {
        id: format!("lm:{name}"),
        port: String::new(),
        site_key: String::new(),
        landmark: name.to_owned(),
        rect_nm: [x_nm, outline[1], x_nm, outline[3]],
        landmark_qnm: Some(x_nm * 4),
        is_vertical_landmark: true,
        is_horizontal_landmark: false,
        attached_contacts: Vec::new(),
        on_left: false,
        on_right: false,
        on_bottom: false,
        on_top: false,
        spans_x: false,
        spans_y: true,
    }
}

#[test]
fn piecewise_monotone_map_handles_anchors_ties_and_inversions() {
    let m = PiecewiseMonotoneMap::new(
        0.0,
        5.5,
        7440.0,
        185.0,
        &[(1240.0, 25.5), (1241.0, 25.5), (3720.0, 90.0)],
    );
    assert!((m.map(0.0) - 5.5).abs() < 1e-9);
    assert!((m.map(7440.0) - 185.0).abs() < 1e-9);
    assert!((m.map(-500.0) - 5.5).abs() < 1e-9);
    assert!((m.map(9000.0) - 185.0).abs() < 1e-9);
    assert!((m.map(3720.0) - 90.0).abs() < 1e-9);

    // Inverted interior anchors are pooled via PAV without creating a flat
    // plateau, so strict monotonicity still holds across the entire span.
    let inv = PiecewiseMonotoneMap::new(0.0, 5.5, 7440.0, 185.0, &[(340.0, 48.5), (7100.0, 8.5)]);
    let samples = [0.0, 340.0, 1240.0, 3720.0, 7100.0, 7440.0];
    for w in samples.windows(2) {
        assert!(
            inv.map(w[0]) < inv.map(w[1]),
            "expected strict monotonicity: map({})={} < map({})={}",
            w[0],
            inv.map(w[0]),
            w[1],
            inv.map(w[1])
        );
    }
}

#[test]
fn expanded_row_maps_horizontal_landmarks_and_unattached_partial_y_across_siblings() {
    // Models `buf_stick`: two identical sibling inverters `X1` and `X2` in one
    // row `stages` with horizontal tracks `t_vdd`, `t_mid`, `t_vss` below the
    // initial row band. `X1.y` (`1240..7440`, `on_top`) attaches to `t_mid`,
    // while `X2.y` (`1240..7440`, `on_top`) is unattached.
    let x1_out = [-4365, 0, 0, 7440];
    let x2_out = [0, 0, 4365, 7440];
    let rows = Rows {
        rows: vec![Row {
            name: "stages".to_owned(),
            envelope: MessageField::some(rect(-4365, 0, 4365, 7440)),
            contacts: vec![
                pin_contact("stages.X1.a", "X1", "a", "a", [-3900, 0, -3620, 7440]),
                pin_contact("stages.X1.vdd", "X1", "vdd", "vdd", [-2985, 0, -2705, 7440]),
                pin_contact("stages.X1.y", "X1", "y", "mid", [-1850, 1240, -1570, 7440]),
                pin_contact("stages.X1.vss", "X1", "vss", "vss", [-935, 0, -655, 7440]),
                pin_contact("stages.X2.a", "X2", "a", "mid", [465, 0, 745, 7440]),
                pin_contact("stages.X2.vdd", "X2", "vdd", "vdd", [1380, 0, 1660, 7440]),
                pin_contact("stages.X2.y", "X2", "y", "y", [2515, 1240, 2795, 7440]),
                pin_contact("stages.X2.vss", "X2", "vss", "vss", [3430, 0, 3710, 7440]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let graph = Graph {
        nodes: vec![
            pin_node("p_x1_vdd", "stages.X1.vdd"),
            via_at_node("v_x1_vdd", "p_x1_vdd"),
            pin_node("p_x2_vdd", "stages.X2.vdd"),
            via_at_node("v_x2_vdd", "p_x2_vdd"),
            pin_node("p_x1_y", "stages.X1.y"),
            via_at_node("v_x1_y", "p_x1_y"),
            pin_node("p_x2_a", "stages.X2.a"),
            via_at_node("v_x2_a", "p_x2_a"),
            pin_node("p_x1_vss", "stages.X1.vss"),
            via_at_node("v_x1_vss", "p_x1_vss"),
            pin_node("p_x2_vss", "stages.X2.vss"),
            via_at_node("v_x2_vss", "p_x2_vss"),
        ],
        segments: vec![
            h_seg("s_vdd", "v_x1_vdd", "v_x2_vdd"),
            h_seg("s_mid", "v_x1_y", "v_x2_a"),
            h_seg("s_vss", "v_x1_vss", "v_x2_vss"),
        ],
        ..Default::default()
    };

    let expanded = Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![
                TrackIndex {
                    label: "t_vdd".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vdd".to_owned(),
                        net: "vdd".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_x1_vdd".to_owned(), "v_x2_vdd".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TrackIndex {
                    label: "t_mid".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_mid".to_owned(),
                        net: "mid".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_x1_y".to_owned(), "v_x2_a".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TrackIndex {
                    label: "t_vss".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vss".to_owned(),
                        net: "vss".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_x1_vss".to_owned(), "v_x2_vss".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };

    let children = vec![
        ChildPlacementInput {
            instance: "X1".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x1_out,
            features: vec![
                site_feature(
                    "a",
                    [-3900, 0, -3620, 7440],
                    &["stages.X1.a"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "vdd",
                    [-2985, 0, -2705, 7440],
                    &["stages.X1.vdd"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "y",
                    [-1850, 1240, -1570, 7440],
                    &["stages.X1.y"],
                    false,
                    true,
                    false,
                    false,
                ),
                site_feature(
                    "vss",
                    [-935, 0, -655, 7440],
                    &["stages.X1.vss"],
                    true,
                    true,
                    false,
                    true,
                ),
                h_landmark("vss_rail", x1_out, 340),
                h_landmark("rails_mid", x1_out, 3720),
                h_landmark("vdd_rail", x1_out, 7100),
                v_landmark("y_col", x1_out, -1710),
            ],
            promised_axes: Vec::new(),
        },
        ChildPlacementInput {
            instance: "X2".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x2_out,
            features: vec![
                site_feature(
                    "a",
                    [465, 0, 745, 7440],
                    &["stages.X2.a"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "vdd",
                    [1380, 0, 1660, 7440],
                    &["stages.X2.vdd"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "y",
                    [2515, 1240, 2795, 7440],
                    &["stages.X2.y"],
                    false,
                    true,
                    false,
                    false,
                ),
                site_feature(
                    "vss",
                    [3430, 0, 3710, 7440],
                    &["stages.X2.vss"],
                    true,
                    true,
                    false,
                    true,
                ),
                h_landmark("vss_rail", x2_out, 340),
                h_landmark("rails_mid", x2_out, 3720),
                h_landmark("vdd_rail", x2_out, 7100),
                v_landmark("y_col", x2_out, 2655),
            ],
            promised_axes: Vec::new(),
        },
    ];

    let decl = instances_decl(&[("", &["stages"])]);
    let layout = place_with_children(&expanded, &rows, Some(&decl), &children);
    let x1 = &layout.children["X1"];
    let x2 = &layout.children["X2"];

    // 1. Outlines expand downward identically across aligned siblings.
    assert!((x1.l_outline[1] - x2.l_outline[1]).abs() < 1e-6);
    assert!((x1.l_outline[3] - x2.l_outline[3]).abs() < 1e-6);
    let y0 = x1.l_outline[1];
    let y1 = x1.l_outline[3];
    let h = y1 - y0;

    // 2. Horizontal landmarks map monotonically inside the expanded outline,
    //    match identically between `X1` and `X2`, and sit proportionally
    //    rather than stuck in the stale unexpanded row band.
    for lm in ["vss_rail", "rails_mid", "vdd_rail"] {
        assert!(
            (x1.h_landmark_ly[lm] - x2.h_landmark_ly[lm]).abs() < 1e-6,
            "sibling horizontal landmark `{lm}` drifted: X1={} vs X2={}",
            x1.h_landmark_ly[lm],
            x2.h_landmark_ly[lm]
        );
    }
    let vss_y = x1.h_landmark_ly["vss_rail"];
    let mid_y = x1.h_landmark_ly["rails_mid"];
    let vdd_y = x1.h_landmark_ly["vdd_rail"];
    let x1_y_box = x1.feature_l_box["site:y:"];
    let x2_y_box = x2.feature_l_box["site:y:"];

    assert!(
        y0 < vss_y && vss_y < x1_y_box[1] && x1_y_box[1] < mid_y && mid_y < vdd_y && vdd_y < y1,
        "expected strict vertical ordering: y0={y0}, vss={vss_y}, y_bot={}, mid={mid_y}, vdd={vdd_y}, y1={y1}",
        x1_y_box[1]
    );
    assert!(
        (vss_y - y0) / h < 0.10,
        "vss_rail must stay near the bottom of the expanded cell, got frac={}",
        (vss_y - y0) / h
    );
    assert!(
        ((mid_y - y0) / h - 0.5).abs() < 0.10,
        "rails_mid must sit near the middle of the expanded cell, got frac={}",
        (mid_y - y0) / h
    );
    assert!(
        (vdd_y - y0) / h > 0.90,
        "vdd_rail must stay near the top of the expanded cell, got frac={}",
        (vdd_y - y0) / h
    );

    // 3. Unattached `X2.y` matches attached `X1.y`'s finalized vertical extent!
    assert!(
        (x1_y_box[1] - x2_y_box[1]).abs() < 1e-6 && (x1_y_box[3] - x2_y_box[3]).abs() < 1e-6,
        "unattached X2.y Y {:?} must match attached X1.y Y {:?}",
        &x2_y_box[1..4],
        &x1_y_box[1..4]
    );

    // 4. Vertical landmarks `X1.y_col` and `X2.y_col` sit directly on the
    //    finalized logical X centerlines of `X1.y` and `X2.y`.
    let x1_y_cx = (x1_y_box[0] + x1_y_box[2]) * 0.5;
    let x2_y_cx = (x2_y_box[0] + x2_y_box[2]) * 0.5;
    assert!(
        (x1.v_landmark_lx["y_col"] - x1_y_cx).abs() < 1e-6,
        "X1.y_col ({}) must equal X1.y center ({x1_y_cx})",
        x1.v_landmark_lx["y_col"]
    );
    assert!(
        (x2.v_landmark_lx["y_col"] - x2_y_cx).abs() < 1e-6,
        "X2.y_col ({}) must equal X2.y center ({x2_y_cx})",
        x2.v_landmark_lx["y_col"]
    );
}

#[test]
fn expanded_row_aligns_horizontal_landmark_to_attached_horizontal_rail_site() {
    // Child `X1` has attached horizontal rail sites `vss` (`200..480`) and
    // `vdd` (`6960..7240`), while sibling `X2` has the same rails unattached.
    let x1_out = [0, 0, 2000, 7440];
    let x2_out = [2000, 0, 4000, 7440];
    let rows = Rows {
        rows: vec![Row {
            name: "stages".to_owned(),
            envelope: MessageField::some(rect(0, 0, 4000, 7440)),
            contacts: vec![
                pin_contact("stages.X1.vdd", "X1", "vdd", "vdd", [0, 6960, 2000, 7240]),
                pin_contact("stages.X1.vss", "X1", "vss", "vss", [0, 200, 2000, 480]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![
            pin_node("p_vdd", "stages.X1.vdd"),
            via_at_node("v_vdd", "p_vdd"),
            pin_node("p_vss", "stages.X1.vss"),
            via_at_node("v_vss", "p_vss"),
        ],
        segments: Vec::new(),
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![
                TrackIndex {
                    label: "t_vdd".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vdd".to_owned(),
                        net: "vdd".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_vdd".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TrackIndex {
                    label: "t_vss".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vss".to_owned(),
                        net: "vss".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_vss".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let children = vec![
        ChildPlacementInput {
            instance: "X1".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x1_out,
            features: vec![
                site_feature(
                    "vdd",
                    [0, 6960, 2000, 7240],
                    &["stages.X1.vdd"],
                    false,
                    false,
                    true,
                    false,
                ),
                site_feature(
                    "vss",
                    [0, 200, 2000, 480],
                    &["stages.X1.vss"],
                    false,
                    false,
                    true,
                    false,
                ),
                h_landmark("vss_rail", x1_out, 340),
                h_landmark("rails_mid", x1_out, 3720),
                h_landmark("vdd_rail", x1_out, 7100),
            ],
            promised_axes: Vec::new(),
        },
        ChildPlacementInput {
            instance: "X2".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x2_out,
            features: vec![
                site_feature(
                    "vdd",
                    [2000, 6960, 4000, 7240],
                    &[],
                    false,
                    false,
                    true,
                    false,
                ),
                site_feature(
                    "vss",
                    [2000, 200, 4000, 480],
                    &[],
                    false,
                    false,
                    true,
                    false,
                ),
                h_landmark("vss_rail", x2_out, 340),
                h_landmark("rails_mid", x2_out, 3720),
                h_landmark("vdd_rail", x2_out, 7100),
            ],
            promised_axes: Vec::new(),
        },
    ];

    let decl = instances_decl(&[("", &["stages"])]);
    let layout = place_with_children(&expanded, &rows, Some(&decl), &children);
    let x1 = &layout.children["X1"];
    let x2 = &layout.children["X2"];

    let vss_box = x1.feature_l_box["site:vss:"];
    let vdd_box = x1.feature_l_box["site:vdd:"];
    let vss_lm = x1.h_landmark_ly["vss_rail"];
    let mid_lm = x1.h_landmark_ly["rails_mid"];
    let vdd_lm = x1.h_landmark_ly["vdd_rail"];
    assert!(vss_lm >= vss_box[1] && vss_lm <= vss_box[3]);
    assert!((vdd_lm - (vdd_box[1] + vdd_box[3]) * 0.5).abs() < 1e-6);
    assert!(vss_lm < mid_lm && mid_lm < vdd_lm);
    assert!((x2.feature_l_box["site:vdd:"][1] - vdd_box[1]).abs() < 1e-6);
    assert!((x2.feature_l_box["site:vdd:"][3] - vdd_box[3]).abs() < 1e-6);
}

#[test]
fn promised_cross_row_vertical_and_horizontal_landmarks_stay_exact() {
    // Part 1: vertical promised alignment across two stacked rows (`r_bot`,
    // `r_top`), while `X_top` has two incidental equal-X sites separated by a
    // horizontal segment.
    let bot_out = [0, 0, 1000, 600];
    let top_out = [0, 1000, 1000, 1600];
    let rows_v = Rows {
        rows: vec![
            Row {
                name: "r_bot".to_owned(),
                envelope: MessageField::some(rect(0, 0, 1000, 600)),
                contacts: vec![pin_contact(
                    "r_bot.X_bot.p1",
                    "X_bot",
                    "p1",
                    "n_bot",
                    [450, 100, 550, 200],
                )],
                ..Default::default()
            },
            Row {
                name: "r_top".to_owned(),
                envelope: MessageField::some(rect(0, 1000, 1000, 1600)),
                contacts: vec![
                    pin_contact(
                        "r_top.X_top.p1",
                        "X_top",
                        "p1",
                        "n_a",
                        [450, 1100, 550, 1200],
                    ),
                    pin_contact(
                        "r_top.X_top.p2",
                        "X_top",
                        "p2",
                        "n_b",
                        [450, 1350, 550, 1450],
                    ),
                ],
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let graph_v = Graph {
        nodes: vec![
            pin_node("nb", "r_bot.X_bot.p1"),
            pin_node("na", "r_top.X_top.p1"),
            via_at_node("va", "na"),
            pin_node("nc", "r_top.X_top.p2"),
            via_at_node("vc", "nc"),
        ],
        segments: vec![
            v_seg("s1", "na", "va"),
            v_seg("s2", "nc", "vc"),
            h_seg("s_sep", "va", "vc"),
        ],
        ..Default::default()
    };
    let expanded_v = Expanded {
        graph: MessageField::some(graph_v),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let v_promise = PromisedAxisCoincidence {
        axis: "vertical",
        first: "child.X_bot:lm:mid".to_owned(),
        second: "child.X_top:lm:mid".to_owned(),
        reason: "parent line_at".to_owned(),
    };
    let children_v = vec![
        ChildPlacementInput {
            instance: "X_bot".to_owned(),
            row: "r_bot".to_owned(),
            outline_nm: bot_out,
            features: vec![
                site_feature(
                    "p1",
                    [450, 100, 550, 200],
                    &["r_bot.X_bot.p1"],
                    false,
                    false,
                    false,
                    false,
                ),
                v_landmark("mid", bot_out, 500),
            ],
            promised_axes: vec![v_promise.clone()],
        },
        ChildPlacementInput {
            instance: "X_top".to_owned(),
            row: "r_top".to_owned(),
            outline_nm: top_out,
            features: vec![
                site_feature(
                    "p1",
                    [450, 1100, 550, 1200],
                    &["r_top.X_top.p1"],
                    false,
                    false,
                    false,
                    false,
                ),
                site_feature(
                    "p2",
                    [450, 1350, 550, 1450],
                    &["r_top.X_top.p2"],
                    false,
                    false,
                    false,
                    false,
                ),
                v_landmark("mid", top_out, 500),
            ],
            promised_axes: vec![v_promise],
        },
    ];
    let decl_v = instances_decl(&[("", &["r_top", "r_bot"])]);
    let layout_v = place_with_children(&expanded_v, &rows_v, Some(&decl_v), &children_v);
    assert!(
        (layout_v.children["X_bot"].v_landmark_lx["mid"]
            - layout_v.children["X_top"].v_landmark_lx["mid"])
            .abs()
            < 1e-6,
        "promised vertical landmarks must remain exactly aligned"
    );
    assert!(layout_v.children["X_bot"].unpreserved_relations.is_empty());
    assert!(layout_v.children["X_top"].unpreserved_relations.is_empty());

    // Part 2: horizontal promised alignment across two frames where ONLY the
    // left frame expands downward via an attached track below `left_buf`.
    let xl_out = [0, 0, 2000, 7440];
    let xr_out = [4000, 0, 6000, 7440];
    let rows_h = Rows {
        frames: vec![
            Frame {
                name: "left".to_owned(),
                rows: vec!["left_buf".to_owned()],
                ..Default::default()
            },
            Frame {
                name: "right".to_owned(),
                rows: vec!["right_buf".to_owned()],
                ..Default::default()
            },
        ],
        rows: vec![
            Row {
                name: "left_buf".to_owned(),
                envelope: MessageField::some(rect(0, 0, 2000, 7440)),
                contacts: vec![pin_contact(
                    "left_buf.XL.vss",
                    "XL",
                    "vss",
                    "vss",
                    [300, 0, 500, 7440],
                )],
                ..Default::default()
            },
            Row {
                name: "right_buf".to_owned(),
                envelope: MessageField::some(rect(4000, 0, 6000, 7440)),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let graph_h = Graph {
        nodes: vec![
            pin_node("p_xl_vss", "left_buf.XL.vss"),
            via_at_node("v_xl_vss", "p_xl_vss"),
        ],
        ..Default::default()
    };
    let expanded_h = Expanded {
        graph: MessageField::some(graph_h),
        frames: vec![
            FrameIndex {
                name: "left".to_owned(),
                label: "left".to_owned(),
                tracks: vec![TrackIndex {
                    label: "t_vss_l".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vss_l".to_owned(),
                        net: "vss".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_xl_vss".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                }],
                ..Default::default()
            },
            FrameIndex {
                name: "right".to_owned(),
                label: "right".to_owned(),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let h_promise = PromisedAxisCoincidence {
        axis: "horizontal",
        first: "child.XL:lm:rails_mid".to_owned(),
        second: "child.XR:lm:rails_mid".to_owned(),
        reason: "frame align_link".to_owned(),
    };
    let children_h = vec![
        ChildPlacementInput {
            instance: "XL".to_owned(),
            row: "left_buf".to_owned(),
            outline_nm: xl_out,
            features: vec![
                site_feature(
                    "vss",
                    [300, 0, 500, 7440],
                    &["left_buf.XL.vss"],
                    true,
                    true,
                    false,
                    true,
                ),
                h_landmark("rails_mid", xl_out, 3720),
            ],
            promised_axes: vec![h_promise.clone()],
        },
        ChildPlacementInput {
            instance: "XR".to_owned(),
            row: "right_buf".to_owned(),
            outline_nm: xr_out,
            features: vec![h_landmark("rails_mid", xr_out, 3720)],
            promised_axes: vec![h_promise],
        },
    ];
    let decl_h = instances_decl(&[("left", &["left_buf"]), ("right", &["right_buf"])]);
    let layout_h = place_with_children(&expanded_h, &rows_h, Some(&decl_h), &children_h);
    let xl = &layout_h.children["XL"];
    let xr = &layout_h.children["XR"];
    assert!(
        (xl.h_landmark_ly["rails_mid"] - xr.h_landmark_ly["rails_mid"]).abs() < 1e-6,
        "asymmetric frame expansion must preserve promised horizontal landmark alignment: XL={}, XR={}",
        xl.h_landmark_ly["rails_mid"],
        xr.h_landmark_ly["rails_mid"]
    );
    assert!(xl.unpreserved_relations.is_empty());
    assert!(xr.unpreserved_relations.is_empty());
}

#[test]
fn flipped_and_rotated_children_preserve_strict_monotonicity() {
    // Two flipped (`rot = 180°`) sibling inverters in one row: both X and Y
    // are inverted relative to local coordinates, so `vdd_rail` sits near the
    // bottom (`y = 340`), `vss_rail` near the top (`y = 7100`), `y` is
    // bottom-anchored (`0..6200`, `on_bottom = true`) on the LEFT half, and
    // `a`/`vdd` are on the RIGHT half.
    let x1_out = [-4365, 0, 0, 7440];
    let x2_out = [0, 0, 4365, 7440];
    let rows = Rows {
        rows: vec![Row {
            name: "stages".to_owned(),
            envelope: MessageField::some(rect(-4365, 0, 4365, 7440)),
            contacts: vec![
                pin_contact("stages.X1.vss", "X1", "vss", "vss", [-3710, 0, -3430, 7440]),
                pin_contact("stages.X1.y", "X1", "y", "mid", [-2795, 0, -2515, 6200]),
                pin_contact("stages.X1.vdd", "X1", "vdd", "vdd", [-1660, 0, -1380, 7440]),
                pin_contact("stages.X1.a", "X1", "a", "a", [-745, 0, -465, 7440]),
                pin_contact("stages.X2.vss", "X2", "vss", "vss", [655, 0, 935, 7440]),
                pin_contact("stages.X2.y", "X2", "y", "y", [1570, 0, 1850, 6200]),
                pin_contact("stages.X2.vdd", "X2", "vdd", "vdd", [2705, 0, 2985, 7440]),
                pin_contact("stages.X2.a", "X2", "a", "mid", [3620, 0, 3900, 7440]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let graph = Graph {
        nodes: vec![
            pin_node("p_x1_vss", "stages.X1.vss"),
            via_at_node("v_x1_vss", "p_x1_vss"),
            pin_node("p_x2_vss", "stages.X2.vss"),
            via_at_node("v_x2_vss", "p_x2_vss"),
            pin_node("p_x1_y", "stages.X1.y"),
            via_at_node("v_x1_y", "p_x1_y"),
            pin_node("p_x2_a", "stages.X2.a"),
            via_at_node("v_x2_a", "p_x2_a"),
        ],
        segments: vec![
            h_seg("s_vss", "v_x1_vss", "v_x2_vss"),
            h_seg("s_mid", "v_x1_y", "v_x2_a"),
        ],
        ..Default::default()
    };
    let expanded = Expanded {
        graph: MessageField::some(graph),
        frames: vec![FrameIndex {
            label: "core".to_owned(),
            tracks: vec![
                TrackIndex {
                    label: "t_mid".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_mid".to_owned(),
                        net: "mid".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_x1_y".to_owned(), "v_x2_a".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
                TrackIndex {
                    label: "t_vss".to_owned(),
                    wires: vec![WireIndex {
                        name: "w_vss".to_owned(),
                        net: "vss".to_owned(),
                        layer: "m4".to_owned(),
                        stops: vec!["v_x1_vss".to_owned(), "v_x2_vss".to_owned()],
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let children = vec![
        ChildPlacementInput {
            instance: "X1".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x1_out,
            features: vec![
                site_feature(
                    "vss",
                    [-3710, 0, -3430, 7440],
                    &["stages.X1.vss"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "y",
                    [-2795, 0, -2515, 6200],
                    &["stages.X1.y"],
                    true,
                    false,
                    false,
                    false,
                ),
                site_feature(
                    "vdd",
                    [-1660, 0, -1380, 7440],
                    &["stages.X1.vdd"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "a",
                    [-745, 0, -465, 7440],
                    &["stages.X1.a"],
                    true,
                    true,
                    false,
                    true,
                ),
                h_landmark("vdd_rail", x1_out, 340),
                h_landmark("rails_mid", x1_out, 3720),
                h_landmark("vss_rail", x1_out, 7100),
                v_landmark("y_col", x1_out, -2655),
            ],
            promised_axes: Vec::new(),
        },
        ChildPlacementInput {
            instance: "X2".to_owned(),
            row: "stages".to_owned(),
            outline_nm: x2_out,
            features: vec![
                site_feature(
                    "vss",
                    [655, 0, 935, 7440],
                    &["stages.X2.vss"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "y",
                    [1570, 0, 1850, 6200],
                    &["stages.X2.y"],
                    true,
                    false,
                    false,
                    false,
                ),
                site_feature(
                    "vdd",
                    [2705, 0, 2985, 7440],
                    &["stages.X2.vdd"],
                    true,
                    true,
                    false,
                    true,
                ),
                site_feature(
                    "a",
                    [3620, 0, 3900, 7440],
                    &["stages.X2.a"],
                    true,
                    true,
                    false,
                    true,
                ),
                h_landmark("vdd_rail", x2_out, 340),
                h_landmark("rails_mid", x2_out, 3720),
                h_landmark("vss_rail", x2_out, 7100),
                v_landmark("y_col", x2_out, 1710),
            ],
            promised_axes: Vec::new(),
        },
    ];

    let decl = instances_decl(&[("", &["stages"])]);
    let layout = place_with_children(&expanded, &rows, Some(&decl), &children);
    let x1 = &layout.children["X1"];
    let x2 = &layout.children["X2"];

    let y0 = x1.l_outline[1];
    let y1 = x1.l_outline[3];
    let vdd_y = x1.h_landmark_ly["vdd_rail"];
    let mid_y = x1.h_landmark_ly["rails_mid"];
    let vss_y = x1.h_landmark_ly["vss_rail"];
    let x1_y = x1.feature_l_box["site:y:"];
    let x2_y = x2.feature_l_box["site:y:"];

    // Flipped Y order: bottom < vdd_rail < rails_mid < y_top < vss_rail < top.
    assert!(
        y0 < vdd_y && vdd_y < mid_y && mid_y < x1_y[3] && x1_y[3] < vss_y && vss_y < y1,
        "flipped child vertical order broken: y0={y0}, vdd={vdd_y}, mid={mid_y}, y_top={}, vss={vss_y}, y1={y1}",
        x1_y[3]
    );
    assert!((x1_y[1] - x2_y[1]).abs() < 1e-6 && (x1_y[3] - x2_y[3]).abs() < 1e-6);

    // Flipped X order: `y_col` tracks the flipped left-side `y` pin centerline.
    assert!((x1.v_landmark_lx["y_col"] - (x1_y[0] + x1_y[2]) * 0.5).abs() < 1e-6);
    assert!((x2.v_landmark_lx["y_col"] - (x2_y[0] + x2_y[2]) * 0.5).abs() < 1e-6);
    assert!(
        x1.v_landmark_lx["y_col"]
            < (x1.feature_l_box["site:vdd:"][0] + x1.feature_l_box["site:vdd:"][2]) * 0.5
    );
}
