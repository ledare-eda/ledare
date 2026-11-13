//! What taps_test.py, which tests the tap distance through taps.py, can't
//! reach: the arithmetic that another language is held to bit for bit
//! (its lengths' form, the order of its ties, which taps_test.py's
//! `ArithmeticTest` pinned through the module's private functions before
//! they moved here), Dijkstra's queue, the seams between wells, a
//! region's doubled middle, the order of the drawing's reading, and the
//! errors and ties of the well space and the limit.

use buffa::Message;
use pdk_rust_proto::ledare::{Pdk, TapDistances, TapRule, TapStep, tap_distance};

use super::*;

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// The distances of a drawing of these wells, contacts and n-type
/// diffusion.
fn drawn(wells: Vec<Rect>, contacts: Vec<Rect>, ncomp: Vec<Rect>) -> Distances {
    Distances::new(Drawing {
        wells,
        contacts,
        ncomp,
    })
}

/// The field of the substrate without wells, to `contacts`.
fn open(contacts: &[Rect]) -> Field {
    Field::new(Space::Substrate(Substrate::new(&[])), contacts)
}

#[test]
fn a_length_is_the_root_of_the_sum_of_the_squares() {
    // Each square, their sum and its root rounded once each, in that
    // order: a hypot rounds each of these otherwise. The first two's
    // squares and sums are exact; the third's are not.
    let cases = [
        (12692.0, 11837.0, 17355.155804544076),
        (1539.25, 3357.25, 3693.2936689356293),
        (11565.849044799805, 3763.0882720947266, 12162.63530122783),
    ];
    for (dx, dy, expected) in cases {
        assert_eq!(
            length(dx, dy).to_bits(),
            f64::to_bits(expected),
            "{dx}, {dy}"
        );
    }
    // The third's square sum rounds: its root is of the rounded sum.
    let (x, y, _) = cases[2];
    assert_ne!((x * x + y * y) - x * x, y * y);
}

#[test]
fn paired_takes_the_nearest_targets_ties_by_index() {
    // Three contacts as far from the cell's furthest corner and a nearer
    // fourth, listed last, of which `paired` takes three: the nearer and
    // the first two of the tied, by index. Paired with a contact left of
    // the cell, the first of the tied bounds the cell's sum least, so a
    // selection that leaves it out (NumPy's `argpartition`) bounds it
    // otherwise.
    let cell = r(-10, -10, 10, 10);
    let (right, bottom) = (r(99, -1, 101, 1), r(-1, -101, 1, -99));
    let (left, nearer) = (r(-101, -1, -99, 1), r(-91, -1, -89, 1));
    let other = r(-21, -1, -19, 1);
    let (a, b, without) = (
        open(&[right, bottom, left, nearer]),
        open(&[other]),
        open(&[bottom, left, nearer]),
    );
    fn near<'a>(field: &'a Field, cell: &Rect) -> Targets<'a> {
        Targets::every(field).near(cell, f64::INFINITY)
    }
    let cells = [0.0, 0.0, 10.0, 10.0];
    assert_eq!(PAIRED, 3);
    // The right contact's sum is greatest at the left corners.
    let expected = length(109.0, 9.0) + length(9.0, 9.0);
    assert_eq!(paired(&near(&a, &cell), &near(&b, &cell), &cells), expected);
    // Without the first of the tied, the bound is another.
    assert_ne!(
        paired(&near(&without, &cell), &near(&b, &cell), &cells),
        expected
    );
}

#[test]
fn rects_tied_at_a_segment_s_start_cover_it_in_either_order() {
    // `covered` sorts the stretches that the rects hold by their start,
    // ties in the order listed; the order of a tie changes no answer.
    let (p, q) = ((0.0, 0.0), (10.0, 0.0));
    let short = Rect::floats(&r(0, -1, 4, 1));
    let whole = Rect::floats(&r(0, -1, 10, 1));
    let most = Rect::floats(&r(0, -1, 6, 1));
    for (rects, expected) in [
        ([short, whole], true),
        ([whole, short], true),
        ([short, most], false),
        ([most, short], false),
    ] {
        assert_eq!(covered(p, q, &rects), expected, "{rects:?}");
    }
}

#[test]
fn covered_finds_a_gap_between_stretches() {
    // Two rects that leave a gap along the segment, listed either way, and
    // a third that bridges it, listed last.
    let (p, q) = ((0.0, 0.0), (10.0, 0.0));
    let (left, right) = (
        Rect::floats(&r(0, -1, 4, 1)),
        Rect::floats(&r(6, -1, 10, 1)),
    );
    let bridge = Rect::floats(&r(3, -1, 7, 1));
    assert!(!covered(p, q, &[left, right]));
    assert!(!covered(p, q, &[right, left]));
    assert!(covered(p, q, &[right, left, bridge]));
    // A rect that misses the segment holds no stretch of it.
    assert!(!covered(
        p,
        q,
        &[Rect::floats(&r(0, 5, 10, 6)), left, right]
    ));
}

