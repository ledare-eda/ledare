// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Where cuts fit within the shapes that a cut lands on: cases on
//! GF180MCU's via1, 0.26 um, 0.26 um apart, enclosed by m1 by 0 on its
//! sides and 0.06 at its ends, and by m2 by 0.01 and 0.06, the random ones
//! drawn from their seeds (`py_random`), each checked against what it must
//! hold; native_access_test.py's reading of the ranges, on the heads that
//! its lowering drew; and the rest: no shapes, shapes that touch or
//! overlap, the extremes of a space, the refusals' words, bounds, places at
//! negative coordinates, where division that rounds down (floors) differs
//! from truncation, and a pitch that isn't positive, refused where cuts
//! would stand on each other.

use super::*;
use exact::{floor_div, floor_mod, floor_mod_wide};
use py_random::Random;

// GF180MCU's via1 (gf180mcuD.txtpb): its size, space, array space and
// array, and the grid.
const SIZE: i64 = 260;
const SPACE: i64 = 260;
const PITCH: i64 = SIZE + SPACE;
const GRID: i64 = 5;
const ARRAY_SPACE: i64 = 360;
const ARRAY_CUTS: i64 = 4;
const ENCLOSURES: Enclosures = Enclosures {
    below: (0, 60),
    above: (10, 60),
};

// A matched gate's head on gf180mcuD, 0.46 um of m1, and an m2 track of its
// least width running along it, within its height.
const HEAD_HEIGHT: i64 = 460;
const TRACK: Rect = Rect {
    x0: -20_000,
    y0: 90,
    x1: 20_000,
    y1: 370,
};

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

/// A cut of via1 at `(x, y)`.
fn square(x: i64, y: i64) -> Rect {
    rect(x, y, x + SIZE, y + SIZE)
}

/// The places of via1's cuts within `lows` and `highs`, replacing the
/// single cut `origin`, by default centred on the first low across and the
/// first high along, on the grid.
fn placed_in(lows: &[Rect], highs: &[Rect], others: &[Rect], origin: Option<Rect>) -> Vec<Place> {
    let origin = origin.unwrap_or_else(|| {
        Rect::centered(
            floor_div(lows[0].cx(), GRID) * GRID,
            floor_div(highs[0].cy(), GRID) * GRID,
            SIZE,
            SIZE,
        )
        .expect("a cut")
    });
    places(
        lows,
        highs,
        others,
        SIZE,
        SPACE,
        &ENCLOSURES,
        GRID,
        &origin,
        None,
        ARRAY_SPACE,
        ARRAY_CUTS,
    )
    .expect("on the grid")
}

fn fit(lows: &[Rect], highs: &[Rect], others: &[Rect]) -> bool {
    fits(lows, highs, others, SIZE, SPACE, &ENCLOSURES)
}

#[test]
fn a_head_and_a_track_along_it_hold_as_many_as_fit_centred() {
    // A head 1.4 um wide holds three cuts under the track along it,
    // centred in it, the track's sides enclosing them across.
    let head = rect(-700, 0, 700, HEAD_HEIGHT);
    assert_eq!(
        placed_in(&[head], &[TRACK], &[], None),
        [(-650, 100), (-130, 100), (390, 100)]
    );
}

#[test]
fn room_for_one_is_none() {
    // A head a grid step short of two cuts and their space holds one,
    // which is no place: the single cut stays where it is.
    let head = rect(0, 0, 2 * SIZE + SPACE - GRID, HEAD_HEIGHT);
    assert_eq!(placed_in(&[head], &[TRACK], &[], None), []);
    let wider = head.grown(GRID, 0).expect("a head");
    assert_eq!(placed_in(&[wider], &[TRACK], &[], None).len(), 2);
}

#[test]
fn none_fits_across_shapes_that_don_t_overlap() {
    let (low, high) = (rect(0, 0, 2000, HEAD_HEIGHT), rect(3000, 90, 6000, 370));
    assert_eq!(placed_in(&[low], &[high], &[], None), []);
}

#[test]
fn a_cut_near_takes_its_places() {
    // Another cut beside the head, nearer than the space to its last
    // place, leaves the places that it doesn't stand near.
    let head = rect(-700, 0, 700, HEAD_HEIGHT);
    let other = square(700 + 100, 100);
    let found = placed_in(&[head], &[TRACK], &[other], None);
    assert_eq!(found.len(), 2);
    for (x, _) in found {
        assert!(
            i128::from(other.x0) - (x + i128::from(SIZE)) >= i128::from(SPACE),
            "{x}"
        );
    }
}

/// A head and its mirror image about x = 0, each under its single cut's
/// mirror image, hold mirror images, `count` of them.
fn mirrored_heads(head: Rect, single: Rect, count: usize) {
    let mirror = |r: Rect| rect(-r.x1, r.y0, -r.x0, r.y1);
    let found = placed_in(&[head], &[TRACK], &[], Some(single));
    assert_eq!(found.len(), count);
    let mut images: Vec<Place> = found
        .iter()
        .map(|&(x, y)| (-x - i128::from(SIZE), y))
        .collect();
    images.sort();
    assert_eq!(
        images,
        placed_in(&[mirror(head)], &[TRACK], &[], Some(mirror(single)))
    );
}

#[test]
fn mirror_images_hold_mirror_images() {
    // With an even slack.
    mirrored_heads(rect(1000, 0, 3000, HEAD_HEIGHT), square(1200, 100), 4);
}

#[test]
fn mirror_images_hold_mirror_images_with_an_odd_slack() {
    // A head 1.995 um long leaves an odd number of grid steps of slack
    // about its four cuts, which the centring rounds towards the single cut
    // that they replace, so its mirror image rounds the other way: the cuts
    // are mirror images still, not a grid step apart.
    let head = rect(1000, 0, 2995, HEAD_HEIGHT);
    let slack = head.width() - SIZE - 3 * PITCH;
    assert_eq!(floor_mod(floor_div(slack, GRID), 2), 1);
    mirrored_heads(head, square(1200, 100), 4);
}

#[test]
fn an_array_keeps_the_array_space() {
    // Wide shapes that hold four cuts each way keep them V1.2b's 0.36 um
    // apart, which fits fewer than 0.26 would.
    let side = 4 * SIZE + 3 * SPACE + 2 * 60;
    let wide = rect(0, 0, side, side);
    let found = placed_in(&[wide], &[wide], &[], None);
    assert_eq!(found.len(), 9);
    let xs: Vec<i128> = found
        .iter()
        .map(|p| p.0)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(xs[1] - xs[0], i128::from(SIZE + ARRAY_SPACE));
}

#[test]
fn a_place_beyond_the_range_of_the_head_and_the_track() {
    // A via at its track's end, whose pad on m2 encloses its cut where the
    // track alone doesn't: its place and one in the head under the track, a
    // pitch away, are two, where the head and the track hold one alone.
    let cut = square(0, 100);
    let pad = rect(-60, 90, SIZE + 60, 370);
    let track = rect(-20_000, 90, SIZE + 10, 370);
    let head = rect(-SPACE - SIZE - 40, 0, SIZE + 60, HEAD_HEIGHT);
    let found = placed_in(&[head], &[track, pad], &[], Some(cut));
    assert_eq!(found.len(), 2);
    assert!(found.contains(&(cut.x0.into(), cut.y0.into())));
    assert_eq!(placed_in(&[head], &[track], &[], Some(cut)), []);
}

