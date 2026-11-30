// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What taps_test.py, which tests the tap distance through taps.py, can't
//! reach: the arithmetic that another language is held to bit for bit
//! (its lengths' form, the order of its ties, which taps_test.py's
//! `ArithmeticTest` pinned through the module's private functions before
//! they moved here), Dijkstra's queue, the seams between wells, a
//! region's doubled middle, the order of the drawing's reading, and the
//! errors and ties of the well space and the limit; and, against each
//! point's exact distance (`Distances::at`), a brute force over a grid, the search for
//! the greatest sum of a point's distances to two tap rows (`widest_sum`)
//! on both PDKs, and what widening a gap does to a point's distance.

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
fn a_window_grown_empty_reports_its_edges() {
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
fn every_furthest_carries_the_search_s_tolerance() {
    // A slack derived from a measure leaves out the tolerance that it
    // carries (rows/taps.rs's `holds`), so each that the search gives
    // carries the search's: a reached diffusion's, an unreached one's and
    // a sum's.
    let distances = drawn(vec![], vec![r(0, 0, 10, 10)], vec![]);
    let unreached = drawn(vec![], vec![], vec![]);
    let found = [
        distances.furthest(&r(20, 0, 1020, 10)),
        unreached.furthest(&r(0, 0, 11, 10)),
        widest_sum(&distances, &distances, &r(20, 0, 1020, 10)).expect("the same wells"),
    ];
    for f in found {
        assert_eq!(f.tolerance, TOLERANCE_NM, "{f:?}");
    }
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

/// A grid of `diffusion`'s points, `step` apart, its edges among them:
/// each y from the bottom up, and along it each x from the left.
fn grid(diffusion: &Rect, step: i64) -> (Vec<f64>, Vec<f64>) {
    let step = usize::try_from(step).expect("a step above 0");
    let (mut px, mut py) = (Vec::new(), Vec::new());
    for y in (diffusion.y0..=diffusion.y1).step_by(step) {
        for x in (diffusion.x0..=diffusion.x1).step_by(step) {
            px.push(x as f64);
            py.push(y as f64);
        }
    }
    (px, py)
}

fn tech(name: &str) -> Tech {
    Tech::new(descriptor(name)).expect("the descriptor has layout rules")
}

/// A tap row of `kind`, "ptap" or "ntap", from x0 to x1, its diffusion's
/// bottom at y, with its contacts and its implant, as the rows draw it
/// (`devices::mos::tap_row`): each shape's layer
/// and rectangle.
fn tap(tech: &Tech, kind: &str, x0: i64, x1: i64, y: i64) -> Vec<(String, Rect)> {
    let options = devices::mos::TapOptions {
        contact_rows: 1,
        ..Default::default()
    };
    let row = devices::mos::tap_row(tech, tech::LeastRows::default(), kind, "b", x0, x1, options)
        .expect("the tap row draws");
    let dy = y - row.active.y0;
    let implant = if kind == "ptap" { "pplus" } else { "nplus" };
    let grown = row
        .active
        .moved(0, dy)
        .grown(200, 200)
        .expect("a grown tap");
    row.shapes
        .iter()
        .map(|s| (s.layer.clone(), s.rect.moved(0, dy)))
        .chain(std::iter::once((implant.to_string(), grown)))
        .collect()
}

/// N-type diffusion: `diff` under `nplus`.
fn ndiff(rect: Rect) -> Vec<(String, Rect)> {
    let implant = rect.grown(200, 200).expect("a grown run");
    vec![("diff".to_string(), rect), ("nplus".to_string(), implant)]
}

/// The contacts among `shapes`, in their order.
fn contacts(shapes: &[(String, Rect)]) -> Vec<Rect> {
    shapes
        .iter()
        .filter(|(layer, _)| layer == "contact")
        .map(|&(_, rect)| rect)
        .collect()
}

/// What the tap distance reads of `shapes`, as taps.py's `Drawing.of`
/// reads a cell's: each shape of a layer that it reads, by `read`.
fn drawing_of(shapes: &[(String, Rect)]) -> Drawing {
    let layered: Vec<(Layer, Rect)> = shapes
        .iter()
        .filter_map(|(name, rect)| Layer::of(name).map(|layer| (layer, *rect)))
        .collect();
    let found = read(&layered);
    let picked = |indices: &[usize]| indices.iter().map(|&i| layered[i].1).collect();
    Drawing {
        wells: picked(&found.wells),
        contacts: picked(&found.contacts),
        ncomp: picked(&found.ncomp),
    }
}

/// The distances in `drawing` to `contacts` alone.
fn alone(drawing: &Drawing, contacts: Vec<Rect>) -> Distances {
    Distances::new(Drawing {
        contacts,
        ..drawing.clone()
    })
}

#[test]
fn no_point_sums_to_more_than_the_widest_sum() {
    // Tap rows of contacts, as the rows draw them, either side of a run
    // and a well beside it that some paths go around: a brute force over a
    // 20 nm grid of the run's points, of their exact distances, agrees
    // with the search within the grid's reach, twice its half diagonal, as
    // each of the two distances changes by no more than a point moves.
    for name in ["gf180mcuD", "sky130A"] {
        let tech = tech(name);
        let below = tap(&tech, "ptap", 0, 6000, 0);
        let above = tap(&tech, "ptap", 0, 6000, 9000);
        let run = r(500, 3000, 4500, 6000);
        let well = ("nwell".to_string(), r(4800, 2500, 9000, 7000));
        let shapes = [below.clone(), above.clone(), ndiff(run), vec![well]].concat();
        let drawing = drawing_of(&shapes);
        let a = alone(&drawing, contacts(&below));
        let b = alone(&drawing, contacts(&above));
        let found = widest_sum(&a, &b, &run).expect("the same wells");
        let (px, py) = grid(&run, 20);
        let sums: Vec<f64> = a
            .at(&run, &px, &py)
            .iter()
            .zip(b.at(&run, &px, &py))
            .map(|(a, b)| a + b)
            .collect();
        // A NaN, which `f64::max` would skip, fails here, as NumPy's max
        // kept it and failed the bound.
        assert!(sums.iter().all(|d| d.is_finite()), "{name}: {sums:?}");
        let brute = greatest(&sums);
        assert!(found.distance >= brute, "{name}: {found:?} below {brute}");
        assert!(
            found.distance <= brute + 2.0 * 10.0 * 2f64.sqrt() + TOLERANCE_NM,
            "{name}: {found:?} above {brute}"
        );
        assert!(
            (run.x0 as f64..=run.x1 as f64).contains(&found.x),
            "{name}: {found:?}"
        );
        assert!(
            (run.y0 as f64..=run.y1 as f64).contains(&found.y),
            "{name}: {found:?}"
        );
        let there = a.at(&run, &[found.x], &[found.y])[0] + b.at(&run, &[found.x], &[found.y])[0];
        assert!(there.is_finite(), "{name}: {there} at {found:?}");
        assert!(
            there >= found.distance - TOLERANCE_NM,
            "{name}: {there} at {found:?}"
        );
    }
}

/// `drawing` with the gap at y = `at` widened by `by`, as a lowering
/// places rows further apart: what is above it moves up, and a well
/// across it stretches.
fn widened(drawing: &Drawing, at: i64, by: i64) -> Drawing {
    let moved = |rects: &[Rect]| -> Vec<Rect> {
        rects
            .iter()
            .map(|rect| {
                if rect.y0 >= at {
                    rect.moved(0, by)
                } else if rect.y1 > at {
                    r(rect.x0, rect.y0, rect.x1, rect.y1 + by)
                } else {
                    *rect
                }
            })
            .collect()
    };
    Drawing {
        wells: moved(&drawing.wells),
        contacts: moved(&drawing.contacts),
        ncomp: moved(&drawing.ncomp),
    }
}

/// How much further each of a 50 nm grid of `run`'s points is from the
/// contacts with the gap at `at` widened by `by`, the run below it or
/// above it.
fn grown(drawing: &Drawing, run: &Rect, at_y: i64, by: i64) -> Vec<f64> {
    let (px, py) = grid(run, 50);
    let was = Distances::new(drawing.clone()).at(run, &px, &py);
    let moved = if run.y0 >= at_y {
        run.moved(0, by)
    } else {
        *run
    };
    let lifted: Vec<f64> = py.iter().map(|y| y + (moved.y0 - run.y0) as f64).collect();
    let now = Distances::new(widened(drawing, at_y, by)).at(&moved, &px, &lifted);
    assert!(
        was.iter().all(|d| d.is_finite()),
        "a point that no tap reaches"
    );
    assert!(
        now.iter().all(|d| d.is_finite()),
        "a point that no tap reaches, widened"
    );
    now.iter().zip(&was).map(|(now, was)| now - was).collect()
}

/// The greatest of `values`, which are some and all finite: a NaN, which
/// `f64::max` skips where NumPy's max kept it, fails here.
fn greatest(values: &[f64]) -> f64 {
    assert!(
        !values.is_empty() && values.iter().all(|v| v.is_finite()),
        "{values:?}"
    );
    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
}

/// The least of `values`, which are some and all finite.
fn least(values: &[f64]) -> f64 {
    assert!(
        !values.is_empty() && values.iter().all(|v| v.is_finite()),
        "{values:?}"
    );
    values.iter().copied().fold(f64::INFINITY, f64::min)
}

// What widening a gap does to a point's distance to a tap's contacts: the
// premise of the rows' reach (rows/taps.rs, `holds`), that it grows by no
// more than the gaps between the two widen, which holds of a shortest path
// that crosses each of those gaps once, as the rows' wells let a path do;
// and of one that a well sends over and back across a gap, which they
// don't, it fails.

#[test]
fn a_path_that_crosses_a_widened_gap_once_grows_by_no_more() {
    // A run above its tap's contacts, an L-shaped well between them, whose
    // ends and the top of whose leg the paths go around, and a well beside
    // them across the gaps: widened anywhere between the run and its tap,
    // through the L's leg, which stretches, or above it or below it, each
    // point's distance grows by no more than the widening, and shrinks
    // nowhere; widened above the run, beyond it from its tap, not at all.
    let contacts = (0..10_000)
        .step_by(500)
        .map(|x| r(x, 0, x + 200, 200))
        .collect();
    let wells = vec![
        r(-1000, 3000, 5000, 4000),
        r(4000, 3000, 5000, 6000),
        r(8000, 4500, 9000, 7500),
    ];
    let run = r(2000, 8000, 6000, 9000);
    let drawing = Drawing {
        wells,
        contacts,
        ncomp: vec![],
    };
    for at_y in [2000, 5000, 7000, 9500] {
        for by in [500, 3000] {
            let grown = grown(&drawing, &run, at_y, by);
            let bound = if at_y < run.y0 { by } else { 0 };
            assert!(
                greatest(&grown) <= bound as f64 + 1e-6,
                "at {at_y}, by {by}"
            );
            assert!(least(&grown) >= -1e-6, "at {at_y}, by {by}");
        }
    }
}

#[test]
fn a_well_that_a_path_crosses_a_widened_gap_over_and_back_breaks_it() {
    // A run whose path to its tap's contacts climbs over the arm of an
    // L-shaped well beside it and back down: widened above the run, beyond
    // it from its tap, through the arm, the gap stretches the arm, and each
    // point's distance grows, by up to nearly twice the widening, though
    // nothing between the run and its tap moved. The rows' wells, from edge
    // to edge of the rows, send no path so; a cell's other wells are the
    // sign-off test's, which measures the finished cell.
    let drawing = Drawing {
        wells: vec![r(-50_000, 1000, 2000, 2000), r(1000, 1000, 2000, 6000)],
        contacts: vec![r(3000, 0, 3200, 200)],
        ncomp: vec![],
    };
    let run = r(-3000, 3000, 0, 4000);
    let by = 1000;
    let grown = grown(&drawing, &run, 5000, by);
    assert!(least(&grown) > 0.0);
    assert!(greatest(&grown) > 1.8 * by as f64);
    assert!(greatest(&grown) <= 2.0 * by as f64 + 1e-6);
}

/// The old taps_test.py's `WellSpaceTest._y`: an NMOS run `space` from an
/// n-well's edge below it, and a PMOS run in the well, with the run and
/// the distances of their drawing.
fn run_below_a_well(space: i64) -> (Rect, Distances) {
    let run = r(0, 0, 5000, 1000);
    let well = r(-1000, run.y1 + space, 6000, run.y1 + space + 5000);
    let pmos = r(0, well.y0 + 1000, 5000, well.y0 + 2000);
    let mut shapes = ndiff(run);
    shapes.push(("nwell".to_string(), well));
    shapes.push(("diff".to_string(), pmos));
    (run, Distances::new(drawing_of(&shapes)))
}

/// gf180mcuD's tap rules of the core devices of several steps, LU.3 and
/// LU.4's.
fn stepped_rules() -> Vec<TapRule> {
    let pdk = descriptor("gf180mcuD");
    let answer = pdk
        .signoff
        .as_option()
        .and_then(|s| s.tap_distance.as_option());
    let Some(Some(tap_distance::Answer::Limits(limits))) = answer.map(|t| t.answer.as_ref()) else {
        panic!("gf180mcuD's tap distance is its limits");
    };
    (limits.rules.iter())
        .filter(|r| r.device_class == "core" && r.steps.len() > 1)
        .cloned()
        .collect()
}

#[test]
fn a_runs_limit_steps_by_its_space_to_a_well_on_each_side_of_1_and_2_um() {
    // The old taps_test.py's `WellSpaceTest.test_runs_on_each_side_of_1_and_2_um`,
    // its limits: gf180mcuD's core devices take 15 um below 1 um and DF.13
    // and DF.14's 20 um above, and LU's table alone 15, 30 and 50 um, as
    // `limit` asks the space of the rule within its reach; sky130A's rules
    // are flat, and ask no space.
    let lu = stepped_rules();
    assert_eq!(lu.len(), 1);
    let within = lu[0].well_space_within_nm;
    let gf180 = tech("gf180mcuD");
    let alone = tap_rules(lu);
    for (space, both, table) in [
        (900, 15_000, 15_000),
        (1100, 20_000, 30_000),
        (1900, 20_000, 30_000),
        (2100, 20_000, 50_000),
    ] {
        let (run, distances) = run_below_a_well(space);
        let y = space as f64;
        assert_eq!(
            limit(&gf180, &distances, &run, "core"),
            Ok(Limit {
                allowed: both,
                space: Some((y, within)),
            }),
            "{space}"
        );
        assert_eq!(
            limit(&alone, &distances, &run, "core"),
            Ok(Limit {
                allowed: table,
                space: Some((y, within)),
            }),
            "{space}"
        );
    }
    let (run, distances) = run_below_a_well(900);
    assert_eq!(
        limit(&tech("sky130A"), &distances, &run, "core"),
        Ok(Limit {
            allowed: 6_000,
            space: None,
        })
    );
}

#[test]
fn a_run_with_no_well_within_its_reach_takes_the_last_step() {
    // The old taps_test.py's `WellSpaceTest.test_any_pair_within_50_um_counts`,
    // its limit: with no n-well, the space is infinite, which gf180mcuD's
    // last step, DF.13 and DF.14's 20 um, holds.
    let run = r(0, 0, 5000, 1000);
    let lonely = Distances::new(drawing_of(&ndiff(run)));
    let found = limit(&tech("gf180mcuD"), &lonely, &run, "core").expect("a limit");
    assert_eq!(found.allowed, 20_000);
    assert_eq!(found.space.map(|(space, _)| space), Some(f64::INFINITY));
}