#[test]
fn the_queue_pops_by_distance_then_index() {
    let mut queue = BinaryHeap::from([
        Queued(2.0, 0),
        Queued(1.0, 3),
        Queued(1.0, 1),
        Queued(0.5, 7),
    ]);
    let popped: Vec<(f64, usize)> =
        std::iter::from_fn(|| queue.pop().map(|Queued(d, i)| (d, i))).collect();
    assert_eq!(popped, [(0.5, 7), (1.0, 1), (1.0, 3), (2.0, 0)]);
}

#[test]
fn a_segment_through_a_well_is_blocked_and_one_along_its_edge_is_not() {
    let well = Rect::floats(&r(0, 0, 10, 10));
    assert!(through((-5.0, 5.0), (15.0, 5.0), &well));
    // Along an edge, past a corner, and through a corner exactly.
    assert!(!through((-5.0, 0.0), (15.0, 0.0), &well));
    assert!(!through((-5.0, 5.0), (5.0, 15.0), &well));
    assert!(!through((-5.0, -5.0), (0.0, 0.0), &well));
    // A segment that stops at the edge.
    assert!(!through((-5.0, 5.0), (0.0, 5.0), &well));
    // Upright, inside and out.
    assert!(through((5.0, -5.0), (5.0, 15.0), &well));
    assert!(!through((10.0, -5.0), (10.0, 15.0), &well));
}

#[test]
fn no_path_runs_along_the_seam_of_two_wells_that_touch() {
    // Side by side, and one above the other.
    let wells = [r(0, 0, 10, 10), r(10, 0, 20, 10), r(0, 10, 10, 20)];
    let substrate = Substrate::new(&wells);
    assert_eq!(substrate.seams_along_y, [[10.0, 0.0, 10.0]]);
    assert_eq!(substrate.seams_along_x, [[10.0, 0.0, 10.0]]);
    // Along x = 10 inside the seam, and along y = 10.
    assert!(substrate.blocked((10.0, -5.0), (10.0, 5.0)));
    assert!(substrate.blocked((-5.0, 10.0), (5.0, 10.0)));
    // Along the outer edges, which no seam is.
    assert!(!substrate.blocked((20.0, -5.0), (20.0, 15.0)));
    assert!(!substrate.blocked((10.0, 10.0), (10.0, 25.0)));
    // A box as thin as the seam isn't clear, one beside the wells is.
    assert!(!substrate.clear([10.0, 2.0, 10.0, 8.0]));
    assert!(substrate.clear([20.0, 2.0, 20.0, 8.0]));
    assert!(substrate.clear([21.0, 2.0, 25.0, 8.0]));
    assert!(!substrate.clear([5.0, 5.0, 25.0, 8.0]));
}

#[test]
fn a_path_bends_at_the_outline_s_convex_corners_around_it_and_concave_in_it() {
    // An L of two rects that overlap.
    let rects = [r(0, 0, 10, 3), r(7, 0, 10, 12)];
    assert_eq!(
        bends(&rects, 1),
        [
            (0.0, 0.0),
            (0.0, 3.0),
            (7.0, 12.0),
            (10.0, 0.0),
            (10.0, 12.0)
        ]
    );
    assert_eq!(bends(&rects, 3), [(7.0, 3.0)]);
    // Two that meet at a corner pinch there, which both readings keep.
    let pinched = [r(0, 0, 5, 5), r(5, 5, 10, 10)];
    assert!(bends(&pinched, 1).contains(&(5.0, 5.0)));
    assert!(bends(&pinched, 3).contains(&(5.0, 5.0)));
    assert!(bends(&[], 1).is_empty());
}

#[test]
fn a_well_of_one_rect_holds_every_segment_and_one_of_two_only_its_union() {
    let one = Well::new(vec![r(0, 0, 10, 10)]);
    assert!(one.corners.is_empty());
    assert!(!one.blocked((0.0, 0.0), (10.0, 10.0)));
    let l = Well::new(vec![r(0, 0, 10, 3), r(7, 0, 10, 12)]);
    assert!(l.blocked((1.0, 2.0), (8.0, 11.0)));
    assert!(!l.blocked((1.0, 2.0), (7.0, 3.0)));
    assert!(!l.blocked((7.0, 3.0), (8.0, 11.0)));
    assert!(l.clear([1.0, 1.0, 9.0, 2.0]));
    assert!(!l.clear([1.0, 1.0, 9.0, 4.0]));
}