#[test]
fn two_wherever_fits_finds_room_for_two() {
    // On shapes made up at random, some big enough for arrays of 4 x 4 cuts
    // or more, the places are two or more exactly where `fits` finds room
    // for two, so that the lowering draws two wherever the redundant cuts'
    // check would, on the shapes that both see; each is on the grid, within
    // one of the shapes below and one above that overlap by their
    // enclosures, and the space from the others and from each other, the
    // array's where the places are an array.
    let mut rng = Random::new(0);
    let shape = |rng: &mut Random, scale: i64| {
        let (x, y) = (rng.randrange(0, 2000, 5), rng.randrange(0, 2000, 5));
        let width = rng.randrange(5, scale, 5);
        rect(x, y, x + width, y + rng.randrange(5, scale, 5))
    };
    let cut = |rng: &mut Random| square(rng.randrange(0, 2000, 5), rng.randrange(0, 2000, 5));
    let (mut agreed, mut arrays) = ([0; 2], 0);
    for case in 0..600 {
        let scale = if case % 3 == 0 { 4000 } else { 1600 };
        let count = rng.randrange(1, 4, 1);
        let lows: Vec<Rect> = (0..count).map(|_| shape(&mut rng, scale)).collect();
        let count = rng.randrange(1, 4, 1);
        let highs: Vec<Rect> = (0..count).map(|_| shape(&mut rng, scale)).collect();
        let count = rng.randrange(0, 4, 1);
        let others: Vec<Rect> = (0..count).map(|_| cut(&mut rng)).collect();
        let origin = cut(&mut rng);
        let found = placed_in(&lows, &highs, &others, Some(origin));
        let fits = fit(&lows, &highs, &others);
        assert_eq!(
            found.len() >= 2,
            fits,
            "{lows:?} {highs:?} {others:?} {found:?}"
        );
        agreed[usize::from(fits)] += 1;
        let within = geometric_ranges(&lows, &highs, SIZE, &ENCLOSURES, GRID);
        let array = is_array(&found, ARRAY_CUTS);
        arrays += usize::from(array);
        let apart = if array { ARRAY_SPACE } else { SPACE };
        for (i, &(x, y)) in found.iter().enumerate() {
            assert_eq!(
                (
                    floor_mod_wide(x, GRID.into()),
                    floor_mod_wide(y, GRID.into())
                ),
                (0, 0)
            );
            assert!(
                within
                    .iter()
                    .any(|r| r.0 <= x && x <= r.2 && r.1 <= y && y <= r.3),
                "{:?} {lows:?} {highs:?}",
                (x, y)
            );
            assert!(clear((x, y), &others, SIZE, SPACE));
            let rest: Vec<Rect> = found[i + 1..]
                .iter()
                .map(|&(u, v)| square(narrow(u), narrow(v)))
                .collect();
            assert!(clear((x, y), &rest, SIZE, apart));
        }
    }
    // The cases reach each outcome: shapes with room for two and shapes
    // without, and places that are an array, so that each check above runs
    // on both sides of `fits` and at both spaces.
    assert!(agreed.iter().all(|&n| n > 0), "{agreed:?}");
    assert!(arrays > 0, "{arrays}");
}

/// A case of the mirror test: shapes below, shapes above, the single cut
/// that their cuts replace and other cuts.
type Case = (Vec<Rect>, Vec<Rect>, Rect, Vec<Rect>);

/// Cases that reviews of commit 8995a488c found off their mirror images. Two ranges of
/// one pair of shapes that tied, a grid step apart: a head, its track and
/// the single cut.
fn tied_ranges() -> Case {
    (
        vec![rect(2920, 0, 3155, 260)],
        vec![rect(2920, 0, 3185, 260)],
        square(2960, 0),
        vec![],
    )
}

/// And two other cuts whose centroid is on the axis between two places
/// but which aren't mirror images, when the ranking summed their
/// distances.
fn centred_others() -> Case {
    (
        vec![rect(-400, -300, 400, 300)],
        vec![rect(-500, -310, 500, 310)],
        rect(-730, -130, -470, 130),
        vec![rect(-1200, -30, -940, 230), rect(-900, -230, -640, 30)],
    )
}

/// And a configuration symmetric about the diagonal y = x, whose places
/// that tie on every distance aren't mirror images about x or y.
fn diagonal_case() -> Case {
    (
        vec![rect(185, 20, 1695, 515), rect(20, 185, 515, 1695)],
        vec![rect(180, 5, 1695, 545), rect(5, 180, 545, 1695)],
        rect(-170, -170, 90, 90),
        vec![],
    )
}

// How many cases the mirror test draws: the review found 3 of 20,000 such
// cases off their mirror images before ties between ranges were broken by
// what mirrors.
const MIRROR_CASES: usize = 20_000;

// How many it draws of each of five symmetries: about the single cut's
// diagonal, a quarter turn, about its vertical, about its horizontal, and
// about both.
const SYMMETRIC_CASES: usize = 200;

// At most one in this many configurations that are their own mirror images
// may have no fill of two that is its own mirror image too, the claim's one
// exception.
const EXCEPTIONS: usize = 10;

/// `r`'s mirror image about x = 0 (`axis` 0), else about y = 0.
fn mirrored(r: &Rect, axis: usize) -> Rect {
    if axis == 0 {
        rect(-r.x1, r.y0, -r.x0, r.y1)
    } else {
        rect(r.x0, -r.y1, r.x1, -r.y0)
    }
}

/// A random length along a shape, on the grid.
fn length(rng: &mut Random) -> i64 {
    rng.randrange(SIZE, 5 * PITCH, GRID)
}

/// A random width across a shape, on the grid.
fn width(rng: &mut Random) -> i64 {
    rng.randrange(SIZE, 2 * PITCH, GRID)
}

/// A random shape whose corner is within `dx` and `dy` of `r`'s.
fn near(rng: &mut Random, r: &Rect, dx: i64, dy: i64) -> Rect {
    let x0 = r.x0 + rng.randrange(-dx, dx, GRID);
    let y0 = r.y0 + rng.randrange(-dy, dy, GRID);
    let along = length(rng);
    rect(x0, y0, x0 + along, y0 + width(rng))
}

/// A random case: a head, with a second below it in a third of the cases, a
/// track along it, with a second above it in another third, the single cut
/// on the head and up to two other cuts near it.
fn random_case(rng: &mut Random, i: usize) -> Case {
    let (x, y) = (rng.randrange(0, 2000, GRID), rng.randrange(0, 2000, GRID));
    let along = length(rng);
    let low = rect(x, y, x + along, y + width(rng));
    let mut lows = vec![low];
    if i % 3 == 1 {
        lows.push(near(rng, &low, PITCH, PITCH));
    }
    let mut highs = vec![near(rng, &low, PITCH, 60)];
    if i % 3 == 2 {
        let first = highs[0];
        highs.push(near(rng, &first, PITCH, PITCH));
    }
    let ox = rng.randrange(low.x0, low.x1, GRID);
    let oy = rng.randrange(low.y0, low.y1, GRID);
    let count = rng.randrange(0, 3, 1);
    let others = (0..count)
        .map(|_| {
            let u = rng.randrange(low.x0 - PITCH, low.x1 + PITCH, GRID);
            square(u, rng.randrange(low.y0 - PITCH, low.y1 + PITCH, GRID))
        })
        .collect();
    (lows, highs, square(ox, oy), others)
}

/// `r`'s mirror image about the diagonal through the origin.
fn diagonal(r: Rect, _: i64) -> Rect {
    rect(r.y0, r.x0, r.y1, r.x1)
}

