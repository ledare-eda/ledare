// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's answers: every case of KLayout's that testdata/cornered.txtpb
//! records (cornered_update writes it through KLayout), each KLayout's
//! answer or, where exact arithmetic parts from KLayout's, a named
//! difference held to the exact answer (`EXACT`); corner_cases.py's cases at
//! sky130A's m1, by the kinds that connectivity_test.py holds them to; each
//! behaviour of the crate's doc; the boundaries of its arithmetic, the
//! distance itself and a unit either side, long edges, where doubles cancel,
//! and partial edges' ends a hair either side of a half; and coordinates at
//! the ends of 64 bits.

use buffa::Message;
use cornered_rust_proto::ledare::CorneredCases;
use cornered_rust_proto::ledare::cornered_case::Point as Recorded;

use super::*;

type Point = (i64, i64);

/// KLayout's answers, testdata/cornered.txtpb, which the build compiled.
fn klayout_answers() -> CorneredCases {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("CORNERED").expect("the answers' rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the answers' bytes");
    CorneredCases::decode_from_slice(&bytes).expect("the answers decode")
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A meeting of `kind` between the points `a` and `b`, in either order.
fn meeting(kind: Kind, a: Point, b: Point) -> Cornered {
    let along = |p: i64, q: i64| (i128::from(p) - i128::from(q)).unsigned_abs();
    let (dx, dy) = (along(a.0, b.0), along(a.1, b.1));
    let squared = dx * dx + dy * dy;
    Cornered {
        kind,
        squared,
        distance: python_distance(squared),
        first: a.min(b),
        second: a.max(b),
    }
}

fn space(a: Point, b: Point) -> Cornered {
    meeting(Kind::Space, a, b)
}

fn width(a: Point, b: Point) -> Cornered {
    meeting(Kind::Width, a, b)
}

/// A recorded case where the exact geometry and KLayout's arithmetic part:
/// its name, why, and the exact answer, KLayout's without the meetings that
/// it alone finds (`unfound`), with those that it alone misses
/// (`found`).
struct Exact {
    name: &'static str,
    why: &'static str,
    unfound: Vec<Cornered>,
    found: Vec<Cornered>,
}

/// Why KLayout's answer differs where it rounds a shield's crossing of a
/// side onto its crossing of the other.
const ROUNDED: &str = "KLayout rounds where an edge crosses one side that joins the pair's \
                       partial edges to the grid, onto its crossing of the other, and then \
                       reads the one point that the two sides share, which by the order of \
                       its scan doesn't shield; exactly, the edge meets the sides at two \
                       points, and shields the pair";

/// Each recorded case whose exact answer isn't KLayout's: of a stretch at
/// the distance on long edges, which KLayout's doubles find, and of a shield
/// whose two crossings KLayout rounds to one point.
fn exact() -> Vec<Exact> {
    vec![
        Exact {
            name: "long_edges_at_the_space",
            why: "the corners are 5 apart, 3 along and 4 across, at the space of 5, not under \
                  it; along edges 4 mm long KLayout's doubles cancel, find a stretch near \
                  enough, and round it to a point",
            unfound: vec![space((0, 0), (4, 3))],
            found: vec![],
        },
        // The edge from (6, 1) to (6, 2) meets the side from (6, 1) to (0,
        // 3) at its end and crosses the side from (7, 1) to (2, 3) at (6,
        // 7/5), which KLayout rounds to (6, 1); within 100 edges its scan
        // hands the pair over in the order that leaves it unshielded.
        Exact {
            name: "polygon_order",
            why: ROUNDED,
            unfound: vec![width((2, 3), (6, 1))],
            found: vec![],
        },
        // The same pair, edge and crossings, in a polygon of 100 edges.
        Exact {
            name: "a_hundred_edges",
            why: ROUNDED,
            unfound: vec![width((2, 3), (6, 1))],
            found: vec![],
        },
        // The edge from (10, 14) to (11, 14) meets the side from (9, 8) to
        // (11, 14) at its end and crosses the side from (9, 10) to (11, 15)
        // at (53/5, 14), which KLayout rounds to (11, 14).
        Exact {
            name: "hole_order_1",
            why: ROUNDED,
            unfound: vec![width((9, 10), (11, 14))],
            found: vec![],
        },
        // The edge from (4, 6) to (5, 6) meets the side from (3, 11) to (5,
        // 6) at its end and crosses the side from (3, 10) to (5, 5) at (23/5,
        // 6), which KLayout rounds to (5, 6).
        Exact {
            name: "hole_order_2",
            why: ROUNDED,
            unfound: vec![width((3, 10), (5, 6))],
            found: vec![],
        },
        // The edge from (5, 3) to (6, 3) meets the side from (4, 8) to (6,
        // 3) at its end and crosses the side from (4, 7) to (6, 2) at (28/5,
        // 3), which KLayout rounds to (6, 3).
        Exact {
            name: "left_turn_3",
            why: ROUNDED,
            unfound: vec![width((4, 7), (6, 3))],
            found: vec![],
        },
    ]
}

#[test]
fn every_recorded_case_as_klayout_answers_it_or_exactly() {
    let point = |p: Option<&Recorded>| {
        let p = p.expect("a meeting's point");
        (p.x, p.y)
    };
    let cases = klayout_answers().cases;
    assert_eq!(cases.len(), 50);
    let exact = exact();
    let mut wrong = Vec::new();
    for case in &cases {
        let rects: Vec<Rect> = case
            .rects
            .iter()
            .map(|r| rect(r.x0, r.y0, r.x1, r.y1))
            .collect();
        let klayout: Vec<Cornered> = case
            .meetings
            .iter()
            .map(|m| Cornered {
                kind: match m.kind.as_str() {
                    "space" => Kind::Space,
                    "width" => Kind::Width,
                    other => panic!("a meeting of kind {other:?}"),
                },
                squared: u128::from(m.squared),
                distance: m.distance,
                first: point(m.first.as_option()),
                second: point(m.second.as_option()),
            })
            .collect();
        let found = cornered(&rects, case.width, case.space);
        // Each meeting, its distance's bits among its fields, in order.
        match exact.iter().find(|e| e.name == case.name) {
            Some(e) => {
                for m in &e.unfound {
                    assert!(klayout.contains(m), "{}: KLayout's {klayout:?}", e.name);
                }
                for m in &e.found {
                    assert!(!klayout.contains(m), "{}: KLayout's {klayout:?}", e.name);
                }
                let mut answer: Vec<Cornered> = klayout
                    .iter()
                    .filter(|m| !e.unfound.contains(m))
                    .chain(&e.found)
                    .copied()
                    .collect();
                answer.sort();
                assert_ne!(answer, klayout, "{}: no difference, {}", e.name, e.why);
                if found != answer {
                    wrong.push(format!("{}: {found:?}, exactly {answer:?}", case.name));
                }
            }
            None => {
                if found != klayout {
                    wrong.push(format!("{}: {found:?}, KLayout's {klayout:?}", case.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    for e in &exact {
        assert!(
            cases.iter().any(|c| c.name == e.name),
            "{} is no recorded case",
            e.name
        );
    }
}

// corner_cases.py, each drawn from the layer's least space s and least
// width w, its shapes 6 w + 4 s across.

fn side(s: i64, w: i64) -> i64 {
    6 * w + 4 * s
}

/// `n`, at least 0, rounded down to a 5 nm grid step.
fn step(n: i64) -> i64 {
    n / 5 * 5
}

/// A at the origin and B up and right of it, their corners `dx` and `dy`
/// apart, joined through C above both and D left of A.
fn corner_apart(s: i64, w: i64, dx: i64, dy: i64) -> Vec<Rect> {
    let side = side(s, w);
    vec![
        rect(0, 0, side, side),
        rect(side + dx, side + dy, 2 * side + dx, 2 * side + dy),
        rect(0, 2 * side + dy, 2 * side + dx, 3 * side + dy),
        rect(-side, 0, 0, 3 * side + dy),
    ]
}

fn corner(s: i64, w: i64) -> Vec<Rect> {
    corner_apart(s, w, step(s / 2), step(s / 2))
}

fn corner_covered(s: i64, w: i64) -> Vec<Rect> {
    let (side, gap) = (side(s, w), step(s / 2));
    let mut rects = corner(s, w);
    rects.push(rect(side - w, side - w, side + gap + w, side + gap + w));
    rects
}

fn corner_in_line(s: i64, w: i64) -> Vec<Rect> {
    corner_apart(s, w, step(s / 2), 0)
}

fn corner_far(s: i64, w: i64) -> Vec<Rect> {
    corner_apart(s, w, step(3 * s / 4), step(3 * s / 4))
}

fn corner_touch(s: i64, w: i64) -> Vec<Rect> {
    corner_apart(s, w, 0, 0)
}

/// A at the origin and B up and right of it, overlapping it at its corner
/// by `across` and `up`.
fn overlapping(s: i64, w: i64, across: i64, up: i64) -> Vec<Rect> {
    let side = side(s, w);
    vec![
        rect(0, 0, side, side),
        rect(side - across, side - up, 2 * side - across, 2 * side - up),
    ]
}

fn neck(s: i64, w: i64) -> Vec<Rect> {
    overlapping(s, w, step(w / 2), step(w / 4))
}

fn neck_held(s: i64, w: i64) -> Vec<Rect> {
    let (side, across, up) = (side(s, w), step(w / 2), step(w / 4));
    let mut rects = neck(s, w);
    // In the notch above A, left of B, at its concave corner.
    rects.push(rect(side - across - w, side - up, side - across, side + w));
    rects
}

fn neck_moved(s: i64, w: i64) -> Vec<Rect> {
    let (side, across) = (side(s, w), step(w / 2));
    let (x, y) = (side - across, side);
    let mut rects = neck(s, w);
    // Over the concave corner where B's left edge meets A's top, by 5 nm.
    rects.push(rect(x + 5 - w, y + 5 - w, x + 5, y + 5));
    rects
}

fn neck_wide(s: i64, w: i64) -> Vec<Rect> {
    overlapping(s, w, w, w)
}

type Case = (&'static str, fn(i64, i64) -> Vec<Rect>, &'static [Kind]);

/// Each case and the kinds that the decks find it under.
const CASES: [Case; 9] = [
    ("corner", corner, &[Kind::Space]),
    ("corner_covered", corner_covered, &[]),
    ("corner_in_line", corner_in_line, &[Kind::Space]),
    ("corner_far", corner_far, &[]),
    ("corner_touch", corner_touch, &[Kind::Space, Kind::Width]),
    ("neck", neck, &[Kind::Width]),
    ("neck_held", neck_held, &[]),
    ("neck_moved", neck_moved, &[Kind::Width]),
    ("neck_wide", neck_wide, &[]),
];

// sky130A's m1: its least space and least width.
const M1_SPACE: i64 = 140;
const M1_WIDTH: i64 = 140;

#[test]
fn corners_and_necks_as_the_decks_read_them() {
    // connectivity_test.py's: each case once by each of its kinds.
    for (name, draw, kinds) in CASES {
        let found = cornered(&draw(M1_SPACE, M1_WIDTH), M1_WIDTH, M1_SPACE);
        let found: Vec<Kind> = found.iter().map(|m| m.kind).collect();
        assert_eq!(found, kinds, "{name}");
    }
}

#[test]
fn a_moved_neck_by_its_corners() {
    // 0.081 um apart at (1.33, 1.405) and (1.4, 1.365) um, as
    // connectivity_test.py names it.
    assert_eq!(
        cornered(&neck_moved(M1_SPACE, M1_WIDTH), M1_WIDTH, M1_SPACE),
        [width((1330, 1405), (1400, 1365))]
    );
}

#[test]
fn a_corner_gap_in_line_and_diagonal() {
    let a = rect(0, 0, 10, 10);
    assert_eq!(
        cornered(&[a, rect(13, 10, 20, 20)], 10, 10),
        [space((10, 10), (13, 10))]
    );
    assert_eq!(
        cornered(&[a, rect(13, 14, 20, 20)], 10, 10),
        [space((10, 10), (13, 14))]
    );
}

#[test]
fn a_meeting_is_under_the_distance_strictly() {
    // Corners 5 apart, 3 along and 4 across: found under 6, not at 5 nor
    // under 4; and so at 2^40 times the size, where the squares pass 2^80.
    for scale in [1, 1 << 40] {
        let gap = [
            rect(-10 * scale, -10 * scale, 0, 0),
            rect(3 * scale, 4 * scale, 13 * scale, 14 * scale),
        ];
        let found = [space((0, 0), (3 * scale, 4 * scale))];
        assert_eq!(cornered(&gap, 0, 6 * scale), found, "{scale}");
        assert_eq!(cornered(&gap, 0, 5 * scale + 1), found, "{scale}");
        assert_eq!(cornered(&gap, 0, 5 * scale), [], "{scale}");
        assert_eq!(cornered(&gap, 0, 5 * scale - 1), [], "{scale}");
        // A neck as near: its concave corners 3 along and 4 across.
        let neck = [
            rect(-10 * scale, -10 * scale, 3 * scale, 4 * scale),
            rect(0, 0, 13 * scale, 14 * scale),
        ];
        let found = [width((0, 4 * scale), (3 * scale, 0))];
        assert_eq!(cornered(&neck, 5 * scale + 1, 0), found, "{scale}");
        assert_eq!(cornered(&neck, 5 * scale, 0), [], "{scale}");
    }
    // Corners 5 along and 1 across, under a space of 6: each pair of edges
    // is 5 apart one way, a nm under the space.
    let a = rect(0, 0, 10, 10);
    assert_eq!(
        cornered(&[a, rect(15, 11, 25, 21)], 0, 6),
        [space((10, 10), (15, 11))]
    );
    assert_eq!(
        cornered(&[a, rect(15, 10, 25, 20)], 0, 6),
        [space((10, 10), (15, 10))]
    );
}

#[test]
fn a_neck_between_two_concave_corners() {
    assert_eq!(
        cornered(&[rect(0, 0, 10, 10), rect(7, 7, 20, 20)], 10, 10),
        [width((7, 10), (10, 7))]
    );
}

#[test]
fn metal_that_touches_itself_at_a_point() {
    // A width and a space of 0, each once though two pairs give it; and
    // under a width of 25 the ends across the polygon that the point makes.
    let touching = [rect(0, 0, 10, 10), rect(10, 10, 20, 20)];
    let point = (10, 10);
    assert_eq!(
        cornered(&touching, 10, 10),
        [space(point, point), width(point, point)]
    );
    assert_eq!(
        cornered(&touching, 25, 25),
        [
            space(point, point),
            width(point, point),
            width((0, 10), (20, 10)),
            width((10, 0), (10, 20)),
        ]
    );
    // Under a distance of 1, the point alone.
    assert_eq!(
        cornered(&touching, 1, 1),
        [space(point, point), width(point, point)]
    );
}

#[test]
fn an_edge_across_both_sides_shields_a_pair() {
    // A strip between the corners crosses both sides that join each pair's
    // partial edges: no meeting, nor any of the strip's, which faces each.
    let (a, b) = (rect(0, 0, 10, 10), rect(13, 13, 20, 20));
    assert_eq!(cornered(&[a, b], 10, 10), [space((10, 10), (13, 13))]);
    assert_eq!(cornered(&[a, rect(11, -5, 12, 30), b], 10, 10), []);
}

#[test]
fn a_rectangle_between_two_corners_needn_t_shield_them() {
    // The small square crosses the room between the corners, but none of
    // its edges crosses both of the sides that join their partial edges.
    let rects = [
        rect(0, 0, 10, 10),
        rect(11, 11, 15, 15),
        rect(16, 16, 26, 26),
    ];
    assert_eq!(
        cornered(&rects, 10, 10),
        [
            space((10, 10), (11, 11)),
            space((15, 15), (16, 16)),
            space((10, 10), (16, 16)),
        ]
    );
}

#[test]
fn an_edge_that_leaves_a_corner_of_the_room_shields_where_it_crosses_the_other_side() {
    // A C: up the left, its top from (-1, 7) to (2, 7), whose corner (2, 7)
    // meets the arm's corner (5, 3) under a width of 7, r = √33 rounded to
    // 6. The partial edges run from -1 to 2 and from 5 to 8, the sides
    // from (-1, 7) to (5, 3) and from (2, 7) to (8, 3). The bar's right
    // edge leaves the corner (2, 7) down into the room and crosses the
    // other side at (2, 5): two points, a shield. The arm's left edge meets
    // one side at its corner (5, 3) and stops below the other, at (5, 5).
    let c = |bar_bottom: i64| {
        [
            rect(-1, 0, 0, 7),
            rect(0, bar_bottom, 2, 7),
            rect(-1, 0, 20, 1),
            rect(5, 3, 20, 4),
            rect(19, 1, 20, 3),
        ]
    };
    assert_eq!(cornered(&c(0), 7, 0), []);
    // A shorter bar, from y = 6: its edge ends above the other side, and
    // the pair meets.
    assert_eq!(cornered(&c(6), 7, 0), [width((2, 7), (5, 3))]);
}

#[test]
fn partial_edges_of_a_point_join_at_their_corners() {
    // A neck 2 along and 2 across under a width of 3: r = √5 rounds to 2,
    // the gap, and each partial edge is its corner, a side the diagonal
    // between them, which no stretch crosses; the edges that leave the
    // corners leave the room.
    let neck = [rect(0, 0, 10, 10), rect(8, 8, 20, 20)];
    assert_eq!(cornered(&neck, 3, 0), [width((8, 10), (10, 8))]);
}

#[test]
fn edges_that_face_each_other_meet_at_no_corner() {
    let a = rect(0, 0, 10, 10);
    for b in [
        rect(13, 0, 20, 10),
        rect(13, 5, 20, 15),
        rect(13, -5, 20, 5),
    ] {
        assert_eq!(cornered(&[a, b], 10, 10), [], "{b:?}");
    }
}

#[test]
fn perpendicular_edges_never_pair() {
    // An L's concave corner, and a square diagonally off it, whose edges
    // face the L's.
    let l = [rect(0, 0, 30, 10), rect(0, 0, 10, 30)];
    assert_eq!(cornered(&l, 10, 10), []);
    assert_eq!(cornered(&[l[0], l[1], rect(13, 13, 30, 30)], 10, 10), []);
}

#[test]
fn space_cuts_the_boundary_where_it_leaves_a_rectangle() {
    // The merged bottom edge faces the square above along 10 nm, but where
    // the left rectangle's top ends against it, it is a corner.
    let above = rect(10, 13, 20, 20);
    assert_eq!(
        cornered(&[rect(0, 0, 10, 10), rect(10, 0, 20, 10), above], 10, 10),
        [space((10, 10), (10, 13))]
    );
    assert_eq!(cornered(&[rect(0, 0, 20, 10), above], 10, 10), []);
}

#[test]
fn space_pairs_a_rectangle_s_own_stretches_with_the_rest_alone() {
    // The left rectangle's right edge, from (4, 8) up, and the block's left
    // edge below (6, 8), where the upper rectangle's edge on that line
    // starts, meet at a corner in the upper one's merge, which cuts the line
    // there; but neither is on it, and in the merge of each rectangle that
    // holds one, the other runs on past (4, 8), facing it: none, as KLayout
    // finds.
    let rects = [rect(3, 8, 4, 15), rect(6, 8, 12, 12), rect(6, 4, 12, 11)];
    assert_eq!(cornered(&rects, 9, 9), []);
}

#[test]
fn a_rectangle_s_merge_keeps_its_boundary_past_both_its_corners() {
    // The narrow rectangle's right edge, up to (2, 6), and the small
    // square's left edge, from (6, 8), meet 2 along and 4 across, under a
    // space of 6. In the square's merge, its bottom's line runs on left of
    // its corner (6, 6), along the strip's and the block's bottoms to (2, 6),
    // which crosses the room between the two and shields them, as it does in
    // the narrow one's merge: no space, as KLayout finds.
    let rects = [
        rect(1, 4, 2, 8),
        rect(6, 6, 7, 9),
        rect(3, 6, 6, 8),
        rect(0, 6, 5, 11),
    ];
    assert_eq!(
        cornered(&rects, 7, 6),
        [
            width((0, 6), (2, 6)),
            width((1, 6), (5, 8)),
            width((1, 6), (7, 6)),
        ]
    );
}

#[test]
fn a_side_along_a_stretch_meets_it_on_its_line_alone() {
    // A side that runs along the stretch's direction, as where the partial
    // edges lie on one line: met where their spans meet, on one line.
    let stretch = Crossing {
        parallel: true,
        line: 5,
        low: 0,
        high: 10,
    };
    let along = |v: i128, from: i128, to: i128| Side {
        from: (from, v),
        to: (to, v),
    };
    assert!(stretch.meets(&along(5, 10, 20)));
    assert!(stretch.meets(&along(5, -5, 3)));
    assert!(!stretch.meets(&along(5, 11, 20)));
    assert!(!stretch.meets(&along(4, 0, 10)));
    assert!(!stretch.meets(&along(6, 0, 10)));
}

#[test]
fn width_pairs_the_edges_of_one_polygon_alone() {
    // The bottom of one square and the top of another up and right of it
    // face each other with each on the other's metal's side, 3 along and 20
    // across, under a width of 25, and nothing between them crosses both
    // sides; but as two polygons they don't pair. Joined into one, far off
    // round the right, they do.
    let (low, high) = (rect(0, 0, 10, 10), rect(13, 13, 20, 20));
    let corners = width((10, 0), (13, 20));
    assert_eq!(cornered(&[low, high], 25, 0), []);
    let joined = [
        low,
        high,
        rect(20, 13, 30, 40),
        rect(-20, 40, 30, 50),
        rect(-20, -20, 0, 50),
    ];
    assert_eq!(cornered(&joined, 25, 0), [corners]);
}

#[test]
fn a_polygon_s_order_decides_nothing() {
    // KLayout's polygon of 18 edges whose pair (2, 3) to (6, 1) its edge
    // from (6, 1) to (6, 2) shields only where its scanner hands it the
    // pair from the pair's right edge, as past 100 edges: that edge meets
    // one side at (6, 1) and the other at (6, 7/5), two points, which
    // shield it whatever the order.
    let scanned = vec![
        rect(7, 0, 8, 6),
        rect(1, 4, 8, 8),
        rect(2, 0, 4, 6),
        rect(0, 0, 2, 3),
        rect(4, 2, 8, 4),
        rect(6, 1, 8, 2),
        rect(8, 6, 20, 7),
    ];
    let found = [
        width((8, 6), (8, 8)),
        width((2, 3), (4, 2)),
        width((1, 4), (4, 2)),
        width((6, 2), (8, 7)),
    ];
    assert_eq!(cornered(&scanned, 6, 1), found);
    // Past 100 edges, with a comb of 30 teeth far to the right, the same.
    let mut combed = scanned.clone();
    combed.push(rect(20, 6, 200, 8));
    combed.extend((0..30).map(|k| rect(22 + 6 * k, 8, 24 + 6 * k, 12)));
    let near: Vec<Cornered> = cornered(&combed, 6, 1)
        .into_iter()
        .filter(|m| m.first.0 < 10)
        .collect();
    assert_eq!(near, found);
}

#[test]
fn the_answer_is_the_same_in_any_order() {
    // The rectangles reversed and rotated: the same meetings.
    let rects = [
        rect(7, 0, 8, 6),
        rect(1, 4, 8, 8),
        rect(2, 0, 4, 6),
        rect(0, 0, 2, 3),
        rect(4, 2, 8, 4),
        rect(6, 1, 8, 2),
        rect(8, 6, 20, 7),
        rect(11, -5, 12, 30),
        rect(13, 13, 20, 20),
    ];
    let found = cornered(&rects, 6, 4);
    assert!(!found.is_empty());
    let mut turned = rects.to_vec();
    for k in 0..rects.len() {
        turned.rotate_left(1);
        assert_eq!(cornered(&turned, 6, 4), found, "{k}");
    }
    turned.reverse();
    assert_eq!(cornered(&turned, 6, 4), found);
}

#[test]
fn long_edges_meet_exactly() {
    // Corners 5 apart along edges 4 mm long, at the space of 5, not under
    // it: none, where KLayout's doubles cancel and find one
    // (`long_edges_at_the_space`); and a nm nearer, under it, one.
    let at = [rect(-10, -4_000_000, 0, 0), rect(4, 3, 10, 4_000_003)];
    assert_eq!(cornered(&at, 0, 5), []);
    let nearer = [rect(-10, -4_000_000, 0, 0), rect(4, 2, 10, 4_000_002)];
    assert_eq!(cornered(&nearer, 0, 5), [space((0, 0), (4, 2))]);
    // A nm past the space, 47² + 1 apart along edges 2^29 long, which
    // KLayout's doubles find too: none.
    let past = [
        rect(-10, -(1 << 29), 0, 0),
        rect(41, 23, 51, (1 << 29) + 23),
    ];
    assert_eq!(cornered(&past, 0, 47), []);
    assert_eq!(cornered(&past, 0, 48), [space((0, 0), (41, 23))]);
    // Edges 2^28 long a nm apart, under a space of 2, which KLayout's
    // doubles lose as |q|² - d² cancels against the edge's square: one.
    let lost = [rect(-10, -(1 << 28), 0, 0), rect(1, 0, 11, 1 << 28)];
    assert_eq!(cornered(&lost, 2, 2), [space((0, 0), (1, 0))]);
}

#[test]
fn a_partial_edge_shorter_than_klayout_s_tolerance_is_kept() {
    // Corners 1000 along and 4900 across, under a space of 5001, whose
    // square is theirs and 1 more: of each pair of edges, the stretch
    // nearer than the space runs √(1000² + 1) - 1000 or √(4900² + 1) - 4900
    // past the corner, under a 1000th of a nm, less than 1e-10 of edges 10
    // mm long, which KLayout drops. Each partial edge is its corner, as r
    // rounds to the gap: a meeting.
    let long = 10_000_000;
    let rects = [
        rect(-long, -long, 0, 0),
        rect(1000, 4900, 1000 + long, 4900 + long),
    ];
    assert_eq!(5001 * 5001, 1000 * 1000 + 4900 * 4900 + 1);
    assert_eq!(cornered(&rects, 0, 5001), [space((0, 0), (1000, 4900))]);
}

/// The shapes of `rounded_half`: A's top and B's bottom, `offset` apart and
/// a nm along, a space pair whose partial edges' far ends are k plus a hair
/// under or over a half past their corners; and a strip just under B, from
/// far left to x = k, which crosses both sides only where the far end of
/// B's partial edge is at k, rounded down.
fn rounded_half_case(k: i64, offset: i64) -> Vec<Rect> {
    let far = 2 * k + 10;
    vec![
        rect(-far, -10, 0, 0),
        rect(1, offset, far, offset + 10),
        rect(-far, offset - 2, k, offset - 1),
    ]
}

#[test]
fn a_partial_edge_s_end_a_hair_from_a_half_rounds_exactly() {
    // k = 2^28. d² - offset² = k² + k: r = √(k² + k) = k + 1/2 - 2^-31 or
    // so, which as a double is k + 1/2 exactly, but rounds down, to k: the
    // strip under B reaches the side, which shields the pair.
    let k: i64 = 1 << 28;
    let squares = |d: i64, offset: i64| i128::from(d).pow(2) - i128::from(offset).pow(2);
    let n = k * k + k;
    let (d, offset) = (n / 4 + 1, n / 4 - 1);
    assert_eq!(squares(d, offset), i128::from(n));
    assert_eq!((n as f64).sqrt(), k as f64 + 0.5);
    assert_eq!(rounded_root(n as u128), k as u128);
    let pair = space((0, 0), (1, offset));
    assert!(!cornered(&rounded_half_case(k, offset), 0, d).contains(&pair));
    // d² - offset² = k² + k + 1: r = k + 1/2 + 3·2^-31 or so, up, to k + 1:
    // the side ends past the strip, which crosses only the other.
    let n = k * k + k + 1;
    let (d, offset) = ((n + 1) / 2, (n - 1) / 2);
    assert_eq!(squares(d, offset), i128::from(n));
    assert_eq!(rounded_root(n as u128), k as u128 + 1);
    let pair = space((0, 0), (1, offset));
    assert!(cornered(&rounded_half_case(k, offset), 0, d).contains(&pair));
}

/// `rects` mirrored about x = 0.
fn mirrored(rects: &[Rect]) -> Vec<Rect> {
    rects
        .iter()
        .map(|r| rect(-r.x1, r.y0, -r.x0, r.y1))
        .collect()
}

#[test]
fn a_partial_edge_s_low_end_a_hair_from_a_half_rounds_exactly() {
    // `a_partial_edge_s_end_a_hair_from_a_half_rounds_exactly` mirrored,
    // so that the end that the rounding moves is a partial edge's low end.
    let k: i64 = 1 << 28;
    let n = k * k + k;
    let (d, offset) = (n / 4 + 1, n / 4 - 1);
    let pair = space((0, 0), (-1, offset));
    assert!(!cornered(&mirrored(&rounded_half_case(k, offset)), 0, d).contains(&pair));
    let n = k * k + k + 1;
    let (d, offset) = ((n + 1) / 2, (n - 1) / 2);
    let pair = space((0, 0), (-1, offset));
    assert!(cornered(&mirrored(&rounded_half_case(k, offset)), 0, d).contains(&pair));
}

#[test]
fn roots_round_to_the_nearest_whole_number() {
    for s in [0u128, 1, 2, 3, 1000, 1 << 28, (1 << 61) - 1, 1 << 61] {
        // (s ± 1/2)² is never whole: below s² + s rounds to s, past it to
        // s + 1.
        assert_eq!(rounded_root(s * s), s);
        assert_eq!(rounded_root(s * s + s), s);
        assert_eq!(rounded_root(s * s + s + 1), s + 1);
        if s > 0 {
            assert_eq!(rounded_root(s * s - s), s - 1, "{s}");
            assert_eq!(rounded_root(s * s - s + 1), s, "{s}");
        }
    }
}

#[test]
fn the_distance_is_a_correctly_rounded_root() {
    // math.sqrt (3541), where glibc's 3541.0 ** 0.5 is a bit above it.
    assert_eq!(python_distance(3541).to_bits(), 0x404D_C0CE_8294_0F72);
    let gap = [rect(0, 0, 10, 10), rect(35, 64, 45, 74)];
    let found = cornered(&gap, 0, 60);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].distance.to_bits(), 0x404D_C0CE_8294_0F72);
}

#[test]
fn meetings_break_float_distance_ties_by_their_first_points() {
    // 2^26 nm apart, the squares 2^52 + 1 and 2^52 have one float distance:
    // Python orders them by their first points, the greater square first.
    let far = 1 << 26;
    let rects = [
        rect(0, 0, 10, 10),
        rect(far + 10, 10, far + 20, 20),
        rect(-far - 10, -11, -far, -1),
    ];
    let found = cornered(&rects, 0, far + 1);
    assert_eq!(
        found,
        [space((-far, -1), (0, 0)), space((10, 10), (far + 10, 10))]
    );
    assert_eq!(found[0].distance, found[1].distance);
    assert!(found[0].squared > found[1].squared);
}

/// The most nodes that `polygons` may visit for `rects`, where it visits
/// a few for each level of its tree with each rectangle: 12 for each
/// rectangle and each level of a tree of 2 m - 1 units, m the distinct ys.
fn visits_bound(rects: &[Rect]) -> usize {
    let mut ys: Vec<i64> = rects.iter().flat_map(|r| [r.y0, r.y1]).collect();
    ys.sort_unstable();
    ys.dedup();
    let levels = (2 * ys.len() - 1).next_power_of_two().trailing_zeros() as usize;
    12 * rects.len() * levels
}

#[test]
fn polygons_of_dense_overlaps_visit_by_levels_not_pairs() {
    // 20,000 nested squares, every pair overlapping: one polygon, in a few
    // visits a square for each of the tree's 17 levels, 2.9 million, where
    // a check of pairs takes n² / 2, 200 million. And a grid of 100 bars
    // along x and 100 along y, each crossing all of the others, whose merge
    // has 99² holes: one polygon, as few for each.
    let nested: Vec<Rect> = (1..=20_000).map(|k| rect(-k, -k, k, k)).collect();
    let (groups, visits) = polygons(&nested);
    assert_eq!(groups.len(), 1);
    assert!(visits <= visits_bound(&nested), "{visits}");
    assert!(visits_bound(&nested) < nested.len() * nested.len() / 20);
    let mut grid: Vec<Rect> = (0..100)
        .map(|k| rect(0, 10 * k, 1000, 10 * k + 5))
        .collect();
    grid.extend((0..100).map(|k| rect(10 * k, 0, 10 * k + 5, 1000)));
    let (groups, visits) = polygons(&grid);
    assert_eq!(groups.len(), 1);
    assert!(visits <= visits_bound(&grid), "{visits}");
    // A comb of 1,000 long stripes, crossed by 1,000 tall bars in turn, and
    // between each two a new stripe that meets neither: each bar joins all
    // the stripes, as few visits each, where it would gather them all anew
    // without the nodes saying their polygons.
    let n = 1_000;
    let far = 20 * n;
    let mut comb: Vec<Rect> = (0..n).map(|j| rect(0, 10 * j, far, 10 * j + 5)).collect();
    for i in 0..n {
        comb.push(rect(10 * i + 1, 0, 10 * i + 2, 10 * n));
        if i + 1 < n {
            comb.push(rect(10 * i + 5, 10 * i + 6, far, 10 * i + 8));
        }
    }
    let (groups, visits) = polygons(&comb);
    assert_eq!(groups.len(), 1);
    assert!(visits <= visits_bound(&comb), "{visits}");
    // And the width check of the nested squares, which merge into one: none,
    // within seconds where pairs took over 2 s at -c opt.
    let started = std::time::Instant::now();
    assert_eq!(cornered(&nested, 14, 0), []);
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
}

/// The polygons of `rects` by every pair that meets, at a corner too.
fn polygons_by_pairs(rects: &[Rect]) -> Vec<Vec<usize>> {
    let mut sets = Sets::new(rects.len());
    for (i, a) in rects.iter().enumerate() {
        for (j, b) in rects.iter().enumerate().skip(i + 1) {
            if a.meets(b) {
                sets.join(i, j);
            }
        }
    }
    sets.groups()
}

#[test]
fn polygons_as_every_pair_that_meets_joins_them() {
    // 20,000 seeded sets of 2 to 12 rectangles on a small grid, which meet
    // at corners and along edges and come and go along x: the polygons of
    // every pair that meets.
    let mut seed: u64 = 1;
    let mut draw = |n: u64| {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((seed >> 33) % n) as i64
    };
    for case in 0..20_000 {
        let count = 2 + draw(11);
        let rects: Vec<Rect> = (0..count)
            .map(|_| {
                let (x, y) = (draw(12), draw(12));
                rect(x, y, x + 1 + draw(6), y + 1 + draw(6))
            })
            .collect();
        assert_eq!(
            polygons(&rects).0,
            polygons_by_pairs(&rects),
            "{case}: {rects:?}"
        );
    }
    // A node said a polygon while a tall rectangle stood over it all, which
    // a stripe below kept; the tall one gone, another stripe comes that
    // meets neither, and then a bar over all three joins it to the rest.
    let rects = [
        rect(0, 0, 10, 100),
        rect(5, 0, 40, 10),
        rect(20, 50, 40, 60),
        rect(30, 0, 40, 100),
    ];
    assert_eq!(polygons(&rects).0, [vec![0, 1, 2, 3]]);
}

#[test]
fn polygons_join_at_a_corner_and_part_across_a_gap() {
    // Squares that meet at a corner alone are one polygon; a nm apart, two;
    // and one that ends where another starts, along a line, one; a
    // rectangle that bridges two blocks of the sweep joins them.
    let groups = |rects: &[Rect]| polygons(rects).0;
    assert_eq!(
        groups(&[rect(0, 0, 10, 10), rect(10, 10, 20, 20)]),
        [vec![0, 1]]
    );
    assert_eq!(
        groups(&[rect(0, 0, 10, 10), rect(11, 10, 20, 20)]),
        [vec![0], vec![1]]
    );
    assert_eq!(
        groups(&[rect(0, 0, 10, 10), rect(10, 0, 20, 5)]),
        [vec![0, 1]]
    );
    assert_eq!(
        groups(&[
            rect(0, 0, 10, 4),
            rect(0, 6, 10, 10),
            rect(20, 0, 30, 10),
            rect(5, 3, 25, 7),
        ]),
        [vec![0, 1, 2, 3]]
    );
    // A tall rectangle that ends leaves two blocks behind it, apart: what
    // starts past it joins one of them alone.
    assert_eq!(
        groups(&[
            rect(0, 0, 10, 30),
            rect(5, 0, 20, 10),
            rect(5, 20, 20, 30),
            rect(20, 0, 30, 5),
        ]),
        [vec![0, 1, 2, 3]]
    );
    assert_eq!(
        groups(&[rect(0, 0, 10, 30), rect(5, 0, 20, 10), rect(21, 20, 30, 30)]),
        [vec![0, 1], vec![2]]
    );
}

#[test]
fn nothing_and_one_rectangle_meet_nothing() {
    assert_eq!(cornered(&[], 10, 10), []);
    assert_eq!(cornered(&[rect(0, 0, 10, 10)], 100, 100), []);
    // Nor rectangles that merge into one.
    let one = [rect(0, 0, 10, 10), rect(0, 0, 10, 10), rect(2, 2, 5, 10)];
    assert_eq!(cornered(&one, 100, 100), []);
}

#[test]
fn an_empty_rectangle_covers_nothing() {
    let touching = [rect(0, 0, 10, 10), rect(10, 10, 20, 20)];
    // One of no width, and one inverted, which no `Rect` holds once made.
    for empty in [(5, 5, 5, 15), (15, 5, 5, 15)] {
        let mut with = touching.to_vec();
        with.push(Rect {
            x0: empty.0,
            y0: empty.1,
            x1: empty.2,
            y1: empty.3,
        });
        assert_eq!(cornered(&with, 10, 10), cornered(&touching, 10, 10));
    }
}

#[test]
fn a_rule_of_no_distance_finds_nothing() {
    let touching = [rect(0, 0, 10, 10), rect(10, 10, 20, 20)];
    assert_eq!(cornered(&touching, 0, 10), [space((10, 10), (10, 10))]);
    assert_eq!(cornered(&touching, 10, 0), [width((10, 10), (10, 10))]);
}

#[test]
#[should_panic(expected = "below 0")]
fn a_negative_distance_panics() {
    // As the decks' checks refuse it.
    cornered(&[rect(0, 0, 10, 10)], -1, 10);
}

#[test]
fn corners_at_the_ends_of_64_bits() {
    // A diagonal gap and a neck at either end, and a gap at the end of a
    // rectangle as long as 64 bits allow, whose far ends the shield test
    // reads.
    for base in [i64::MAX - 100, i64::MIN] {
        let at = |x: i64, y: i64| (base + x, base + y);
        let gap = [
            rect(base, base, base + 10, base + 10),
            rect(base + 13, base + 14, base + 20, base + 20),
        ];
        assert_eq!(cornered(&gap, 10, 10), [space(at(10, 10), at(13, 14))]);
        let neck = [
            rect(base, base, base + 10, base + 10),
            rect(base + 7, base + 7, base + 20, base + 20),
        ];
        assert_eq!(cornered(&neck, 10, 10), [width(at(7, 10), at(10, 7))]);
    }
    let long = [
        rect(i64::MIN, 0, i64::MAX - 20, 10),
        rect(i64::MAX - 17, 14, i64::MAX, 20),
    ];
    assert_eq!(
        cornered(&long, 10, 10),
        [space((i64::MAX - 20, 10), (i64::MAX - 17, 14))]
    );
    let necked = [
        rect(i64::MIN, 0, i64::MAX - 10, 10),
        rect(i64::MAX - 13, 7, i64::MAX, 20),
    ];
    assert_eq!(
        cornered(&necked, 10, 10),
        [width((i64::MAX - 13, 10), (i64::MAX - 10, 7))]
    );
    // A strip as long as 64 bits across the room shields, its ends 2^64
    // from the sides.
    let shielded = [
        rect(0, 0, 10, 10),
        rect(11, i64::MIN, 12, i64::MAX),
        rect(13, 13, 20, 20),
    ];
    assert_eq!(cornered(&shielded, 0, 10), []);
}

#[test]
fn corners_within_the_space_of_klayout_s_limits() {
    // Corners 5 apart, at x = -2^31 and within 6 of 2^31 - 1, under a space
    // of 6: found, where KLayout's space check, whose box grown by the space
    // passes its 32 bits, finds none until both move 6 nm in; and across a
    // neck at -2^31, under a width of 6, which KLayout finds too.
    let low = i64::from(i32::MIN);
    for x in [low, low + 6] {
        let gap = [rect(x, 0, x + 10, 10), rect(x + 13, 14, x + 20, 20)];
        assert_eq!(cornered(&gap, 0, 6), [space((x + 10, 10), (x + 13, 14))]);
    }
    let x = i64::from(i32::MAX) - 20;
    let gap = [rect(x, 0, x + 10, 10), rect(x + 13, 14, x + 20, 20)];
    assert_eq!(cornered(&gap, 0, 6), [space((x + 10, 10), (x + 13, 14))]);
    let neck = [rect(low, 0, low + 10, 10), rect(low + 7, 7, low + 20, 20)];
    assert_eq!(cornered(&neck, 6, 0), [width((low + 7, 10), (low + 10, 7))]);
}

#[test]
fn corners_at_the_largest_distance() {
    // 2^60 apart along each axis, under a space of 2^61; and a neck as
    // far apart, under a width of 2^61.
    let far = 1 << 60;
    let rects = [rect(0, 0, 10, 10), rect(far, far, far + 10, far + 10)];
    assert_eq!(
        cornered(&rects, MAX_DISTANCE, MAX_DISTANCE),
        [space((10, 10), (far, far))]
    );
    let neck = [rect(-far, -far, far, far), rect(0, 0, 2 * far, 2 * far)];
    assert_eq!(
        cornered(&neck, MAX_DISTANCE, 0),
        [width((0, far), (far, 0))]
    );
}

#[test]
#[should_panic(expected = "or past 2^61")]
fn a_distance_past_the_largest_panics() {
    cornered(&[rect(0, 0, 10, 10)], 10, MAX_DISTANCE + 1);
}

#[test]
fn space_sorts_before_width() {
    assert!(Kind::Space < Kind::Width);
}

#[test]
fn distances_order_as_ieee_754_s_total_order() {
    // Values that differ in their distance alone, which a caller can build
    // though `cornered` makes none but roots: -0.0 before +0.0, and the
    // NaNs at the ends by their signs, as `f64::total_cmp` orders them.
    let at = |distance: f64| Cornered {
        distance,
        ..space((0, 0), (0, 0))
    };
    assert!(at(-0.0) < at(0.0));
    let mut meetings = [
        at(f64::NAN),
        at(0.0),
        at(-0.0),
        at(-f64::NAN),
        at(f64::INFINITY),
        at(1.0),
    ];
    meetings.sort();
    let order: Vec<u64> = meetings.iter().map(|m| m.distance.to_bits()).collect();
    let total: Vec<u64> = [-f64::NAN, -0.0, 0.0, 1.0, f64::INFINITY, f64::NAN]
        .iter()
        .map(|d| d.to_bits())
        .collect();
    assert_eq!(order, total);
}

#[test]
fn equal_meetings_order_equal() {
    // Values that differ in their distance alone aren't equal, and don't
    // order equal; a set keeps both. Equal values order equal.
    let five = space((0, 0), (3, 4));
    let six = Cornered {
        distance: 6.0,
        ..five
    };
    let pairs = [
        (five, five),
        (five, six),
        (six, five),
        (five, space((0, 0), (4, 3))),
        (five, width((0, 0), (3, 4))),
        (
            space((0, 0), (0, 0)),
            Cornered {
                distance: -0.0,
                ..space((0, 0), (0, 0))
            },
        ),
    ];
    for (a, b) in pairs {
        assert_eq!(
            a == b,
            a.cmp(&b) == std::cmp::Ordering::Equal,
            "{a:?} {b:?}"
        );
        assert_eq!(a.partial_cmp(&b), Some(a.cmp(&b)));
    }
    assert_ne!(five, six);
    assert_eq!(std::collections::BTreeSet::from([five, six, five]).len(), 2);
}
