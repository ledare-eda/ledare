//! Where the merged metal meets itself corner to corner, as KLayout
//! 0.30.12's width and space checks find it: every case of KLayout's
//! answers (testdata/cornered.txtpb, which cornered_update writes through
//! connectivity.py's `cornered`); corner_cases.py's cases at sky130A's m1, by
//! the kinds that connectivity_test.py holds them to; each behaviour of the
//! crate's doc, each meeting as KLayout reports it; and the cases at the ends
//! of 64 bits, past KLayout's 32, moved from ones that it reports.

use buffa::Message;
use cornered_rust_proto::ledare::CorneredCases;
use cornered_rust_proto::ledare::cornered_case::Point as Recorded;

use super::*;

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

#[test]
fn every_case_as_klayout_answers_it() {
    let point = |p: Option<&Recorded>| {
        let p = p.expect("a meeting's point");
        (p.x, p.y)
    };
    let cases = klayout_answers().cases;
    assert!(!cases.is_empty());
    for case in &cases {
        let rects: Vec<Rect> = case
            .rects
            .iter()
            .map(|r| rect(r.x0, r.y0, r.x1, r.y1))
            .collect();
        let meetings: Vec<Cornered> = case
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
        // Each meeting, its distance's bits among its fields, in order.
        assert_eq!(
            cornered(&rects, case.width, case.space),
            meetings,
            "{}",
            case.name
        );
    }
}

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A meeting of `kind` between the points `a` and `b`, in either order.
fn meeting(kind: Kind, a: Point, b: Point) -> Cornered {
    let dx = (i128::from(a.0) - i128::from(b.0)).unsigned_abs();
    let dy = (i128::from(a.1) - i128::from(b.1)).unsigned_abs();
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
    let diagonal = [a, rect(13, 14, 20, 20)];
    assert_eq!(cornered(&diagonal, 10, 10), [space((10, 10), (13, 14))]);
    // The distance must be under the space: 5 apart, under 6, not 5.
    assert_eq!(cornered(&diagonal, 10, 6), [space((10, 10), (13, 14))]);
    assert_eq!(cornered(&diagonal, 10, 5), []);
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
    // The small square crosses the space between the corners, but none of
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

/// A polygon whose pair (2, 3) to (6, 1) the edge from (6, 1) up to (6, 2)
/// shields only when the scanner hands it the pair from its right edge:
/// the edge's lower end is on one side that joins the partial edges, and
/// it crosses the other two fifths of a unit up, which rounds to that end.
fn scanned() -> Vec<Rect> {
    vec![
        rect(7, 0, 8, 6),
        rect(1, 4, 8, 8),
        rect(2, 0, 4, 6),
        rect(0, 0, 2, 3),
        rect(4, 2, 8, 4),
        rect(6, 1, 8, 2),
        rect(8, 6, 20, 7),
    ]
}

#[test]
fn a_polygon_s_pairs_in_its_own_order() {
    // 18 edges: the hull's order, which hands it from the left edge.
    assert_eq!(
        cornered(&scanned(), 6, 1),
        [
            width((8, 6), (8, 8)),
            width((2, 3), (4, 2)),
            width((1, 4), (4, 2)),
            width((2, 3), (6, 1)),
            width((6, 2), (8, 7)),
        ]
    );
}

#[test]
fn a_polygon_past_a_hundred_edges_pairs_right_to_left() {
    // A comb of 30 teeth far to the right: 140 edges, which the scanner
    // sweeps, handing each pair from its edge further right.
    let mut rects = scanned();
    rects.push(rect(20, 6, 200, 8));
    rects.extend((0..30).map(|k| rect(22 + 6 * k, 8, 24 + 6 * k, 12)));
    let near: Vec<Cornered> = cornered(&rects, 6, 1)
        .into_iter()
        .filter(|m| m.first.0 < 10)
        .collect();
    assert_eq!(
        near,
        [
            width((8, 6), (8, 8)),
            width((2, 3), (4, 2)),
            width((1, 4), (4, 2)),
            width((6, 2), (8, 7)),
        ]
    );
}

#[test]
fn a_polygon_of_a_hundred_edges_pairs_in_its_own_order() {
    // 20 teeth: 100 edges, the scanner's threshold, which it still hands
    // over in the hull's order, as the polygon of 18 edges.
    let mut rects = scanned();
    rects.push(rect(20, 6, 150, 8));
    rects.extend((0..20).map(|k| rect(22 + 6 * k, 8, 24 + 6 * k, 12)));
    let near = cornered(&rects, 6, 1);
    assert!(near.contains(&width((2, 3), (6, 1))));
}

#[test]
fn long_edges_at_the_space_as_klayout_s_doubles_find_them() {
    // The corners are 5 apart, at the space, not under it; but along edges
    // 4 mm long KLayout's doubles cancel, find a stretch near enough and
    // round it to a point, as the decks would.
    let rects = [rect(-10, -4_000_000, 0, 0), rect(4, 3, 10, 4_000_003)];
    assert_eq!(cornered(&rects, 0, 5), [space((0, 0), (4, 3))]);
    // A hundred times shorter, they don't.
    let short = [rect(-10, -40_000, 0, 0), rect(4, 3, 10, 40_003)];
    assert_eq!(cornered(&short, 0, 5), []);
}

#[test]
fn the_distance_is_a_correctly_rounded_root() {
    // math.sqrt (3541), where glibc's 3541.0 ** 0.5 is a bit above it.
    assert_eq!(python_distance(3541).to_bits(), 0x404D_C0CE_8294_0F72);
    let gap = [rect(0, 0, 10, 10), rect(35, 64, 45, 74)];
    let (found,) = <[Cornered; 1]>::try_from(cornered(&gap, 0, 60))
        .map(|[m]| (m,))
        .expect("one meeting");
    assert_eq!(found.distance.to_bits(), 0x404D_C0CE_8294_0F72);
}

#[test]
fn meetings_in_python_s_order_by_float_distance() {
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

#[test]
fn nothing_and_one_rectangle_meet_nothing() {
    assert_eq!(cornered(&[], 10, 10), []);
    assert_eq!(cornered(&[rect(0, 0, 10, 10)], 100, 100), []);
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
    // As KLayout refuses it.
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
    // A neck at the end of a polygon whose edges run as long, which it
    // orders by their directions.
    let necked = [
        rect(i64::MIN, 0, i64::MAX - 10, 10),
        rect(i64::MAX - 13, 7, i64::MAX, 20),
    ];
    assert_eq!(
        cornered(&necked, 10, 10),
        [width((i64::MAX - 13, 10), (i64::MAX - 10, 7))]
    );
}

#[test]
fn corners_at_the_largest_distance() {
    // 2^60 apart along each axis, under a space of 2^61.
    let far = 1 << 60;
    let rects = [rect(0, 0, 10, 10), rect(far, far, far + 10, far + 10)];
    assert_eq!(
        cornered(&rects, MAX_DISTANCE, MAX_DISTANCE),
        [space((10, 10), (far, far))]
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
    assert_eq!(std::collections::HashSet::from([five, six, five]).len(), 2);
}