/// `r` turned a quarter about (c / 2, c / 2).
fn turn(r: Rect, c: i64) -> Rect {
    rect(c - r.y1, r.x0, c - r.y0, r.x1)
}

fn half(r: Rect, c: i64) -> Rect {
    turn(turn(r, c), c)
}

fn three(r: Rect, c: i64) -> Rect {
    turn(half(r, c), c)
}

/// `r`'s mirror images about x = c / 2, y = c / 2 and both.
fn across(r: Rect, c: i64) -> Rect {
    rect(c - r.x1, r.y0, c - r.x0, r.y1)
}

fn along(r: Rect, c: i64) -> Rect {
    rect(r.x0, c - r.y1, r.x1, c - r.y0)
}

fn both(r: Rect, c: i64) -> Rect {
    across(along(r, c), c)
}

/// An image of a shape about the single cut's centre, doubled.
type Image = fn(Rect, i64) -> Rect;

/// Shapes and other cuts about a single cut, with their images about the
/// diagonal through its centre, turned a quarter about it three times, or
/// mirrored about its vertical, its horizontal or both, by turns.
fn symmetric_case(rng: &mut Random, i: usize) -> Case {
    let d = rng.randrange(-PITCH, 2 * PITCH, GRID);
    let origin = square(d, d);
    let bar = near(rng, &origin, 2 * PITCH, PITCH);
    let track = rect(bar.x0 - 10, bar.y0 - 10, bar.x1 + 10, bar.y1 + 10);
    let u = rng.randrange(-2 * PITCH, 3 * PITCH, GRID);
    let other = square(u, rng.randrange(-2 * PITCH, 3 * PITCH, GRID));
    // Twice the single cut's centre, (c, c).
    let c = 2 * d + SIZE;
    let kinds: [&[Image]; 5] = [
        &[diagonal],
        &[turn, half, three],
        &[across],
        &[along],
        &[across, along, both],
    ];
    let images = kinds[i % 5];
    let all_of = |r: Rect| -> Vec<Rect> {
        let mut found = vec![r];
        found.extend(images.iter().map(|image| image(r, c)));
        found
    };
    (all_of(bar), all_of(track), origin, all_of(other))
}

/// The mirror images about the single cut's centre, twice its coordinates
/// about its vertical, its horizontal or both, under which the
/// configuration is its own image.
fn own_images(case: &Case) -> Vec<(Option<i64>, Option<i64>)> {
    let (lows, highs, origin, others) = case;
    let (cx, cy) = (origin.x0 + origin.x1, origin.y0 + origin.y1);
    let flipped = |r: &Rect, fx: Option<i64>, fy: Option<i64>| -> Rect {
        let (x0, x1) = fx.map_or((r.x0, r.x1), |f| (f - r.x1, f - r.x0));
        let (y0, y1) = fy.map_or((r.y0, r.y1), |f| (f - r.y1, f - r.y0));
        rect(x0, y0, x1, y1)
    };
    let seen = |rects: Vec<Rect>| -> Vec<Rect> {
        let mut rects = rects;
        rects.sort();
        rects
    };
    [(Some(cx), None), (None, Some(cy)), (Some(cx), Some(cy))]
        .into_iter()
        .filter(|&(fx, fy)| {
            [lows, highs, others].iter().all(|rects| {
                seen(rects.iter().map(|r| flipped(r, fx, fy)).collect()) == seen(rects.to_vec())
            })
        })
        .collect()
}

#[test]
fn mirror_images_of_random_heads_hold_mirror_images() {
    // Heads, tracks along them, the single cut that their cuts replace and
    // other cuts near, made up at random on the grid, a third of the cases
    // with two shapes below and a third with two above, and cases symmetric
    // about the diagonal through the single cut or turned a quarter about
    // it, and their mirror images about x = 0 and about y = 0: the places
    // are mirror images too, the reviewed cases among them.
    let mut rng = Random::new(1);
    let mut cases = vec![tied_ranges(), centred_others(), diagonal_case()];
    cases.extend((0..MIRROR_CASES).map(|i| random_case(&mut rng, i)));
    cases.extend((0..5 * SYMMETRIC_CASES).map(|i| symmetric_case(&mut rng, i)));
    let (mut placed, mut exceptions, mut selves) = (0, 0, 0);
    for case in &cases {
        let (lows, highs, origin, others) = case;
        let found = placed_in(lows, highs, others, Some(*origin));
        placed += usize::from(found.len() >= 2);
        // The places are two or more exactly where `fits` finds room for
        // two, whatever the configuration's symmetry.
        assert_eq!(
            found.len() >= 2,
            fit(lows, highs, others),
            "{case:?} {found:?}"
        );
        let own = own_images(case);
        selves += usize::from(!own.is_empty());
        let have: BTreeSet<Place> = found.iter().copied().collect();
        if !found.iter().all(|&(x, y)| {
            own.iter().all(|&(fx, fy)| {
                have.contains(&(
                    fx.map_or(x, |f| i128::from(f) - x - i128::from(SIZE)),
                    fy.map_or(y, |f| i128::from(f) - y - i128::from(SIZE)),
                ))
            })
        }) {
            // Its own mirror image, with no fill of two that is too: the
            // claim's one exception.
            exceptions += 1;
            continue;
        }
        for axis in [0, 1] {
            let image =
                |rects: &[Rect]| -> Vec<Rect> { rects.iter().map(|r| mirrored(r, axis)).collect() };
            let found_image = placed_in(
                &image(lows),
                &image(highs),
                &image(others),
                Some(mirrored(origin, axis)),
            );
            let mut expected: Vec<Place> = found
                .iter()
                .map(|&(x, y)| {
                    if axis == 0 {
                        (-x - i128::from(SIZE), y)
                    } else {
                        (x, -y - i128::from(SIZE))
                    }
                })
                .collect();
            expected.sort();
            assert_eq!(found_image, expected, "{case:?} {axis}");
        }
    }
    // Many cases fill, so the test reads the fills' tie-breaks; and few of
    // the configurations that are their own mirror images have no fill of
    // two that is too, as the claim's one exception allows (`EXCEPTIONS`).
    assert!(placed > MIRROR_CASES / 4, "{placed}");
    assert!(exceptions < selves / EXCEPTIONS, "{exceptions} {selves}");
}

/// Legal bottom-left coordinates from the four enclosure orientations.
/// Intersect the two inset rectangles, then round inward to the grid.
/// This is a geometric reference, independent of `ranges` and `corners`.
fn geometric_ranges(
    lows: &[Rect],
    highs: &[Rect],
    size: i64,
    enclosures: &Enclosures,
    grid: i64,
) -> Vec<Range> {
    let mut out = BTreeSet::new();
    let (ls, le) = enclosures.below;
    let (hs, he) = enclosures.above;
    for low in lows {
        for high in highs {
            for (lx, ly) in [(ls, le), (le, ls)] {
                for (hx, hy) in [(hs, he), (he, hs)] {
                    let left = (low.x0 + lx).max(high.x0 + hx);
                    let bottom = (low.y0 + ly).max(high.y0 + hy);
                    let right = (low.x1 - lx - size).min(high.x1 - hx - size);
                    let top = (low.y1 - ly - size).min(high.y1 - hy - size);
                    let ceil = |n: i64| -(-n).div_euclid(grid) * grid;
                    let (left, bottom) = (ceil(left), ceil(bottom));
                    let (right, top) = (right.div_euclid(grid) * grid, top.div_euclid(grid) * grid);
                    if left <= right && bottom <= top {
                        out.insert((left.into(), bottom.into(), right.into(), top.into()));
                    }
                }
            }
        }
    }
    out.into_iter().collect()
}

