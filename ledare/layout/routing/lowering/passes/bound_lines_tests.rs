// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Unit tests for `bound_lines`: quarter-nm orthogonal transforms across all 8
//! orientations and negative shifts, offset-invariant `PlacedLine` helpers, and
//! the independent post-draw verifier distinguishing missing support from wrong
//! coordinates.

use std::collections::BTreeSet;

use buffa::MessageField;
use exact::Ordered;
use geometry::{Rect, Transform};
use graph_rust_proto::ledare::routing as graph;
use graph_rust_proto::ledare::routing::__buffa::oneof::node::Kind as NodeKind;
use graph_rust_proto::ledare::routing::correspondence::{
    Axis as CorrAxis, Transform as CorrTransform,
};
use graph_rust_proto::ledare::routing::segment::Direction;
use lowered_rows::{Contact, Frame, Kind as ContactKind, Row, Rows};
use request::{BoundLine, LineAxis, LineSource, LineTerm, MirrorSource};
use results::{Choices, Discovery, Drawn, Objective, Work};
use shapes::Shape;

use super::*;

fn empty_drawn() -> Drawn {
    Drawn {
        points: Vec::new(),
        shapes: Vec::new(),
        constraints: 0,
        runs: Vec::new(),
        access_bounds: Vec::new(),
        orders: Vec::new(),
        pins: Vec::new(),
        to_edges: Vec::new(),
        meeting: Vec::new(),
        kept: Vec::new(),
        cuts_kept: Vec::new(),
        vias_found: BTreeSet::new(),
        named_cuts: Vec::new(),
        single_vias: Vec::new(),
        orders_found: Vec::new(),
        end_rooms: Vec::new(),
        discovery: Discovery::default(),
        objective: Objective::default(),
        decided: None,
        decided_points: Vec::new(),
        work: Work::default(),
        choices: Choices::default(),
    }
}

fn empty_rows() -> Rows {
    Rows {
        rows: Vec::new(),
        frames: Vec::new(),
        pins: Ordered::new(),
        objects: Ordered::new(),
        anchors: Ordered::new(),
        owners: Ordered::new(),
        edges: Ordered::new(),
        reaches: Vec::new(),
        stepped: Vec::new(),
        least: Vec::new(),
        beyond: Vec::new(),
        marker_bounds: Vec::new(),
        viewed: Ordered::new(),
        stated: Vec::new(),
        frame_gaps: Vec::new(),
        align: None,
        shapes: Vec::new(),
        matched_groups: Vec::new(),
        placed_channels: Vec::new(),
        fingers: Vec::new(),
    }
}