#[test]
fn dijkstra_reaches_a_corner_around_another() {
    // A well between a contact and the corners beyond it: its far corners
    // are reached around its near ones.
    let well = r(0, 10, 100, 20);
    let contact = r(-1, 0, 1, 2);
    let field = Field::new(Space::Substrate(Substrate::new(&[well])), &[contact]);
    let corners = field.corners().to_vec();
    assert_eq!(
        corners,
        [(0.0, 10.0), (0.0, 20.0), (100.0, 10.0), (100.0, 20.0)]
    );
    let near = length(0.0, 8.0);
    assert_eq!(field.reach[0], near);
    assert_eq!(field.reach[1], near + 10.0);
    assert_eq!(field.reach[2], length(99.0, 8.0));
    // Around the near corners or the far ones, whichever is shorter.
    assert_eq!(
        field.reach[3],
        (near + 10.0 + 100.0).min(length(99.0, 8.0) + 10.0)
    );
}

#[test]
fn a_region_is_found_by_its_doubled_middle() {
    let wells = vec![r(0, 0, 10, 10), r(10, 0, 20, 10), r(100, 0, 110, 10)];
    let distances = drawn(wells, vec![], vec![]);
    // A middle on the well's edge is in it; the wells that touch are one
    // region, by its first.
    assert_eq!(distances.region(&r(-4, 0, 4, 2)), Some(0));
    assert_eq!(distances.region(&r(14, 2, 16, 4)), Some(0));
    assert_eq!(distances.region(&r(100, 0, 103, 1)), Some(2));
    // A middle half a nm outside.
    assert_eq!(distances.region(&r(-5, 0, 4, 2)), None);
    // Coordinates past 2^62, whose sums need 65 bits.
    let far = i64::MAX - 10;
    let edge = drawn(vec![r(far - 10, far - 10, far, far)], vec![], vec![]);
    assert_eq!(edge.region(&r(far - 2, far - 2, far, far)), Some(0));
}

#[test]
fn the_drawing_reads_n_type_diffusion_before_n_type_taps() {
    use Layer::*;
    let shapes = [
        (Tap, r(0, 0, 10, 10)),
        (Nplus, r(-5, -5, 100, 15)),
        (Diff, r(20, 0, 30, 10)),
        (Contact, r(2, 2, 4, 4)),
        (Nwell, r(50, -10, 100, 20)),
        (Diff, r(60, 0, 70, 10)),
        (Pplus, r(200, 0, 210, 10)),
        (Tap, r(200, 0, 210, 10)),
        (Contact, r(202, 2, 204, 4)),
    ];
    assert_eq!(
        read(&shapes),
        Read {
            wells: vec![4],
            // The contact on the substrate tap; the n-type tap outside
            // wells is no tap.
            contacts: vec![8],
            ncomp: vec![2, 0],
        }
    );
    assert_eq!(Layer::of("poly"), None);
    assert_eq!(Layer::of("nwell"), Some(Nwell));
}

#[test]
fn a_window_grown_empty_is_python_s_error() {
    let distances = drawn(vec![], vec![], vec![r(0, 0, 10, 10)]);
    assert_eq!(
        distances
            .well_space(&r(0, 0, 10, 4), -2)
            .map_err(|e| e.to_string()),
        Err("empty rectangle (0.002, 0.002)-(0.008, 0.002) um".to_string()),
    );
    assert_eq!(distances.well_space(&r(0, 0, 10, 4), 0), Ok(f64::INFINITY));
}

#[test]
fn the_well_space_is_each_piece_s_whole_within_the_window() {
    let well = r(0, 100, 100, 200);
    let pieces = vec![r(0, 0, 10, 90), r(500, 0, 510, 10)];
    let distances = drawn(vec![well], vec![], pieces);
    // The near piece, 10 nm from the well, within a window that touches it.
    assert_eq!(distances.well_space(&r(20, 0, 30, 10), 10), Ok(10.0));
    assert_eq!(
        distances.well_space(&r(20, 0, 30, 10), 9),
        Ok(f64::INFINITY)
    );
    // The far piece alone: its space is its own.
    assert_eq!(
        distances.well_space(&r(520, 0, 530, 10), 10),
        Ok(well.distance(&r(500, 0, 510, 10)).expect("a space"))
    );
}