#[test]
fn enumerated_heads_fit_at_two_cuts_and_reflect_about_a_named_axis() {
    // Across the 280 nm track, 260+2*10 fixes y=100. The head's zero
    // side enclosure permits x from left to right-260. With pitch 520,
    // centre three cuts in 1400/1405 nm, or exactly two in 780 nm.
    for (left, width, xs) in [
        (-700, 1400, vec![-650, -130, 390]),
        (-700, 1405, vec![-650, -130, 390]),
        (0, 780, vec![0, 520]),
    ] {
        let head = rect(left, 0, left + width, HEAD_HEIGHT);
        let origin = square(left, 100);
        let expected: Vec<Place> = xs.into_iter().map(|x| (x, 100)).collect();
        assert_eq!(placed_in(&[head], &[TRACK], &[], Some(origin)), expected);
        // Reflection about x=1000: a size-260 cut's bottom-left corner
        // becomes x'=2000-x-260. Reflect both conductors and the origin.
        let image = |r: Rect| rect(2000 - r.x1, r.y0, 2000 - r.x0, r.y1);
        let mut reflected: Vec<Place> =
            expected.iter().map(|&(x, y)| (2000 - x - 260, y)).collect();
        reflected.sort();
        assert_eq!(
            placed_in(&[image(head)], &[image(TRACK)], &[], Some(image(origin))),
            reflected
        );
    }
    // One grid less than 2*260+260=780 cannot hold two along x; its
    // height and the track permit only one row, so no alternative fits.
    let short = rect(0, 0, 775, HEAD_HEIGHT);
    assert!(!fit(&[short], &[TRACK], &[]));
    assert!(placed_in(&[short], &[TRACK], &[], Some(square(0, 100))).is_empty());
}

#[test]
fn reviewed_tied_centroid_and_diagonal_places_follow_their_legal_ranges() {
    let (lows, highs, origin, others) = tied_ranges();
    // The 235 nm head is smaller than a 260 nm cut even without enclosure.
    assert!(geometric_ranges(&lows, &highs, SIZE, &ENCLOSURES, GRID).is_empty());
    assert!(placed_in(&lows, &highs, &others, Some(origin)).is_empty());

    let (lows, highs, origin, others) = centred_others();
    let legal = geometric_ranges(&lows, &highs, SIZE, &ENCLOSURES, GRID);
    // The second obstacle ends at -640, so space 260 excludes x<-380.
    // Only the horizontal-head orientation reaches x=140: these extremes
    // are exactly one pitch apart. y=-240 is its lower enclosure edge.
    // The two y extremes tie in distance to the original cut; sorted
    // distances to the two obstacles prefer the lower one (nearest other
    // centre (-770,-100), versus (-1070,100)).
    let left = others[1].x1 + SPACE;
    let right = lows[0].x1 - SIZE;
    let bottom = lows[0].y0 + ENCLOSURES.below.1;
    assert_eq!(right - left, PITCH);
    let expected = vec![
        (i128::from(left), i128::from(bottom)),
        (right.into(), bottom.into()),
    ];
    assert_eq!(placed_in(&lows, &highs, &others, Some(origin)), expected);
    assert!(expected.iter().all(|&(x, y)| {
        legal
            .iter()
            .any(|r| r.0 <= x && x <= r.2 && r.1 <= y && y <= r.3)
    }));

    let (lows, highs, origin, others) = diagonal_case();
    let legal = geometric_ranges(&lows, &highs, SIZE, &ENCLOSURES, GRID);
    // The horizontal arm's closest corner is x=180+10=190, y=20+60=80.
    // At pitch 520 the corners (190,80), (710,20), (1230,20),
    // (20,600), (20,1120) use four x and four y coordinates, activating
    // the array's 360 nm space. The next horizontal cut is 190+260+360=810, with
    // the other enclosure orientation reaching y=20. On the vertical arm
    // its x=20 edge permits y=80+620=700 and then y=1320. Another pitch
    // exceeds the arm's 1695-260=1435 limit. These are centres plus -130.
    let (x, y) = (
        highs[0].x0 + ENCLOSURES.above.0,
        lows[0].y0 + ENCLOSURES.below.1,
    );
    let pitch = SIZE + ARRAY_SPACE;
    let mut expected = vec![
        (20, y + pitch),
        (20, y + 2 * pitch),
        (x, y),
        (x + pitch, 20),
    ];
    expected.sort();
    let expected: Vec<Place> = expected
        .into_iter()
        .map(|(x, y)| (x.into(), y.into()))
        .collect();
    assert_eq!(placed_in(&lows, &highs, &others, Some(origin)), expected);
    assert!(expected.iter().all(|&(x, y)| {
        legal
            .iter()
            .any(|r| r.0 <= x && x <= r.2 && r.1 <= y && y <= r.3)
    }));
}

#[test]
fn a_heads_cut_origins_are_the_inward_snapped_enclosure_intersections() {
    let (head, track) = (rect(-290, 0, 290, 430), rect(-710, 85, 710, 345));
    let (size, space) = (150, 170);
    let enclosures = Enclosures {
        below: (55, 85),
        above: (55, 85),
    };
    let expected = geometric_ranges(&[head], &[track], size, &enclosures, 5);
    assert_eq!(ranges(&[head], &[track], size, &enclosures), expected);
    // Track height 260 only admits its 55 nm side enclosure across y:
    // 85+55=140=345-55-150. At x the head admits either 55 or 85;
    // the widest interval has 320 nm between origins, exactly the pitch.
    let left = head.x0 + 55;
    let right = head.x1 - 55 - size;
    assert_eq!(right - left, size + space);
    let origin = rect(left, 140, left + size, 140 + size);
    let found = places(
        &[head],
        &[track],
        &[],
        size,
        space,
        &enclosures,
        5,
        &origin,
        None,
        0,
        0,
    )
    .expect("grid");
    assert_eq!(found, [(left.into(), 140), (right.into(), 140)]);
    for &(x, y) in &found {
        assert!(
            expected
                .iter()
                .any(|r| r.0 <= x && x <= r.2 && r.1 <= y && y <= r.3)
        );
    }
    assert_eq!(found[1].0 - found[0].0 - i128::from(size), space.into());
}

#[test]
fn two_gates_cuts_keep_the_space_from_a_via_drawn_before() {
    // native_access_test.py's two accesses on one head under one track and
    // another via1 drawn on the head before the lowering, on gf180mcuD and
    // sky130A: every cut that the lowering drew is the space from it.
    let gf180 = [
        -3545, -3025, -2505, -1985, -1465, -945, -425, 165, 685, 1205, 1725, 3285,
    ];
    let sky130 = [
        -2155, -1835, -1515, -1195, -875, -555, -235, 85, 405, 725, 1045, 2005,
    ];
    for (xs, y, other, size, space) in [
        (gf180.as_slice(), 70, rect(2470, 70, 2730, 330), 260, 260),
        (sky130.as_slice(), 140, rect(1525, 140, 1675, 290), 150, 170),
    ] {
        for &x in xs {
            assert!(clear((x.into(), y.into()), &[other], size, space), "{x}");
        }
        // And a cut a nm nearer than the space isn't.
        assert!(!clear(
            (i128::from(other.x0 - space - size + 1), y.into()),
            &[other],
            size,
            space
        ));
    }
}

