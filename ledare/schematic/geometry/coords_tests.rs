// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::{EnumValue, MessageField};
use symbol_rust_proto::ledare::schematic::{self as proto, path_segment, shape};

use crate::coords::{Direction, GridBox, GridPoint, Point, Transform, Turn};
use crate::symbols::{SymbolPinSpec, drawn};

#[test]
fn all_eight_flip_turn_combinations_match_table() {
    // Proposal table: flip first ((dx, dy) -> (-dx, dy)), then turn CCW as page
    // is seen: 0 -> (x, y), 90 -> (y, -x), 180 -> (-x, -y), 270 -> (-y, x).
    let p = GridPoint::new(2, -3);
    let cases = [
        (false, Turn::D0, GridPoint::new(2, -3)),
        (false, Turn::D90, GridPoint::new(-3, -2)),
        (false, Turn::D180, GridPoint::new(-2, 3)),
        (false, Turn::D270, GridPoint::new(3, 2)),
        (true, Turn::D0, GridPoint::new(-2, -3)),
        (true, Turn::D90, GridPoint::new(-3, 2)),
        (true, Turn::D180, GridPoint::new(2, 3)),
        (true, Turn::D270, GridPoint::new(3, -2)),
    ];
    for (flip, turn, expected) in cases {
        let t = Transform::new(GridPoint::new(10, 20), flip, turn);
        assert_eq!(
            t.apply_grid(p),
            Some(GridPoint::new(10 + expected.x, 20 + expected.y)),
            "flip={flip}, turn={turn:?}"
        );
        let fp = t.apply_point(Point::new(2.0, -3.0));
        assert_eq!(
            fp,
            Some(Point::new(
                10.0 + f64::from(expected.x),
                20.0 + f64::from(expected.y)
            )),
            "float point flip={flip}, turn={turn:?}"
        );
    }
}

#[test]
fn direction_transforms_for_all_eight_orientations() {
    let all_dirs = [
        Direction::Left,
        Direction::Right,
        Direction::Up,
        Direction::Down,
    ];
    let all_turns = [Turn::D0, Turn::D90, Turn::D180, Turn::D270];
    for flip in [false, true] {
        for turn in all_turns {
            let t = Transform::new(GridPoint::new(0, 0), flip, turn);
            for dir in all_dirs {
                let (dx, dy) = dir.delta();
                let (rx, ry) = t.apply_offset_grid(dx, dy);
                let out_dir = t.apply_direction(dir);
                assert_eq!(
                    (i64::from(out_dir.delta().0), i64::from(out_dir.delta().1)),
                    (rx, ry),
                    "dir={dir:?}, flip={flip}, turn={turn:?}"
                );
            }
        }
    }
}

#[test]
fn lopsided_mosfet_box_transforms_about_origin() {
    let mos_box = GridBox::new(-2, -2, 1, 2);
    let at = GridPoint::new(10, 20);
    assert_eq!(
        Transform::new(at, false, Turn::D0).apply_box(mos_box),
        Some(GridBox::new(8, 18, 11, 22))
    );
    assert_eq!(
        Transform::new(at, true, Turn::D0).apply_box(mos_box),
        Some(GridBox::new(9, 18, 12, 22))
    );
    assert_eq!(
        Transform::new(at, false, Turn::D90).apply_box(mos_box),
        Some(GridBox::new(8, 19, 12, 22))
    );
    assert_eq!(
        Transform::new(at, false, Turn::D180).apply_box(mos_box),
        Some(GridBox::new(9, 18, 12, 22))
    );
    assert_eq!(
        Transform::new(at, false, Turn::D270).apply_box(mos_box),
        Some(GridBox::new(8, 18, 12, 21))
    );
}

