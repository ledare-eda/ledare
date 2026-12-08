// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What the source taps' Python tests gave their Python alone as made-up data,
//! given here as data: a source's side by its gate's axis, where a tap stands
//! of a source's region, and a distance and a turn at the edges of 64 bits,
//! which no drawing reaches.

use super::*;

/// A source's low side by its gate's axis: left of one along y, below one
/// along x; a side of the other axis is the high side's, as the Python read
/// it (the Python test `test_a_source_s_side_by_its_gate_s_axis`).
#[test]
fn a_source_s_side_by_its_gate_s_axis() {
    assert!(low_side(true, Some("left")));
    assert!(!low_side(true, Some("right")));
    assert!(!low_side(true, Some("bottom")));
    assert!(low_side(false, Some("bottom")));
    assert!(!low_side(false, Some("top")));
    assert!(!low_side(false, Some("left")));
    assert!(!low_side(true, None));
}

/// A tap beside a region across its row stands on that side, one beyond
/// its end or at a corner by its centre, of a gate along y and along x.
#[test]
fn a_tap_stands_on_its_side_of_the_row() {
    let region = Rect::new(0, 0, 400, 1000);
    assert_eq!(
        side_of(true, &region, &Rect::new(-500, 200, -100, 800)),
        "left"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(500, 200, 900, 800)),
        "right"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(0, 1500, 400, 1900)),
        "top"
    );
    assert_eq!(
        side_of(true, &region, &Rect::new(-500, -900, -100, -500)),
        "bottom"
    );
    let region = Rect::new(0, 0, 1000, 400);
    assert_eq!(
        side_of(false, &region, &Rect::new(200, -500, 800, -100)),
        "bottom"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(200, 500, 800, 900)),
        "top"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(1500, 0, 1900, 400)),
        "right"
    );
    assert_eq!(
        side_of(false, &region, &Rect::new(-900, 500, -500, 900)),
        "left"
    );
}

/// Two rectangles at the corners of 64 bits, whose gaps' squares sum past
/// 128 bits: the distance is the square root of the float nearest their
/// sum, as Python's ints sum them and its float rounds them once, 2^129.
#[test]
fn a_distance_past_128_bits_rounds_once() {
    let low = Rect::new(i64::MIN, i64::MIN, i64::MIN + 1, i64::MIN + 1);
    let high = Rect::new(i64::MAX - 1, i64::MAX - 1, i64::MAX, i64::MAX);
    assert_eq!(low.distance(&high), None);
    assert_eq!(distance(&low, &high), 2f64.powi(129).sqrt());
    let near = Rect::new(10, 0, 20, 5);
    assert_eq!(distance(&Rect::new(0, 0, 4, 1), &near), 6.0);
}

/// A rectangle turned over or a quarter whose edge's negation passes 64
/// bits: refused in the words of Python's `Rect`, of the edge 2^63
/// (OverflowError), commit f70c56c76.
#[test]
fn a_turn_past_64_bits_is_refused() {
    let low = Rect::new(0, i64::MIN, 10, 0);
    let words = "9223372036854775808: an edge past the 64 bits that a Rect holds";
    assert_eq!(
        Turn::Bottom.rect(&low),
        Err(Failure::Edge(words.to_string()))
    );
    let left = Rect::new(i64::MIN, 0, 0, 10);
    assert_eq!(
        Turn::Right.rect(&left.clone()),
        Ok(Rect::new(-10, i64::MIN, 0, 0))
    );
    assert_eq!(
        Turn::Left.rect(&Rect::new(-10, 0, 0, 10)),
        Ok(Rect::new(0, 0, 10, 10))
    );
    assert_eq!(
        Turn::Left.rect(&Rect::new(i64::MIN, 0, 0, 10)),
        Err(Failure::Edge(words.to_string()))
    );
    assert_eq!(Turn::Top.rect(&low), Ok(low));
    assert_eq!(
        Turn::Right.rect(&Rect::new(0, 0, 10, 20)),
        Ok(Rect::new(-20, 0, 0, 10))
    );
}

/// gf180mcuD's rules, as the build compiled its descriptor, which gives its
/// `thick_oxide` class the Dualgate marker.
fn gf180() -> Tech {
    use buffa::Message;
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = pdk_rust_proto::ledare::Pdk::decode_from_slice(&bytes).expect("it decodes");
    Tech::new(pdk).expect("its rules")
}

/// A part draws a row again at its class's view, and a tap or a ring's
/// column at the view under the MOSFET markers whose bands in its own
/// drawing cover it, as the rows drew them in a frame of a marked class;
/// the rules themselves for a class without markers, an unnamed one, and a
/// tap that no band covers whole. A subcell's part reads its bands in its
/// own frame, as it reads its taps.
#[test]
fn a_part_draws_again_at_the_view_that_drew_it() {
    let tech = gf180();
    let module = Module::default();
    let records = || Records {
        transistor_rows: &[],
        tap_rows: &[],
        guard_rings: &[],
        least_rows: &[],
        single_cuts: &[],
    };
    let band = Rect::new(-1000, -1000, 1000, 1000);
    let part = Part::of(
        &tech,
        &module,
        &[],
        records(),
        vec![
            ("dualgate", band),
            ("tap", Rect::new(-500, -760, 500, -400)),
        ],
        IDENTITY,
        (0, 0),
        "",
    );
    let inside = part
        .tap_view(&tech, &Rect::new(-500, -760, 500, -400))
        .expect("a view")
        .expect("under the band");
    assert_eq!(inside.markers(), ["dualgate"]);
    assert_eq!(inside.width("tap"), Ok(300));
    assert_eq!(inside.space("tap", Some("diff")), Ok(360));
    for outside in [Rect::new(1500, 0, 2000, 400), Rect::new(800, 0, 1200, 400)] {
        assert!(
            part.tap_view(&tech, &outside).expect("no view").is_none(),
            "{outside}"
        );
    }
    // A part of no band reads every tap at the rules themselves.
    let bare = Part::of(
        &tech,
        &module,
        &[],
        records(),
        vec![],
        IDENTITY,
        (0, 0),
        "x",
    );
    assert!(
        bare.tap_view(&tech, &Rect::new(-500, -760, 500, -400))
            .expect("none")
            .is_none()
    );

    let thick = Part::class_view(&tech, "thick_oxide")
        .expect("a view")
        .expect("of a class with markers");
    assert_eq!(thick.markers(), ["dualgate"]);
    assert_eq!(thick.uncontacted_nm(), 400);
    for unmarked in ["core", "", "no_such_class"] {
        assert!(
            Part::class_view(&tech, unmarked).expect("none").is_none(),
            "{unmarked}"
        );
    }
}