#[test]
fn no_shapes_hold_no_cuts() {
    let head = rect(-700, 0, 700, HEAD_HEIGHT);
    assert_eq!(ranges(&[], &[TRACK], SIZE, &ENCLOSURES), []);
    assert_eq!(ranges(&[head], &[], SIZE, &ENCLOSURES), []);
    assert!(!fit(&[], &[], &[]));
    assert!(!fit(&[head], &[], &[]));
    let origin = square(0, 100);
    for (lows, highs) in [
        (&[][..], &[][..]),
        (&[head][..], &[][..]),
        (&[][..], &[TRACK][..]),
    ] {
        assert_eq!(placed_in(lows, highs, &[], Some(origin)), []);
    }
    assert!(clear((0, 0), &[], SIZE, SPACE));
    assert!(!is_array(&[], ARRAY_CUTS));
}

#[test]
fn a_shape_holds_a_cut_each_way_round_once() {
    // Enclosed by 0 on its sides and 60 at its ends, a shape holds a cut
    // either way round, each a range, in order; by as much each way, one;
    // too small a shape, none, or one where it holds a cut one way alone.
    let r = rect(0, 0, 1000, 1000);
    assert_eq!(
        corners(&r, (0, 60), SIZE),
        [(0, 60, 740, 680), (60, 0, 680, 740)]
    );
    assert_eq!(corners(&r, (60, 0), SIZE), corners(&r, (0, 60), SIZE));
    assert_eq!(corners(&r, (30, 30), SIZE), [(30, 30, 710, 710)]);
    assert_eq!(corners(&rect(0, 0, SIZE, SIZE), (0, 60), SIZE), []);
    assert_eq!(
        corners(&rect(0, 0, SIZE, SIZE + 120), (0, 60), SIZE),
        [(0, 60, 0, 60)]
    );
}

#[test]
fn shapes_that_touch_hold_no_cut_and_overlapping_ones_their_overlap() {
    // A low and a high that share an edge, or a corner, share no area, so
    // no cut lands on both; overlapping ones hold the cuts that both
    // enclose, and one that overlaps less than a cut holds none.
    let none = Enclosures {
        below: (0, 0),
        above: (0, 0),
    };
    let low = rect(0, 0, 1000, 1000);
    for high in [rect(1000, 0, 2000, 1000), rect(1000, 1000, 2000, 2000)] {
        assert_eq!(ranges(&[low], &[high], SIZE, &none), []);
        assert!(!fit(&[low], &[high], &[]));
    }
    let high = rect(500, 200, 2000, 800);
    assert_eq!(ranges(&[low], &[high], SIZE, &none), [(500, 200, 740, 540)]);
    assert_eq!(ranges(&[low], &[rect(900, 0, 2000, 1000)], SIZE, &none), []);
    // The ranges don't depend on the shapes' order, each once.
    let lows = [low, rect(0, 0, 1000, 600)];
    let highs = [high, rect(500, 200, 2000, 800)];
    let mut reversed = lows;
    reversed.reverse();
    assert_eq!(
        ranges(&lows, &highs, SIZE, &none),
        ranges(&reversed, &highs, SIZE, &none)
    );
    assert_eq!(
        ranges(&lows, &highs, SIZE, &none),
        [(500, 200, 740, 340), (500, 200, 740, 540)]
    );
}

#[test]
fn a_cut_is_clear_at_the_space_along_x_or_along_y() {
    let other = square(1000, 1000);
    // The space along x, either side, or along y; a nm nearer, not.
    for (place, expected) in [
        ((1000 + SIZE + SPACE, 1000), true),
        ((1000 + SIZE + SPACE - 1, 1000), false),
        ((1000 - SPACE - SIZE, 1000), true),
        ((1000 - SPACE - SIZE + 1, 1000), false),
        ((1000, 1000 + SIZE + SPACE), true),
        ((1000, 1000 - SPACE - SIZE + 1), false),
        // Nearer on a diagonal, but the space away along y: clear.
        ((1000 + SIZE + 1, 1000 + SIZE + SPACE), true),
        ((1000, 1000), false),
    ] {
        let at = (i128::from(place.0), i128::from(place.1));
        assert_eq!(clear(at, &[other], SIZE, SPACE), expected, "{place:?}");
    }
}

#[test]
fn the_free_places_are_the_extremes_that_cuts_leave() {
    // A line of places from 0 to 2000 with a cut over its middle: its ends
    // and the places the space either side of the cut, by x; nothing
    // where a cut covers it all; the corners of a range, by x then y,
    // where no cut is near.
    let line = (0, 0, 2000, 0);
    let middle = square(900, 0);
    assert_eq!(
        free(line, &[middle], SIZE, SPACE),
        [
            (0, 0),
            (i128::from(900 - SPACE - SIZE), 0),
            (i128::from(900 + SIZE + SPACE), 0),
            (2000, 0)
        ]
    );
    assert_eq!(free((0, 0, 100, 100), &[square(0, 0)], SIZE, SPACE), []);
    let far = square(10_000, 10_000);
    assert_eq!(
        free((0, 0, 100, 50), &[far], SIZE, SPACE),
        [(0, 0), (0, 50), (100, 0), (100, 50)]
    );
}

#[test]
fn an_array_is_as_many_columns_and_rows() {
    let grid: Vec<Place> = (0..4)
        .flat_map(|j| (0..3).map(move |i| (i * 620, j * 620)))
        .collect();
    assert!(is_array(&grid, 3));
    assert!(!is_array(&grid, 4));
    // No array is of no cuts, or fewer.
    assert!(!is_array(&grid, 0));
    assert!(!is_array(&grid, -1));
}

#[test]
fn off_grid_shapes_sizes_and_bounds_report_the_first_refusal() {
    // The first shape off the grid, of the lows, the highs, the others and
    // the single cut in turn, or the cut's size or its bounds, in the
    // refusal's words.
    let on = rect(0, 0, 1000, 460);
    let origin = square(0, 0);
    let refused = |lows: &[Rect],
                   highs: &[Rect],
                   others: &[Rect],
                   size: i64,
                   origin: &Rect,
                   bounds: Option<Range>| {
        places(
            lows,
            highs,
            others,
            size,
            SPACE,
            &ENCLOSURES,
            GRID,
            origin,
            bounds,
            0,
            0,
        )
        .expect_err("off the grid")
        .to_string()
    };
    for (words, found) in [
        (
            "(0.001, 0)-(1, 0.46) um is off the 5 nm grid",
            refused(&[rect(1, 0, 1000, 460)], &[on], &[], SIZE, &origin, None),
        ),
        (
            "(0, -0.003)-(1, 0.46) um is off the 5 nm grid",
            refused(
                &[on],
                &[rect(0, -3, 1000, 460)],
                &[rect(-7, 0, 253, 260)],
                SIZE,
                &origin,
                None,
            ),
        ),
        (
            "(-1.007, -0.002)-(0.253, 0.26) um is off the 5 nm grid",
            refused(
                &[on],
                &[on],
                &[rect(-1007, -2, 253, 260)],
                SIZE,
                &origin,
                None,
            ),
        ),
        (
            "(0, 0)-(0.261, 0.26) um is off the 5 nm grid",
            refused(&[on], &[on], &[], SIZE, &rect(0, 0, 261, 260), None),
        ),
        (
            "the cut or its bounds are off the 5 nm grid",
            refused(&[on], &[on], &[], 262, &origin, None),
        ),
        (
            "the cut or its bounds are off the 5 nm grid",
            refused(&[on], &[on], &[], SIZE, &origin, Some((0, 0, 1000, 3))),
        ),
    ] {
        assert_eq!(found, words);
    }
}