#[test]
fn shape_transforms_update_arc_sweep_rotation_and_rect_ellipse_axes() {
    let arc_shape = proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Path(Box::new(proto::Path {
            segments: vec![
                proto::PathSegment {
                    kind: Some(path_segment::Kind::MoveTo(Box::new(proto::MoveTo {
                        to: MessageField::some(Point::new(0.0, 0.0).to_proto()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
                proto::PathSegment {
                    kind: Some(path_segment::Kind::ArcTo(Box::new(proto::ArcTo {
                        rx: 2.0,
                        ry: 1.0,
                        x_rotation: 30.0,
                        large_arc: false,
                        sweep: true,
                        to: MessageField::some(Point::new(2.0, 1.0).to_proto()),
                        ..Default::default()
                    }))),
                    ..Default::default()
                },
            ],
            ..Default::default()
        }))),
        ..Default::default()
    };

    // Flipping flips sweep and negates x_rotation (mod 360 -> 330).
    let flipped = Transform::new(GridPoint::new(10, 10), true, Turn::D0)
        .apply_shape(&arc_shape)
        .unwrap();
    let Some(shape::Kind::Path(p)) = &flipped.kind else {
        panic!("expected path");
    };
    let Some(path_segment::Kind::ArcTo(a)) = &p.segments[1].kind else {
        panic!("expected arc");
    };
    assert!(!a.sweep, "flip must invert arc sweep");
    assert!(!a.large_arc);
    assert_eq!(a.x_rotation, 330.0);
    assert_eq!(
        Point::from_proto(a.to.as_option().unwrap()),
        Point::new(8.0, 11.0)
    );

    // Turning 90 CCW keeps sweep and subtracts 90 from x_rotation (30 - 90 = 300 mod 360).
    let turned = Transform::new(GridPoint::new(0, 0), false, Turn::D90)
        .apply_shape(&arc_shape)
        .unwrap();
    let Some(shape::Kind::Path(p)) = &turned.kind else {
        panic!("expected path");
    };
    let Some(path_segment::Kind::ArcTo(a)) = &p.segments[1].kind else {
        panic!("expected arc");
    };
    assert!(a.sweep, "turn must preserve arc sweep");
    assert_eq!(a.x_rotation, 300.0);
    assert_eq!(
        Point::from_proto(a.to.as_option().unwrap()),
        Point::new(1.0, -2.0)
    );

    // Rect and Ellipse swap width/height and rx/ry on 90° turn.
    let rect_shape = proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Rect(Box::new(proto::Rect {
            x: -2.0,
            y: -1.0,
            width: 4.0,
            height: 2.0,
            rx: 0.4,
            ry: 0.2,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let r90 = Transform::new(GridPoint::new(5, 5), false, Turn::D90)
        .apply_shape(&rect_shape)
        .unwrap();
    let Some(shape::Kind::Rect(r)) = &r90.kind else {
        panic!("expected rect");
    };
    assert_eq!(
        (r.x, r.y, r.width, r.height, r.rx, r.ry),
        (4.0, 3.0, 2.0, 4.0, 0.2, 0.4)
    );

    let ell_shape = proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Ellipse(Box::new(proto::Ellipse {
            cx: 1.0,
            cy: -2.0,
            rx: 3.0,
            ry: 1.5,
            ..Default::default()
        }))),
        ..Default::default()
    };
    let e270 = Transform::new(GridPoint::new(0, 0), false, Turn::D270)
        .apply_shape(&ell_shape)
        .unwrap();
    let Some(shape::Kind::Ellipse(e)) = &e270.kind else {
        panic!("expected ellipse");
    };
    assert_eq!((e.cx, e.cy, e.rx, e.ry), (2.0, 1.0, 1.5, 3.0));
}

#[test]
fn symbol_text_stays_upright_and_adjusts_anchor() {
    let text = proto::SymbolText {
        x: -1.5,
        y: -1.0,
        anchor: EnumValue::from(proto::TextAnchor::START),
        text: "+".to_string(),
        css_class: "mark".to_string(),
        ..Default::default()
    };

    let flipped = Transform::new(GridPoint::new(10, 10), true, Turn::D0)
        .apply_symbol_text(&text)
        .unwrap();
    assert_eq!((flipped.x, flipped.y), (11.5, 9.0));
    assert_eq!(flipped.anchor.as_known(), Some(proto::TextAnchor::END));
    assert_eq!(flipped.text, "+");

    let turned180 = Transform::new(GridPoint::new(10, 10), false, Turn::D180)
        .apply_symbol_text(&text)
        .unwrap();
    assert_eq!((turned180.x, turned180.y), (11.5, 11.0));
    assert_eq!(turned180.anchor.as_known(), Some(proto::TextAnchor::END));

    // Flip + 180° is vertical mirror: left stays left (Start).
    let flip180 = Transform::new(GridPoint::new(10, 10), true, Turn::D180)
        .apply_symbol_text(&text)
        .unwrap();
    assert_eq!(flip180.anchor.as_known(), Some(proto::TextAnchor::START));

    // Quarter turns center horizontally (Middle).
    let turned90 = Transform::new(GridPoint::new(10, 10), false, Turn::D90)
        .apply_symbol_text(&text)
        .unwrap();
    assert_eq!((turned90.x, turned90.y), (9.0, 11.5));
    assert_eq!(turned90.anchor.as_known(), Some(proto::TextAnchor::MIDDLE));
}

#[test]
fn inverter_drawn_symbol_plain_flipped_and_turned_90() {
    let inv = drawn(
        GridPoint::new(-3, -2),
        GridPoint::new(3, 2),
        &[
            SymbolPinSpec::new("a", GridPoint::new(-3, 0), "left"),
            SymbolPinSpec::new("y", GridPoint::new(3, 0), "right"),
            SymbolPinSpec::new("vdd", GridPoint::new(0, -1), "up"),
            SymbolPinSpec::new("vss", GridPoint::new(0, 1), "down"),
        ],
        r#"
            <polygon points="-2,-2 -2,2 2,0"/>
            <circle cx="2.3" cy="0" r="0.3" class="mark"/>
            <path d="M-3 0 H-2 M2.6 0 H3" class="pin"/>
        "#,
        Some(&["a", "y", "vdd", "vss"]),
    )
    .expect("inverter drawn symbol is valid");

    let at = GridPoint::new(10, 10);
    // Plain
    let t0 = Transform::new(at, false, Turn::D0);
    let pins0: Vec<_> = inv
        .pins
        .iter()
        .map(|p| t0.apply_symbol_pin(p).unwrap())
        .collect();
    assert_eq!(
        GridPoint::from_proto(pins0[0].at.as_option().unwrap()),
        GridPoint::new(7, 10)
    );
    assert_eq!(pins0[0].direction.as_known(), Some(proto::Direction::LEFT));
    assert_eq!(
        GridPoint::from_proto(pins0[2].at.as_option().unwrap()),
        GridPoint::new(10, 9)
    );
    assert_eq!(pins0[2].direction.as_known(), Some(proto::Direction::UP));

    // Flipped
    let tf = Transform::new(at, true, Turn::D0);
    let pinsf: Vec<_> = inv
        .pins
        .iter()
        .map(|p| tf.apply_symbol_pin(p).unwrap())
        .collect();
    assert_eq!(
        GridPoint::from_proto(pinsf[0].at.as_option().unwrap()),
        GridPoint::new(13, 10)
    );
    assert_eq!(pinsf[0].direction.as_known(), Some(proto::Direction::RIGHT));
    assert_eq!(
        GridPoint::from_proto(pinsf[1].at.as_option().unwrap()),
        GridPoint::new(7, 10)
    );
    assert_eq!(pinsf[1].direction.as_known(), Some(proto::Direction::LEFT));

    // Turned 90° CCW
    let t90 = Transform::new(at, false, Turn::D90);
    assert_eq!(
        t90.apply_box(GridBox::from_proto(inv.r#box.as_option().unwrap())),
        Some(GridBox::new(8, 7, 12, 13))
    );
    let pins90: Vec<_> = inv
        .pins
        .iter()
        .map(|p| t90.apply_symbol_pin(p).unwrap())
        .collect();
    // a: (-3, 0) -> (0, 3) -> (10, 13) Down
    assert_eq!(
        GridPoint::from_proto(pins90[0].at.as_option().unwrap()),
        GridPoint::new(10, 13)
    );
    assert_eq!(pins90[0].direction.as_known(), Some(proto::Direction::DOWN));
    // y: (3, 0) -> (0, -3) -> (10, 7) Up
    assert_eq!(
        GridPoint::from_proto(pins90[1].at.as_option().unwrap()),
        GridPoint::new(10, 7)
    );
    assert_eq!(pins90[1].direction.as_known(), Some(proto::Direction::UP));
    // vdd: (0, -1) -> (-1, 0) -> (9, 10) Left (interior!)
    assert_eq!(
        GridPoint::from_proto(pins90[2].at.as_option().unwrap()),
        GridPoint::new(9, 10)
    );
    assert_eq!(pins90[2].direction.as_known(), Some(proto::Direction::LEFT));
    // vss: (0, 1) -> (1, 0) -> (11, 10) Right (interior!)
    assert_eq!(
        GridPoint::from_proto(pins90[3].at.as_option().unwrap()),
        GridPoint::new(11, 10)
    );
    assert_eq!(
        pins90[3].direction.as_known(),
        Some(proto::Direction::RIGHT)
    );
}

#[test]
fn extreme_i32_arithmetic_never_panics_or_wraps() {
    // Edge steps at i32::MAX and i32::MIN return None instead of overflowing.
    assert_eq!(GridPoint::new(i32::MAX, 0).step(Direction::Right), None);
    assert_eq!(GridPoint::new(0, i32::MAX).step(Direction::Down), None);
    assert_eq!(GridPoint::new(i32::MIN, 0).step(Direction::Left), None);
    assert_eq!(GridPoint::new(0, i32::MIN).step(Direction::Up), None);
    assert_eq!(
        GridPoint::new(i32::MAX, 0).step(Direction::Left),
        Some(GridPoint::new(i32::MAX - 1, 0))
    );

    // Manhattan distance across full i32 span computes exact i64 without overflow.
    let d = GridPoint::new(i32::MAX, i32::MAX).manhattan(GridPoint::new(i32::MIN, i32::MIN));
    assert_eq!(d, 2 * (i64::from(i32::MAX) - i64::from(i32::MIN)));

    // GridBox width/height across full i32 span never overflows.
    let huge = GridBox::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    assert_eq!(huge.width(), i64::from(i32::MAX) - i64::from(i32::MIN));
    assert_eq!(huge.height(), i64::from(i32::MAX) - i64::from(i32::MIN));

    // Flipping / turning i32::MIN does not overflow!
    let t_flip = Transform::new(GridPoint::new(0, 0), true, Turn::D0);
    assert_eq!(
        t_flip.apply_offset_grid(i32::MIN, i32::MIN),
        (-(i64::from(i32::MIN)), i64::from(i32::MIN))
    );
    assert_eq!(t_flip.apply_grid(GridPoint::new(i32::MIN, 0)), None);
    // Translating back into i32 range succeeds!
    let t_shifted = Transform::new(GridPoint::new(-1, 0), true, Turn::D0);
    assert_eq!(
        t_shifted.apply_grid(GridPoint::new(i32::MIN, 0)),
        Some(GridPoint::new(i32::MAX, 0))
    );

    for turn in [Turn::D90, Turn::D180, Turn::D270] {
        let t = Transform::new(GridPoint::new(0, 0), false, turn);
        let _ = t.apply_offset_grid(i32::MIN, i32::MIN);
        assert_eq!(t.apply_grid(GridPoint::new(i32::MIN, i32::MIN)), None);
    }

    // Placement at i32::MAX overflows box cleanly to None.
    let mos_box = GridBox::new(-2, -2, 1, 2);
    assert_eq!(
        Transform::new(GridPoint::new(i32::MAX, 10), false, Turn::D0).apply_box(mos_box),
        None
    );

    // Non-finite float transforms return None.
    let t_id = Transform::new(GridPoint::new(10, 10), false, Turn::D0);
    assert_eq!(t_id.apply_point(Point::new(f64::NAN, 0.0)), None);
    assert_eq!(t_id.apply_point(Point::new(f64::INFINITY, 0.0)), None);
    let bad_rect = proto::Shape {
        css_class: "outline".to_string(),
        kind: Some(shape::Kind::Rect(Box::new(proto::Rect {
            x: 1e308,
            y: 0.0,
            width: 1e308,
            height: 1.0,
            rx: 0.0,
            ry: 0.0,
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(t_id.apply_shape(&bad_rect), None);

    // Pair axis half-formatting at i32::MAX never overflows.
    assert_eq!(
        crate::notes::format_half(i64::from(i32::MAX) + i64::from(i32::MAX)),
        format!("{}", i32::MAX)
    );
    assert_eq!(
        crate::notes::format_half(i64::from(i32::MAX) + i64::from(i32::MAX - 1)),
        format!("{}.5", i32::MAX - 1)
    );
}