#[test]
fn a_sum_of_two_drawings_of_other_wells_is_refused() {
    let a = drawn(vec![r(0, 0, 10, 10)], vec![r(20, 0, 22, 2)], vec![]);
    let b = drawn(vec![r(0, 0, 10, 11)], vec![r(20, 0, 22, 2)], vec![]);
    assert_eq!(widest_sum(&a, &b, &r(30, 0, 40, 10)), Err(OtherWells));
    assert!(widest_sum(&a, &a, &r(30, 0, 40, 10)).is_ok());
}

#[test]
fn an_unreached_diffusion_is_infinitely_far_at_its_middle() {
    let distances = drawn(vec![], vec![], vec![]);
    let found = distances.furthest(&r(0, 0, 11, 10));
    assert_eq!(
        (found.distance, found.x, found.y),
        (f64::INFINITY, 5.5, 5.0)
    );
}

#[test]
fn the_furthest_point_of_a_run_beside_its_contact_is_its_far_corner() {
    let distances = drawn(vec![], vec![r(0, 0, 10, 10)], vec![]);
    let found = distances.furthest(&r(20, 0, 1020, 10));
    // Its far edge is as far throughout: the first of its corners.
    assert_eq!((found.x, found.y), (1020.0, 0.0));
    assert!(found.distance >= length(1010.0, 0.0));
    assert!(found.distance <= length(1010.0, 0.0) + TOLERANCE_NM);
    assert_eq!(
        distances.at(&r(20, 0, 1020, 10), &[20.0, 1020.0], &[0.0, 10.0]),
        [10.0, 1010.0]
    );
}

#[test]
fn halving_cuts_across_the_longer_side_lows_first() {
    assert_eq!(
        halved(&[[0.0, 0.0, 4.0, 2.0], [10.0, 10.0, 1.0, 3.0]]),
        [
            [-2.0, 0.0, 2.0, 2.0],
            [10.0, 8.5, 1.0, 1.5],
            [2.0, 0.0, 2.0, 2.0],
            [10.0, 11.5, 1.0, 1.5],
        ]
    );
    // A square is cut across x.
    assert_eq!(halved(&[[0.0, 0.0, 2.0, 2.0]])[0], [-1.0, 0.0, 1.0, 2.0]);
}

#[test]
fn argmax_takes_the_first_of_equals() {
    assert_eq!(argmax(&[1.0, 3.0, 2.0, 3.0]), 1);
    assert_eq!(argmax(&[f64::INFINITY, 1.0, f64::INFINITY]), 0);
}

/// A PDK's descriptor, which the build compiled, by its name.
fn descriptor(name: &str) -> Pdk {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name.to_uppercase()).expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    Pdk::decode_from_slice(&bytes).expect("the descriptor decodes")
}

fn rule(within: i64, steps: &[(i64, i64)]) -> TapRule {
    TapRule {
        device_class: "core".to_string(),
        well_space_within_nm: within,
        steps: steps
            .iter()
            .map(|&(well_space_nm, distance_nm)| TapStep {
                well_space_nm,
                distance_nm,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    }
}

/// gf180mcuD's descriptor, with these tap rules of the core devices alone.
fn tap_rules(rules: Vec<TapRule>) -> Tech {
    let mut pdk = descriptor("gf180mcuD");
    let hazard = pdk
        .signoff
        .get_or_insert_default()
        .tap_distance
        .get_or_insert_default();
    hazard.answer = Some(tap_distance::Answer::Limits(Box::new(TapDistances {
        rules,
        ..Default::default()
    })));
    Tech::new(pdk).expect("it has layout rules")
}

#[test]
fn the_limit_gives_the_least_space_asked_then_the_least_reach() {
    // A piece of n-type diffusion 1500 nm from a well, within both rules'
    // reaches: the space ties, and the lesser reach is given.
    let well = r(0, 2500, 10_000, 5000);
    let run = r(0, 0, 5000, 1000);
    let distances = drawn(vec![well], vec![], vec![run]);
    let tech = tap_rules(vec![
        rule(50_000, &[(0, 15_000), (1000, 20_000)]),
        rule(20_000, &[(0, 10_000), (1000, 18_000)]),
    ]);
    assert_eq!(
        limit(&tech, &distances, &run, "core"),
        Ok(Limit {
            allowed: 18_000,
            space: Some((1500.0, 20_000)),
        })
    );
    // A rule of one step asks no space.
    let flat = tap_rules(vec![rule(0, &[(0, 6000)])]);
    assert_eq!(
        limit(&flat, &distances, &run, "core"),
        Ok(Limit {
            allowed: 6000,
            space: None,
        })
    );
    // A class without a rule is the rules' error.
    assert!(matches!(
        limit(&flat, &distances, &run, "io"),
        Err(TapError::Tech(_))
    ));
}