/// The places of via1's cuts within `lows` and `highs` replacing `origin`,
/// with their corners within `bounds`.
fn bounded(lows: &[Rect], highs: &[Rect], origin: &Rect, bounds: Option<Range>) -> Vec<Place> {
    places(
        lows,
        highs,
        &[],
        SIZE,
        SPACE,
        &ENCLOSURES,
        GRID,
        origin,
        bounds,
        ARRAY_SPACE,
        ARRAY_CUTS,
    )
    .expect("on the grid")
}

#[test]
fn bounds_keep_the_places_within_them() {
    // The head that holds three cuts holds two left of x = 0, and none
    // where the bounds leave a range shorter than a pitch, or one place;
    // bounds far beyond any layout, at 2^60 nm, as the crate `cuts` gives a
    // via on a side where no via that shares its shapes stands, whose
    // doubled coordinates the frame compares, hold what no bounds do.
    let head = rect(-700, 0, 700, HEAD_HEIGHT);
    let origin = square(-130, 100);
    let big = i128::from(floor_div(1 << 60, GRID) * GRID);
    for (bounds, expected) in [
        (None, vec![(-650, 100), (-130, 100), (390, 100)]),
        (Some((-1000, 0, 0, 1000)), vec![(-580, 100), (-60, 100)]),
        (Some((-1000, 0, -i128::from(SIZE), 1000)), vec![]),
        (Some((0, 100, 0, 100)), vec![]),
        (
            Some((-big, -big, big, big)),
            vec![(-650, 100), (-130, 100), (390, 100)],
        ),
        (Some((-big, -big, 0, big)), vec![(-580, 100), (-60, 100)]),
    ] {
        assert_eq!(
            bounded(&[head], &[TRACK], &origin, bounds),
            expected,
            "{bounds:?}"
        );
    }
}

#[test]
fn each_way_places_cuts_at_negative_coordinates() {
    // For a rectangle R and enclosure (ex,ey), the cut's lower-left
    // corner lies in [R.x0+ex,R.x1-ex-size] x
    // [R.y0+ey,R.y1-ey-size]. Intersect low/high ranges, allowing each
    // enclosure's rotation. Pairing reflects corners p to
    // (2*cx-size-p.x,2*cy-size-p.y) about the single cut's centre.
    // Half a pitch is floored to the 5 nm grid, including below zero.
    // The cases below distinguish truncation, ignoring symmetry, taking
    // only a centred array, and choosing a distance without its position.
    let case = |lows: &[Rect], highs: &[Rect], origin: Rect, figures, enclosures| {
        let (size, space) = figures;
        places(
            lows,
            highs,
            &[],
            size,
            space,
            &enclosures,
            GRID,
            &origin,
            None,
            0,
            0,
        )
        .expect("on the grid")
    };
    let enclosed = |below, above| Enclosures { below, above };
    for (found, expected) in [
        // The maximal corner ranges are [-605,-600]x[-1800,-1785] and
        // [-590,-585]x[-1885,-1870]. Half-turn about (-580,-1820) pairs x=-600 with
        // -590 and y=-1795 with -1875. Nearest y values -1800,-1870 are only 70 apart
        // < pitch 75: move each 5 away, obtaining 80. This is the closest legal
        // symmetric pair.
        (
            case(
                &[
                    rect(-600, -1900, -555, -1820),
                    rect(-605, -1820, -560, -1740),
                ],
                &[
                    rect(-605, -1885, -530, -1840),
                    rect(-630, -1800, -555, -1755),
                ],
                rect(-595, -1835, -565, -1805),
                (30, 45),
                enclosed((5, 0), (15, 0)),
            ),
            [(-600, -1795), (-590, -1875)],
        ),
        // Vertical axis cx=-780 gives corner sum 2cx-260=-1820. Pitch 520 places
        // x=(-1820-520)/2=-1170 and -650. Both ranges reach y=-1495; origin corner
        // y=-1340 is above all ranges, so this highest y is nearest. Each single-range
        // span is below 520, so no centred array can give this pair.
        (
            case(
                &[
                    rect(-980, -1815, -215, -1175),
                    rect(-1345, -1815, -580, -1175),
                ],
                &[
                    rect(-840, -2230, 55, -1225),
                    rect(-1615, -2230, -720, -1225),
                ],
                rect(-910, -1340, -650, -1080),
                (SIZE, SPACE),
                enclosed((15, 0), (15, 10)),
            ),
            [(-1170, -1495), (-650, -1495)],
        ),
        // Horizontal axis cy=-1225 gives corner sum -2450-150=-2600. Half pitch 325
        // requires floor_grid((-2600-325)/2)=floor_grid(-1462.5)=-1465, reflected to
        // -1135: separation 330. Truncating -1462.5 toward zero on the 5 nm
        // grid gives -1460 and its reflection -1140: separation 320 < pitch 325.
        // Both ranges admit x=-1780, their rightmost x and nearest origin x=-1550.
        (
            case(
                &[
                    rect(-2080, -1195, -1490, -600),
                    rect(-2080, -1850, -1490, -1255),
                ],
                &[
                    rect(-1810, -1575, -1630, -1100),
                    rect(-1810, -1350, -1630, -875),
                ],
                rect(-1550, -1300, -1400, -1150),
                (150, 175),
                enclosed((10, 10), (0, 5)),
            ),
            [(-1780, -1465), (-1780, -1135)],
        ),
        // Half-turn about (-467.5,-930), the centre of the 275x260 origin, gives
        // corner sums (-1195,-2120). Nearest paired x values admitted by the two
        // ranges are -670,-525. Their nearest y extremes -825,-1295 are only 470 apart.
        // Pitch 520 requires lower y=(-2120-520)/2=-1320 and image -800. Both are
        // within their intersected ranges. Using size 260 for the origin's width would
        // shift this axis.
        (
            case(
                &[rect(-775, -1200, -410, -335), rect(-525, -1525, -160, -660)],
                &[rect(-580, -2025, 315, -1035), rect(-1250, -825, -355, 165)],
                rect(-605, -1060, -330, -800),
                (SIZE, SPACE),
                enclosed((5, 0), (0, 15)),
            ),
            [(-670, -800), (-525, -1320)],
        ),
        // The only ranges are [-1630,-1620]x{-680} and [-1560,-1550]x{-650}. Each
        // centred/outward pick alone blocks the other. x extremes -1630,-1550 are 80
        // apart >=pitch 75 (nearest endpoints only 60); y spread 30 is too short. Thus
        // furthest chooses those unique extremes, also a half-turn pair about the
        // origin.
        (
            case(
                &[
                    rect(-1565, -695, -1450, -620),
                    rect(-1700, -680, -1585, -605),
                ],
                &[
                    rect(-1580, -665, -1505, -575),
                    rect(-1645, -725, -1570, -635),
                ],
                rect(-1590, -665, -1560, -635),
                (30, 45),
                enclosed((0, 5), (15, 15)),
            ),
            [(-1630, -680), (-1550, -650)],
        ),
        // All corner x lie in [-2540,-2265], spread 275 < pitch 520. y extremes -875 and
        // -180 are 695 apart; each range alone is shorter than 520. The closest outward
        // first pick at (-2305,-520) blocks both ends (355 and 340 apart), so furthest
        // is needed. At y=-875 the rightmost permitted x=-2310 is nearest
        // origin.x0=-1990; at y=-180 it is -2265. Hence these full positions, not
        // merely two cuts.
        (
            case(
                &[
                    rect(-3000, -885, -2035, -245),
                    rect(-2590, -400, -1995, 180),
                ],
                &[rect(-2540, -960, -1925, 80)],
                rect(-1990, -670, -1730, -410),
                (SIZE, SPACE),
                enclosed((10, 15), (0, 15)),
            ),
            [(-2310, -875), (-2265, -180)],
        ),
        // The maximal ranges are [-1010,-950]x[-2200,-1920] and
        // [-980,-960]x[-1965,-1805], with the extra [-980,-950]x[-1965,-1815]. x
        // spread 60 < pitch 325, but y spread395 suffices. The nearest outward first
        // pick (-1010,-1920) blocks both extremes (280 and 115). Furthest takes
        // y=-2200,-1805 and their leftmost x=-1010,-980, nearest origin.x0=-1240.
        (
            case(
                &[
                    rect(-995, -1980, -520, -1460),
                    rect(-1025, -2215, -505, -1755),
                ],
                &[
                    rect(-1290, -2220, -800, -1655),
                    rect(-1690, -2445, -1230, -2205),
                ],
                rect(-1240, -1870, -1090, -1720),
                (150, 175),
                enclosed((15, 15), (0, 10)),
            ),
            [(-1010, -2200), (-980, -1805)],
        ),
    ] {
        assert_eq!(found, expected);
    }
}