#[test]
fn transform_line_matches_point_transforms_across_all_eight_orientations_and_negative_shifts() {
    // Check all 8 orientations (4 quarter turns × 2 mirror states) and
    // positive/zero/negative translations against transforming two distinct
    // points on the child line (scaled by 4 to test quarter-nm residues).
    for rotation in [0, 90, 180, 270] {
        for mirror in [false, true] {
            for (tx, ty) in [(0, 0), (1000, -750), (-320, 480)] {
                let t = Transform {
                    x: tx,
                    y: ty,
                    rotation,
                    mirror,
                };
                // Scaled transform (4x translation) so quarter-nm coordinates are
                // integers and we can transform two points directly.
                let t4 = Transform {
                    x: tx * 4,
                    y: ty * 4,
                    rotation,
                    mirror,
                };
                for axis in [LineAxis::X, LineAxis::Y] {
                    for q in [-403_i128, -400, -1, 0, 1, 2, 3, 401, 1200] {
                        let (out_axis, out_q) =
                            transform_line(&t, axis, q).expect("orthogonal transform");
                        let swaps = rotation % 180 == 90;
                        let expected_axis = if swaps {
                            match axis {
                                LineAxis::X => LineAxis::Y,
                                LineAxis::Y => LineAxis::X,
                            }
                        } else {
                            axis
                        };
                        assert_eq!(
                            out_axis, expected_axis,
                            "rot={rotation} mirror={mirror} axis={axis:?}"
                        );
                        // Two points on the child line in quarter-nm space:
                        let (p1, p2) = match axis {
                            LineAxis::X => ((q, 0), (q, 1000)),
                            LineAxis::Y => ((0, q), (1000, q)),
                        };
                        let (x1, y1) = t4.wide_point(p1.0, p1.1).expect("point 1");
                        let (x2, y2) = t4.wide_point(p2.0, p2.1).expect("point 2");
                        match out_axis {
                            LineAxis::X => {
                                assert_eq!(x1, x2);
                                assert_eq!(out_q, x1);
                            }
                            LineAxis::Y => {
                                assert_eq!(y1, y2);
                                assert_eq!(out_q, y1);
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn placed_line_from_child_stays_invariant_under_row_and_frame_shifts() {
    // Child line y = 100.25 nm (q = 401), rotated 90° CCW + mirror_y -> parent X.
    let initial = Transform {
        x: 1200,
        y: -500,
        rotation: 90,
        mirror: true,
    };
    let mut rows = empty_rows();
    rows.rows.push(Row {
        name: "r1".into(),
        offset: -500,
        envelope: Rect::new(1000, -500, 1200, -300),
        frame: "f1".into(),
        rail: None,
        contacts: Vec::new(),
        clearance: 0,
        markers: Vec::new(),
    });
    rows.frames.push(Frame {
        name: "f1".into(),
        rows: vec!["r1".into()],
        offset: 1000,
        envelope: Rect::new(1000, -500, 1200, -300),
        extent: Rect::new(1000, -500, 1200, -300),
        shapes: Vec::new(),
        cells: Vec::new(),
        fill_markers: Vec::new(),
        bridges: Vec::new(),
        device_class: String::new(),
    });

    // Both explicit (row, frame) and row-only (frame = "") MUST subtract `f1.offset = 1000`
    // identically when the transformed axis is `X` (no double-counting!).
    for frame_arg in ["f1", ""] {
        let (axis, placed) =
            placed_line_from_child(&initial, LineAxis::Y, 401, "r1", frame_arg, Some(&rows))
                .expect("placed line");
        assert_eq!(axis, LineAxis::X);
        // Parent X = +401 + 4 * 1200 = 5201; relative to frame offset 1000 -> 5201 - 4000 = 1201.
        assert_eq!(
            placed.local_quarter_nm, 1201,
            "frame_arg={frame_arg:?}: must subtract frame offset once"
        );
        // Before frame shift: measures back to exact parent X = 5201.
        let before = measure_term(
            LineAxis::X,
            &LineTerm::Placed(placed.clone()),
            &graph::Graph::default(),
            &empty_drawn(),
            Some(&rows),
        )
        .expect("measured before shift");
        assert_eq!(before, 5201);

        // Shifting frame f1 from 1000 to 1350 moves the parent X coordinate by +1400 quarter-nm.
        let mut shifted_rows = rows.clone();
        shifted_rows.frames[0].offset = 1350;
        let after = measure_term(
            LineAxis::X,
            &LineTerm::Placed(placed),
            &graph::Graph::default(),
            &empty_drawn(),
            Some(&shifted_rows),
        )
        .expect("measured after shift");
        assert_eq!(after, 1201 + 4 * 1350);
    }
}

#[test]
fn quarter_and_eighth_nm_formatting_and_midpoint_refuse_rounding() {
    assert_eq!(format_quarter_nm(400), "100 nm");
    assert_eq!(format_quarter_nm(401), "100.25 nm");
    assert_eq!(format_quarter_nm(402), "100.5 nm");
    assert_eq!(format_quarter_nm(-403), "-100.75 nm");
    assert_eq!(format_eighth_nm(800), "100 nm");
    assert_eq!(format_eighth_nm(801), "100.125 nm");
    assert_eq!(format_eighth_nm(802), "100.25 nm");
    assert_eq!(format_eighth_nm(803), "100.375 nm");
    assert_eq!(format_eighth_nm(804), "100.5 nm");
    assert_eq!(format_eighth_nm(-805), "-100.625 nm");
    assert_eq!(format_eighth_nm(-807), "-100.875 nm");
    assert_eq!(measure_midpoint_quarter_nm(400, 402), Ok(401));
    assert!(measure_midpoint_quarter_nm(400, 401).is_err());

    // Odd midpoint sum (100.25 nm and 100 nm -> exact midpoint 100.125 nm = 801 eighth-nm)
    // must be reported accurately as 801 eighth-nm ("100.125 nm"), never fabricated as 100.25 nm!
    let odd_mid = BoundLine {
        label: "odd_mid".into(),
        axis: LineAxis::Y,
        at_nm: 100,
        source: LineSource::Midpoint {
            first: LineTerm::Placed(PlacedLine {
                row: String::new(),
                frame: String::new(),
                local_quarter_nm: 401,
                source_id: String::new(),
            }),
            second: LineTerm::Placed(PlacedLine {
                row: String::new(),
                frame: String::new(),
                local_quarter_nm: 400,
                source_id: String::new(),
            }),
        },
    };
    let errs = verify_line(
        &odd_mid,
        &graph::Graph::default(),
        &empty_drawn(),
        None,
        &Ordered::new(),
    )
    .expect_err("odd eighth-nm midpoint must fail verification");
    assert_eq!(
        errs,
        vec![VerifyError::WrongCoordinate {
            label: "odd_mid".into(),
            axis: LineAxis::Y,
            source:
                "midpoint(placed(row='', frame='', 100.25 nm), placed(row='', frame='', 100 nm))"
                    .into(),
            requested_nm: 100,
            measured_eighth_nm: 801,
        }]
    );
    assert!(
        errs[0].to_string().contains("100.125 nm"),
        "expected exact 100.125 nm diagnostic, got: {}",
        errs[0]
    );

    // Negative odd midpoint sum (-100.25 nm and -100 nm -> -100.125 nm = -801 eighth-nm).
    let neg_odd_mid = BoundLine {
        label: "neg_odd_mid".into(),
        axis: LineAxis::Y,
        at_nm: -100,
        source: LineSource::Midpoint {
            first: LineTerm::Placed(PlacedLine {
                row: String::new(),
                frame: String::new(),
                local_quarter_nm: -401,
                source_id: String::new(),
            }),
            second: LineTerm::Placed(PlacedLine {
                row: String::new(),
                frame: String::new(),
                local_quarter_nm: -400,
                source_id: String::new(),
            }),
        },
    };
    let neg_errs = verify_line(
        &neg_odd_mid,
        &graph::Graph::default(),
        &empty_drawn(),
        None,
        &Ordered::new(),
    )
    .expect_err("negative odd eighth-nm midpoint must fail");
    assert_eq!(
        neg_errs[0],
        VerifyError::WrongCoordinate {
            label: "neg_odd_mid".into(),
            axis: LineAxis::Y,
            source:
                "midpoint(placed(row='', frame='', -100.25 nm), placed(row='', frame='', -100 nm))"
                    .into(),
            requested_nm: -100,
            measured_eighth_nm: -801,
        }
    );
    assert!(neg_errs[0].to_string().contains("-100.125 nm"));
}

#[test]
fn post_draw_verifier_distinguishes_missing_support_from_wrong_coordinate_and_ignores_pads() {
    let mut g = graph::Graph::default();
    g.segments.push(graph::Segment {
        name: "s1".into(),
        layer: "m1".into(),
        start: "a".into(),
        end: "b".into(),
        direction: buffa::EnumValue::from(Direction::RIGHT),
        width: 140,
        ..Default::default()
    });
    g.segments.push(graph::Segment {
        name: "s2".into(),
        layer: "m1".into(),
        start: "b".into(),
        end: "c".into(),
        direction: buffa::EnumValue::from(Direction::RIGHT),
        width: 140,
        ..Default::default()
    });
    g.segments.push(graph::Segment {
        name: "s_wide".into(),
        layer: "m1".into(),
        start: "d".into(),
        end: "e".into(),
        direction: buffa::EnumValue::from(Direction::RIGHT),
        width: 280,
        ..Default::default()
    });

    let mut drawn = empty_drawn();
    drawn.points.push(("a".into(), 0, 200));
    drawn.points.push(("b".into(), 250, 200));
    drawn.points.push(("c".into(), 500, 200));
    drawn.points.push(("d".into(), 0, 600));
    drawn.points.push(("e".into(), 500, 600));
    drawn
        .runs
        .push(("s1".into(), vec!["s1".into(), "s2".into()]));
    drawn.runs.push(("s_wide".into(), vec!["s_wide".into()]));
    // Wire run `s1`+`s2` centred at y = 200 nm (130..270), plus an unrelated via pad
    // at y = 100..400 on the same layer that must be ignored!
    drawn.shapes.push((
        "s1".into(),
        Shape::new("m1", Rect::new(0, 130, 500, 270), "sig"),
    ));
    drawn.shapes.push((
        "via_at_b".into(),
        Shape::new("m1", Rect::new(200, 100, 340, 400), "sig"),
    ));
    // Unequal-width wire `s_wide` centred at y = 600 nm (460..740).
    drawn.shapes.push((
        "s_wide".into(),
        Shape::new("m1", Rect::new(0, 460, 500, 740), "sig2"),
    ));

    let single_ok = BoundLine {
        label: "run_member".into(),
        axis: LineAxis::Y,
        at_nm: 200,
        source: LineSource::Single(LineTerm::Segment("s2".into())),
    };
    let bisector_ok = BoundLine {
        label: "unequal_bisector".into(),
        axis: LineAxis::Y,
        at_nm: 400,
        source: LineSource::Midpoint {
            first: LineTerm::Segment("s2".into()),
            second: LineTerm::Segment("s_wide".into()),
        },
    };
    let pins = Ordered::new();
    let ok = verify(&[single_ok.clone(), bisector_ok], &g, &drawn, None, &pins)
        .expect("exact verification");
    assert_eq!(ok[0].measured_quarter_nm, 800);
    assert_eq!(ok[1].measured_quarter_nm, 1600);

    // Wrong coordinate -> `VerifyError::WrongCoordinate` (not MissingSupport).
    let wrong = BoundLine {
        at_nm: 205,
        ..single_ok.clone()
    };
    let errs = verify_line(&wrong, &g, &drawn, None, &pins).expect_err("wrong coordinate");
    assert_eq!(
        errs,
        vec![VerifyError::WrongCoordinate {
            label: "run_member".into(),
            axis: LineAxis::Y,
            source: "segment 's2'".into(),
            requested_nm: 205,
            measured_eighth_nm: 1600,
        }]
    );

    // Removing metal covering `s2` ([250, 500]) while retaining `s1` ([0, 250]) on the same
    // multi-segment run must fail with `MissingSupport` for `s2`, while `s1` still passes!
    let mut only_s1 = drawn.clone();
    only_s1.shapes[0].1 = Shape::new("m1", Rect::new(0, 130, 250, 270), "sig");
    let errs = verify_line(&single_ok, &g, &only_s1, None, &pins)
        .expect_err("absent s2 backing must fail");
    assert!(
        matches!(errs.as_slice(), [VerifyError::MissingSupport { .. }]),
        "expected MissingSupport for s2, got {errs:?}"
    );
    let s1_ok = BoundLine {
        label: "s1_member".into(),
        axis: LineAxis::Y,
        at_nm: 200,
        source: LineSource::Single(LineTerm::Segment("s1".into())),
    };
    assert!(
        verify_line(&s1_ok, &g, &only_s1, None, &pins).is_ok(),
        "s1 itself is still continuously covered over [0, 250]"
    );

    // Split and reordered backing pieces covering [250, 500] pass even alongside via pads on
    // other owners and layers, while a gap in the middle of [250, 500] fails with MissingSupport.
    let mut split_ok = drawn.clone();
    split_ok.shapes.retain(|(owner, _)| owner != "s1");
    split_ok.shapes.push((
        "s1".into(),
        Shape::new("m1", Rect::new(380, 130, 500, 270), "sig"),
    ));
    split_ok.shapes.push((
        "s1".into(),
        Shape::new("m1", Rect::new(0, 130, 260, 270), "sig"),
    ));
    split_ok.shapes.push((
        "s1".into(),
        Shape::new("m1", Rect::new(260, 130, 380, 270), "sig"),
    ));
    split_ok.shapes.push((
        "other_pad".into(),
        Shape::new("m2", Rect::new(200, 0, 500, 500), "sig"),
    ));
    assert!(
        verify_line(&single_ok, &g, &split_ok, None, &pins).is_ok(),
        "contiguous split & reordered pieces covering [250, 500] must pass"
    );
    let mut split_gap = split_ok.clone();
    split_gap
        .shapes
        .retain(|(owner, shape)| !(owner == "s1" && shape.rect.x0 == 260));
    let gap_errs = verify_line(&single_ok, &g, &split_gap, None, &pins)
        .expect_err("discontinuous coverage with gap must fail");
    assert!(matches!(
        gap_errs.as_slice(),
        [VerifyError::MissingSupport { .. }]
    ));

    // Missing drawn metal -> `VerifyError::MissingSupport`.
    let missing_seg = BoundLine {
        label: "absent".into(),
        axis: LineAxis::Y,
        at_nm: 200,
        source: LineSource::Single(LineTerm::Segment("ghost".into())),
    };
    let errs = verify_line(&missing_seg, &g, &drawn, None, &pins).expect_err("missing");
    assert!(matches!(
        errs.as_slice(),
        [VerifyError::MissingSupport { .. }]
    ));

    // Conflicting backing pieces on the same run -> `VerifyError::MissingSupport`.
    let mut split = drawn.clone();
    split.shapes.push((
        "s1".into(),
        Shape::new("m1", Rect::new(500, 140, 800, 280), "sig"),
    ));
    let errs = verify_line(&single_ok, &g, &split, None, &pins).expect_err("inconsistent pieces");
    assert!(matches!(
        errs.as_slice(),
        [VerifyError::MissingSupport { .. }]
    ));
}

#[test]
fn post_draw_verifier_checks_multi_source_mirror_agreement_and_correspondences() {
    let mut g = graph::Graph::default();
    g.nodes.push(graph::Node {
        kind: Some(NodeKind::Pin(Box::new(graph::Pin {
            name: "p1".into(),
            source: "src1".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(graph::Node {
        kind: Some(NodeKind::Pin(Box::new(graph::Pin {
            name: "p2".into(),
            source: "src2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(graph::Node {
        kind: Some(NodeKind::Junction(Box::new(graph::Junction {
            name: "j1".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.nodes.push(graph::Node {
        kind: Some(NodeKind::Junction(Box::new(graph::Junction {
            name: "j2".into(),
            ..Default::default()
        }))),
        ..Default::default()
    });
    g.correspondences.push(graph::Correspondence {
        name: "free_sym".into(),
        transform: buffa::EnumValue::from(CorrTransform::MIRROR_Y),
        pairs: vec![graph::Pair {
            first: "j1".into(),
            second: "j2".into(),
            ..Default::default()
        }],
        free: vec![buffa::EnumValue::from(CorrAxis::Y)],
        ..Default::default()
    });
    g.correspondences.push(graph::Correspondence {
        name: "about_sym".into(),
        transform: buffa::EnumValue::from(CorrTransform::MIRROR_Y),
        about: MessageField::some(graph::Pair {
            first: "p1".into(),
            second: "p2".into(),
            ..Default::default()
        }),
        pairs: vec![graph::Pair {
            first: "j1".into(),
            second: "j2".into(),
            ..Default::default()
        }],
        ..Default::default()
    });

    let mut drawn = empty_drawn();
    // Midpoint of j1 (y = 200) and j2 (y = 600) is y = 400.
    drawn.points.push(("j1".into(), 0, 200));
    drawn.points.push(("j2".into(), 0, 600));

    let mut rows = empty_rows();
    let rail_shape = Shape::new("m1", Rect::new(0, 350, 1000, 450), "vss");
    rows.rows.push(Row {
        name: "mid".into(),
        offset: 400,
        envelope: Rect::new(0, 350, 1000, 450),
        frame: String::new(),
        rail: Some(Contact {
            name: "mid.rail".into(),
            shape: rail_shape,
            region: Rect::new(0, 350, 1000, 450),
            kind: ContactKind::Rail,
            up: None,
            matched: false,
            upright: false,
            no_cuts: Vec::new(),
            checked_site: None,
            continuable: None,
        }),
        contacts: Vec::new(),
        clearance: 0,
        markers: Vec::new(),
    });
    // Paired passive rows whose netted shapes satisfy upper.y0 = 500, lower.y1 = 300 -> midpoint 400.
    rows.owners.insert(
        Shape::new("m2", Rect::new(0, 500, 200, 700), "cp"),
        "cap_u".into(),
    );
    rows.owners.insert(
        Shape::new("m2", Rect::new(0, 100, 200, 300), "cn"),
        "cap_l".into(),
    );

    let mut pins = Ordered::new();
    // p1: y in [100, 200] (mid 150), p2: y in [600, 700] (mid 650) -> midpoint 400.
    pins.insert(
        "src1".into(),
        Shape::new("m1", Rect::new(0, 100, 100, 200), "n1"),
    );
    pins.insert(
        "src2".into(),
        Shape::new("m1", Rect::new(0, 600, 100, 700), "n2"),
    );

    let mirror_line = BoundLine {
        label: "multi_mirror".into(),
        axis: LineAxis::Y,
        at_nm: 400,
        source: LineSource::Mirror {
            name: "m".into(),
            sources: vec![
                MirrorSource::RailRow("mid".into()),
                MirrorSource::PassiveRows {
                    upper: "cap_u".into(),
                    lower: "cap_l".into(),
                },
                MirrorSource::Correspondence("free_sym".into()),
                MirrorSource::Correspondence("about_sym".into()),
            ],
        },
    };
    let ok = verify_line(&mirror_line, &g, &drawn, Some(&rows), &pins)
        .expect("all 4 mirror sources agree at 400 nm");
    assert_eq!(ok.measured_quarter_nm, 1600);

    // Move `j2` so `free_sym` disagrees (midpoint becomes 425 nm instead of 400 nm).
    drawn.points[1].2 = 650;
    let errs = verify_line(&mirror_line, &g, &drawn, Some(&rows), &pins)
        .expect_err("disagreeing mirror source caught");
    assert_eq!(errs.len(), 1);
    assert_eq!(
        errs[0],
        VerifyError::WrongCoordinate {
            label: "multi_mirror".into(),
            axis: LineAxis::Y,
            source: "mirror 'm' (correspondence 'free_sym' pair (j1, j2))".into(),
            requested_nm: 400,
            measured_eighth_nm: 3400,
        }
    );

    // HALF_TURN correspondence must be rejected by `verify` on both X and Y.
    g.correspondences.push(graph::Correspondence {
        name: "ht_sym".into(),
        transform: buffa::EnumValue::from(CorrTransform::HALF_TURN),
        about: MessageField::some(graph::Pair {
            first: "p1".into(),
            second: "p2".into(),
            ..Default::default()
        }),
        pairs: vec![graph::Pair {
            first: "j1".into(),
            second: "j2".into(),
            ..Default::default()
        }],
        ..Default::default()
    });
    for axis in [LineAxis::X, LineAxis::Y] {
        let ht_line = BoundLine {
            label: "bad_ht".into(),
            axis,
            at_nm: 400,
            source: LineSource::Mirror {
                name: "ht".into(),
                sources: vec![MirrorSource::Correspondence("ht_sym".into())],
            },
        };
        let errs = verify_line(&ht_line, &g, &drawn, Some(&rows), &pins)
            .expect_err("HALF_TURN must be rejected by verify");
        assert!(matches!(
            errs.as_slice(),
            [VerifyError::MissingSupport { .. }]
        ));
    }
}