/// `case` moved by (dx, dy).
fn moved(case: &Case, dx: i64, dy: i64) -> Case {
    let all = |rects: &[Rect]| -> Vec<Rect> { rects.iter().map(|r| r.moved(dx, dy)).collect() };
    let (lows, highs, origin, others) = case;
    (all(lows), all(highs), origin.moved(dx, dy), all(others))
}

#[test]
fn places_far_below_and_left_of_the_origin_move_with_the_shapes() {
    // The mirror test's cases, moved by whole grid steps far into negative
    // coordinates, give the places moved alike, for via1 and for a cut
    // whose pitch is an odd number of nm, so that a pair about an axis
    // stands at half a nm and the grid's steps from it, which division that
    // rounds down (floors) takes downward at every sign, where truncation
    // would take them towards 0.
    let mut rng = Random::new(2);
    let mut cases: Vec<Case> = (0..100).map(|i| random_case(&mut rng, i)).collect();
    cases.extend((0..100).map(|i| symmetric_case(&mut rng, i)));
    for (size, space) in [(SIZE, SPACE), (150, 175)] {
        let held = |case: &Case| {
            let (lows, highs, origin, others) = case;
            places(
                lows,
                highs,
                others,
                size,
                space,
                &ENCLOSURES,
                GRID,
                origin,
                None,
                ARRAY_SPACE,
                ARRAY_CUTS,
            )
            .expect("on the grid")
        };
        let mut filled = 0;
        for case in &cases {
            // The other cuts as wide as this one.
            let (lows, highs, origin, others) = case;
            let resized = |r: &Rect| rect(r.x0, r.y0, r.x0 + size, r.y0 + size);
            let case = (
                lows.clone(),
                highs.clone(),
                resized(origin),
                others.iter().map(resized).collect(),
            );
            let found = held(&case);
            filled += usize::from(found.len() >= 2);
            let (dx, dy) = (-7_000_005, -3_000_010);
            let expected: Vec<Place> = found
                .iter()
                .map(|&(x, y)| (x + i128::from(dx), y + i128::from(dy)))
                .collect();
            assert_eq!(held(&moved(&case, dx, dy)), expected, "{case:?}");
        }
        // Some cases fill two, so that the moved places are compared where
        // the fill's tie-breaks put them, not only where one cut stands.
        assert!(filled > 0, "{filled}");
    }
}

#[test]
#[should_panic(expected = "empty rectangle")]
fn a_cut_of_no_size_cannot_make_a_rectangle() {
    // A cut of no size, which no rectangle holds, panics: a fault, which no
    // PDK's cut reaches.
    let head = rect(-700, 0, 700, HEAD_HEIGHT);
    let _ = places(
        &[head],
        &[TRACK],
        &[],
        0,
        SPACE,
        &ENCLOSURES,
        GRID,
        &square(0, 100),
        None,
        0,
        0,
    );
}

#[test]
fn squared_distances_keep_high_and_low_words_past_128_bits() {
    // The squares of the distances between the farthest points of 64 bits,
    // past 128 bits, 2 (2^64 - 1)^2, between two as far apart along x
    // alone, (2^64 - 1)^2, and between doubled coordinates past 64 bits, as
    // a mirror image's frame holds them, as high and low 128 bits.
    let (min, max) = (i128::from(i64::MIN), i128::from(i64::MAX));
    let far = squared((min, min), (max, max));
    let along = squared((min, 0), (max, 0));
    assert_eq!(
        far,
        (1, 340_282_366_920_938_463_389_587_631_136_930_004_994)
    );
    assert_eq!(
        along,
        (0, 340_282_366_920_938_463_426_481_119_284_349_108_225)
    );
    assert!(along < far);
    // 21778071482940061661655974875633165533184, 2^134.
    assert_eq!(squared((1 << 66, 0), (-(1 << 66), 0)), (64, 0));
    assert_eq!(squared((3, 4), (0, 0)), (0, 25));
}

#[test]
fn cut_places_hold_sums_and_reflections_past_64_bits() {
    // Size=1, space=1, grid=1: pitch=2. With zero enclosure, the
    // corner range is [x0,x1-1] x [y0,y1-1], intersected with bounds.
    // Each bounded interval below has length an integral number of
    // pitches, so centring leaves zero slack. Its lattice is low+2k,
    // by x then y; choosing the origin's lattice instead would miss it.
    // The wide shape's width=2^63 and the huge shape's reflections about
    // the corner have sums beyond i64; neither changes these bounds.
    let big = 1i64 << 62;
    let wide = rect(-big, -10, big, 10);
    let none = Enclosures {
        below: (0, 0),
        above: (0, 0),
    };
    let at = |shape: Rect, origin: Rect, bounds: Range| {
        places(
            &[shape],
            &[shape],
            &[],
            1,
            1,
            &none,
            1,
            &origin,
            Some(bounds),
            0,
            0,
        )
        .expect("on the grid")
    };
    assert_eq!(at(wide, rect(0, 0, 1, 1), (0, 0, 2, 0)), [(0, 0), (2, 0)]);
    let near: Vec<Place> = (-4..=6)
        .step_by(2)
        .flat_map(|x| [-2, 0, 2].map(|y| (x, y)))
        .collect();
    assert_eq!(at(wide, rect(0, 0, 1, 1), (-4, -2, 6, 2)), near);
    // Bounds [m-8,m-2]^2 give four coordinates m-8+2k on each axis,
    // k=0..3: sixteen positions, not just a count of sixteen cuts.
    let m = i64::MAX;
    let huge = rect(i64::MIN, i64::MIN, m, m);
    let corner = rect(m - 2, m - 2, m - 1, m - 1);
    let w = i128::from(m);
    // Reflection about corner's centre has doubled axis 2m-3.
    // Reflecting [-m-1,m] gives [m-3,3m-2], whose far edge passes i64.
    // The final bounded lattice alone cannot expose narrowing this
    // intermediate rectangle when the chosen frame is the unreflected one.
    let flip = Flip {
        x: Some(2 * w - 3),
        y: None,
        size: 1,
    };
    let image = flip.rect(&Box4::of(&huge));
    assert_eq!((image.x0, image.x1), (w - 3, 3 * w - 2));
    // Twice the centre of the bounding cuts is (m-8)+(m-2)+1=2m-9
    // on each axis; summing their coordinates in i64 would wrap.
    assert_eq!(
        centre(&[(w - 8, w - 8), (w - 2, w - 2)], 1),
        (2 * w - 9, 2 * w - 9)
    );
    let found = at(huge, corner, (w - 8, w - 8, w - 2, w - 2));
    let ends = [w - 8, w - 6, w - 4, w - 2];
    let expected: Vec<Place> = ends.iter().flat_map(|&x| ends.map(|y| (x, y))).collect();
    assert_eq!(found, expected);
    assert!(fits(&[wide], &[wide], &[], 1, 1, &none));
}

#[test]
fn negative_enclosures_allow_cut_places_past_64_bit_edges() {
    // Size=100, enclosure=-300 expands the corner range to
    // x=[top-200-300, top+300-100]=[top-500,top+200],
    // y=[-300,200+300-100]=[-300,400]. Pitch=100+100=200:
    // floor(700/200)+1=4 corners each way, spanning 600 and leaving
    // 100 slack, 50 each side. Hence x=top-450+200k and y=-250+200j,
    // k,j=0..3. Clamping to i64 would lose the last x column.
    let top = i64::MAX;
    let shape = rect(top - 200, 0, top, 200);
    let under = Enclosures {
        below: (-300, -300),
        above: (-300, -300),
    };
    let origin = rect(top - 150, 50, top - 50, 150);
    let found = places(
        &[shape],
        &[shape],
        &[],
        100,
        100,
        &under,
        1,
        &origin,
        None,
        0,
        0,
    )
    .expect("on the grid");
    let w = i128::from(top);
    let expected: Vec<Place> = [-450, -250, -50, 150]
        .into_iter()
        .flat_map(|x| [-250, -50, 150, 350].map(|y| (w + x, y)))
        .collect();
    assert_eq!(found, expected);
    assert!(found.iter().any(|p| p.0 > w));
}

/// The refusal of cuts `size` wide `space` apart whose pitch isn't
/// positive.
fn stacked(size: i128, space: i128) -> String {
    Refused::Pitch { size, space }.to_string()
}

#[test]
fn a_pitch_that_isnt_positive_is_refused_where_cuts_would_stand_on_each_other() {
    // A head 0.40 um by 0.46 of m1 under a track of m2, the single cut at
    // its middle, and cuts 260 nm wide at each space: refused where the
    // pitch is 0, as `centred` divides by it, and below 0, as `outward`
    // would take a place that its cuts leave free again and again; the
    // places where it is 5 nm or 60; and none at a pitch below 0 where
    // nothing fits, as `outward` finds no place.
    let head = [rect(0, 0, 400, 460)];
    let origin = rect(70, 100, 330, 360);
    let at = |space: i64| {
        places(
            &head,
            &[TRACK],
            &[],
            SIZE,
            space,
            &ENCLOSURES,
            GRID,
            &origin,
            None,
            0,
            0,
        )
    };
    assert_eq!(
        at(-260).unwrap_err().to_string(),
        "cuts 0.26 um wide and -0.26 um apart, whose pitch, 0 um, isn't positive, stand on \
         each other where the lowering places as many as fit"
    );
    assert_eq!(at(-265).unwrap_err().to_string(), stacked(260, -265));
    assert_eq!(
        stacked(260, -265),
        "cuts 0.26 um wide and -0.265 um apart, whose pitch, -0.005 um, isn't positive, stand \
         on each other where the lowering places as many as fit"
    );
    assert_eq!(
        at(-1000).unwrap_err().to_string(),
        "cuts 0.26 um wide and -1 um apart, whose pitch, -0.74 um, isn't positive, stand on \
         each other where the lowering places as many as fit"
    );
    let every_5: Vec<Place> = (0..29).map(|k| (5 * k, 100)).collect();
    assert_eq!(at(-255).expect("a positive pitch"), every_5);
    assert_eq!(
        at(-200).expect("a positive pitch"),
        [(10, 100), (70, 100), (130, 100)]
    );
    let none = places(
        &[rect(0, 0, 200, 200)],
        &[TRACK],
        &[],
        SIZE,
        -1000,
        &ENCLOSURES,
        GRID,
        &square(0, 0),
        None,
        0,
        0,
    );
    assert_eq!(none, Ok(Vec::new()));
}

#[test]
fn an_arrays_pitch_that_isnt_positive_is_refused_too() {
    // A square of m1 and m2 1.9 um across, the single cut at its middle,
    // the cuts 260 nm apart, an array of 4 x 4 or more apart by each array
    // space: refused where the array's pitch is 0, in `centred`, and below
    // 0, in `outward`'s pass over the array; the places where it is 160 nm
    // and GF180MCU's.
    let square_ = [rect(0, 0, 1900, 1900)];
    let origin = rect(820, 820, 1080, 1080);
    let at = |array_space: i64| {
        places(
            &square_,
            &square_,
            &[],
            SIZE,
            SPACE,
            &ENCLOSURES,
            GRID,
            &origin,
            None,
            array_space,
            ARRAY_CUTS,
        )
    };
    assert_eq!(at(-260).unwrap_err().to_string(), stacked(260, -260));
    assert_eq!(at(-265).unwrap_err().to_string(), stacked(260, -265));
    let grid_of = |xs: [i128; 3], ys: [i128; 3]| -> Vec<Place> {
        xs.iter().flat_map(|&x| ys.map(|y| (x, y))).collect()
    };
    assert_eq!(
        at(-100).expect("a positive pitch"),
        grid_of([300, 820, 1340], [300, 820, 1340])
    );
    let mut four = grid_of([40, 560, 1080], [300, 820, 1340]);
    four.extend([(1600, 300), (1600, 820), (1600, 1340)]);
    assert_eq!(at(ARRAY_SPACE).expect("GF180MCU's"), four);
}

#[test]
fn a_pair_at_a_pitch_that_isnt_positive_is_refused() {
    // `paired` alone, in a range 1,040 nm by 200 of places, about the
    // vertical through x = 650, which `places` reaches only past `outward`,
    // which refuses first: refused at a pitch of 0 and below; the places at
    // a pitch of 60 nm and 520.
    let within: [Span; 1] = [(0, 0, 1040, 200)];
    let origin = Box4::of(&rect(520, 0, 780, 260));
    let rank = Ranking::new(&origin, &within, 260, &[], &[]);
    let flip = [Flip {
        x: Some(1300),
        y: None,
        size: 260,
    }];
    let at = |space: i128| paired(&within, &[], 260, space, 5, &rank, &flip);
    assert_eq!(
        at(-260),
        Err(Refused::Pitch {
            size: 260,
            space: -260
        })
    );
    assert_eq!(
        at(-300),
        Err(Refused::Pitch {
            size: 260,
            space: -300
        })
    );
    assert_eq!(
        stacked(260, -300),
        "cuts 0.26 um wide and -0.3 um apart, whose pitch, -0.04 um, isn't positive, stand on \
         each other where the lowering places as many as fit"
    );
    let columns: Vec<i128> = (0..17).map(|k| 40 + 60 * k).collect();
    let every_60: Vec<Place> = columns
        .iter()
        .flat_map(|&x| [0, 60, 120, 180].map(|y| (x, y)))
        .collect();
    assert_eq!(at(-200), Ok(every_60));
    assert_eq!(at(260), Ok(vec![(0, 0), (520, 0), (1040, 0)]));
}

/// A place of these tests' own, within 64 bits, as a cut's rectangle's edge.
fn narrow(v: i128) -> i64 {
    i64::try_from(v).expect("a place of 64 bits")
}
