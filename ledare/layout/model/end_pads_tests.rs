// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reading's spans, components and candidates on gf180mcuD's via1 to m2,
//! whose cut is 0.26 um wide and whose pad reaches 60 nm past it; what
//! the old relaxed_rules_test.py tested through Python, the same definition, it
//! reads at more of its branches.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

/// gf180mcuD's rules, from the descriptor that the build compiled.
fn gf180() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let bytes = std::fs::read(file).expect("the descriptor's bytes");
    let pdk = Pdk::decode_from_slice(&bytes).expect("the descriptor decodes");
    Tech::new(pdk).expect("the descriptor has layout rules")
}

const CUT: Rect = Rect {
    x0: -130,
    y0: -130,
    x1: 130,
    y1: 130,
};

fn pads(rects: &[Rect]) -> Vec<Rect> {
    candidates_at_cut(&gf180(), "via1", &CUT, "m2", rects)
        .expect("the rules")
        .into_iter()
        .map(|c| c.pad)
        .collect()
}

#[test]
fn a_spans_edge_at_the_centre_is_through_it() {
    let rects = [Rect::new(-500, 0, 500, 280), Rect::new(-500, 280, 500, 400)];
    assert_eq!(span_at(&rects, 0, 0, false), Some((0, 400)));
    assert_eq!(span_at(&rects, 0, 600, false), None);
    assert_eq!(span_at(&rects, -10, 0, false), None);
}

#[test]
fn components_join_by_touching_edges_and_corners() {
    let rects = [
        Rect::new(-140, -140, 140, 140),
        Rect::new(140, 140, 300, 300),
        Rect::new(301, 301, 400, 400),
        Rect::new(1000, 1000, 1100, 1100),
    ];
    let found = landing_components(&rects, &CUT);
    assert_eq!(found, vec![vec![rects[0], rects[1]]]);
}

/// The scan that `landing_components` was, each rectangle that a component
/// adds compared with every one left: the answers that the sweep's must be.
fn scanned_components(rects: &[Rect], cut: &Rect) -> Vec<Vec<Rect>> {
    scanned(rects, cut).0
}

/// The scan's components, and how many rectangles it compared, which the
/// count tests hold the sweep's steps against.
fn scanned(rects: &[Rect], cut: &Rect) -> (Vec<Vec<Rect>>, usize) {
    let mut compared = 0;
    let mut remaining: Vec<Rect> = rects.to_vec();
    let mut components = Vec::new();
    while let Some(at) = remaining.iter().position(|r| overlaps(r, cut)) {
        let seed = remaining.remove(at);
        let mut component = vec![seed];
        let mut pending = vec![seed];
        while let Some(near) = pending.pop() {
            compared += remaining.len();
            let joined: Vec<Rect> = remaining
                .iter()
                .copied()
                .filter(|r| touches(r, &near))
                .collect();
            remaining.retain(|r| !touches(r, &near));
            component.extend(joined.iter().copied());
            pending.extend(joined);
        }
        components.push(component);
    }
    (components, compared)
}

/// A seeded generator of numbers, so that the scenes are the same at every
/// run (a linear congruential generator, Knuth's MMIX constants).
struct Seeded(u64);

impl Seeded {
    fn below(&mut self, bound: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        ((self.0 >> 33) % bound as u64) as i64
    }
}

/// On 3,000 seeded scenes the sweep's components are the scan's, in the
/// same order, each's rectangles in the same order: rectangles of many
/// sizes, some touching at an edge or a corner, some the same, some vast,
/// and some empty or inverted, a little or far, as `Rect::new` makes them.
#[test]
fn the_sweeps_components_are_the_scans() {
    let mut seeded = Seeded(1);
    for scene in 0..3000 {
        let count = 1 + seeded.below(60);
        let spread = [600, 3000, 20_000][scene % 3];
        let mut rects: Vec<Rect> = Vec::new();
        for _ in 0..count {
            let r = match seeded.below(20) {
                // The same as one before, or one touching its corner.
                0 if !rects.is_empty() => rects[seeded.below(rects.len() as i64) as usize],
                1 if !rects.is_empty() => {
                    let at = rects[seeded.below(rects.len() as i64) as usize];
                    Rect::new(at.x1, at.y1, at.x1 + 300, at.y1 + 300)
                }
                // Vast.
                2 => Rect::new(
                    -200_000_000,
                    seeded.below(400),
                    200_000_000,
                    400 + seeded.below(400),
                ),
                // Empty or inverted, a little or far.
                3 => {
                    let (x, y) = (seeded.below(spread), seeded.below(spread));
                    Rect::new(x, y, x - seeded.below(2), y + seeded.below(300))
                }
                4 => {
                    let (x, y) = (
                        seeded.below(spread) - spread / 2,
                        seeded.below(spread) - spread / 2,
                    );
                    Rect::new(x, y, x - seeded.below(800), y - seeded.below(800))
                }
                _ => {
                    let (x, y) = (
                        seeded.below(spread) - spread / 2,
                        seeded.below(spread) - spread / 2,
                    );
                    Rect::new(x, y, x + 1 + seeded.below(1500), y + 1 + seeded.below(1500))
                }
            };
            rects.push(r);
        }
        let cut = Rect::new(-130, -130, 130, 130);
        assert_eq!(
            landing_components(&rects, &cut),
            scanned_components(&rects, &cut),
            "scene {scene}: {rects:?}"
        );
    }
}

/// A staircase of 2,000 squares of 1 um, each touching the next at a
/// corner alone, the first over the cut: the component grows one
/// rectangle at a time. The sweep and the growth take a few dozen steps a
/// rectangle, where the scan compared each that it added with every one
/// left, 2,000,000 in all, which the bound would fail (commit 6ccc798ba: a
/// bar that a tooth finds first finds every other at once).
#[test]
fn a_chain_is_grown_in_a_few_looks_a_rectangle() {
    let n: i64 = 2000;
    let rects: Vec<Rect> = (0..n)
        .map(|i| Rect::new(1000 * i, 1000 * i, 1000 * i + 1000, 1000 * i + 1000))
        .collect();
    LOOKS.with(|looks| looks.set(0));
    let found = landing_components(&rects, &CUT);
    let looks = LOOKS.with(std::cell::Cell::get);
    let (expected, compared) = scanned(&rects, &CUT);
    assert_eq!(found, expected);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), rects.len());
    let bound = 256 * rects.len();
    assert!(rects.len() <= looks && looks < bound, "{looks} steps");
    assert!(compared > bound, "the scan's {compared}");
}

/// The steps that `landing_components` takes at `cut` among `rects`, its
/// components checked against the scan's.
fn steps(rects: &[Rect], cut: &Rect) -> (Vec<Vec<Rect>>, usize) {
    LOOKS.with(|looks| looks.set(0));
    let found = landing_components(rects, cut);
    let looks = LOOKS.with(std::cell::Cell::get);
    assert_eq!(found, scanned_components(rects, cut));
    (found, looks)
}

/// 10,000 squares of 1 nm, 2 nm apart, all over the cut and none touching
/// another: each seeds a component of its own. The sweep takes a few dozen
/// steps a square, where a grid's square of 2 um, which held them all, was
/// read whole for each seed, 50,005,000 (commit 6ccc798ba).
#[test]
fn disjoint_rectangles_in_one_square_take_a_few_steps_each() {
    let rects: Vec<Rect> = (0..10_000)
        .map(|i| {
            let (x, y) = (2 * (i % 100), 2 * (i / 100));
            Rect::new(x, y, x + 1, y + 1)
        })
        .collect();
    let cut = Rect::new(-10, -10, 210, 210);
    let (found, looks) = steps(&rects, &cut);
    assert_eq!(found.len(), rects.len());
    assert!(
        rects.len() <= looks && looks <= 256 * rects.len(),
        "{looks} steps"
    );
}

/// 10,000 rails across 40 cm, 2 nm apart, each over a tall cut and none
/// touching another: the sweep takes a few dozen steps a rail, where a
/// grid kept such vast rectangles apart and read them all for each seed,
/// 50,005,000 (commit 6ccc798ba).
#[test]
fn disjoint_rails_take_a_few_steps_each() {
    let rects: Vec<Rect> = (0..10_000)
        .map(|i| Rect::new(-200_000_000, 2 * i, 200_000_000, 2 * i + 1))
        .collect();
    let cut = Rect::new(-130, -10, 130, 20_010);
    let (found, looks) = steps(&rects, &cut);
    assert_eq!(found.len(), rects.len());
    assert!(
        rects.len() <= looks && looks <= 256 * rects.len(),
        "{looks} steps"
    );
}

/// Eight plates of 510 um, none over the cut: nothing seeds a component,
/// and nothing is swept, where a grid of 524,288 squares was built for
/// them (commit 6ccc798ba).
#[test]
fn no_seed_sweeps_nothing() {
    let rects: Vec<Rect> = (0..8)
        .map(|i| Rect::new(1000 + 600_000 * i, 1000, 511_000 + 600_000 * i, 511_000))
        .collect();
    let (found, looks) = steps(&rects, &CUT);
    assert!(found.is_empty());
    assert_eq!(looks, 0);
}

/// 1,000 rectangles nested from (0, 0) out to (1000 + i, 1500), all over
/// the cut: the first rectangle's lookup takes them all, a few hundred
/// steps a rectangle at most, where the sweep's pairs of them were every
/// pair, 3,017,000 steps (commit 6ccc798ba).
#[test]
fn nested_rectangles_are_taken_at_once() {
    let rects: Vec<Rect> = (0..1000).map(|i| Rect::new(0, 0, 1000 + i, 1500)).collect();
    let cut = Rect::new(100, 100, 360, 360);
    let (found, looks) = steps(&rects, &cut);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), rects.len());
    assert!(
        rects.len() <= looks && looks <= 256 * rects.len(),
        "{looks} steps"
    );
}

/// The nested rectangles, and an inverted one apart from them, from
/// x = 5,001 back to 5,000: the ordinary ones are taken from the index as
/// before, and the inverted one is read by each rectangle reached, a step
/// each, where any inverted rectangle sent the whole to the sweep's pairs,
/// 3,019,021 steps (commit 6ccc798ba).
#[test]
fn an_inverted_rectangle_apart_keeps_the_index() {
    let mut rects: Vec<Rect> = (0..1000).map(|i| Rect::new(0, 0, 1000 + i, 1500)).collect();
    rects.push(Rect::new(5001, 0, 5000, 1));
    let cut = Rect::new(100, 100, 360, 360);
    let (found, looks) = steps(&rects, &cut);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), 1000);
    assert!(
        rects.len() <= looks && looks <= 256 * rects.len(),
        "{looks} steps"
    );
}

/// An inverted rectangle reached from the cut, from x = 2,001 back to
/// 1,999, joins the ordinary rectangles that cover its span, as the touch
/// predicate reads it, and not one that only meets it; and an inverted one
/// joins another that covers it in the other axis.
#[test]
fn an_inverted_rectangle_reached_takes_what_covers_it() {
    let inverted = Rect::new(2001, -100, 1999, 100);
    let covering = Rect::new(1900, 50, 2100, 1000);
    let meeting_only = Rect::new(2000, 50, 2500, 1000);
    let across = Rect::new(1950, 900, 2050, 800);
    let rects = [inverted, covering, meeting_only, across];
    let cut = Rect::new(1870, -130, 2130, 130);
    assert_eq!(
        landing_components(&rects, &cut),
        scanned_components(&rects, &cut)
    );
}

/// 2,000 rectangles at one place over the cut: the first's lookup takes
/// them all, where every pair of them is a pair of the sweep's, 12,034,000
/// steps with each a box of its own.
#[test]
fn coincident_rectangles_are_taken_at_once() {
    let rects = vec![Rect::new(-140, -140, 140, 1000); 2000];
    let (found, looks) = steps(&rects, &CUT);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].len(), rects.len());
    assert!(
        rects.len() <= looks && looks <= 256 * rects.len(),
        "{looks} steps"
    );
}

/// An inverted rectangle, from x = 2,001 back to 1,999, joins the two
/// rectangles that cover its span, as the touch predicate reads it: the
/// line from the cut and a line above it, which don't touch. The sweep
/// reads its span, normalized, so that it finds the second, as the scan
/// did (commit 6ccc798ba).
#[test]
fn an_inverted_rectangle_joins_what_covers_it() {
    let line = Rect::new(-140, -140, 2100, 140);
    let inverted = Rect::new(2001, 100, 1999, 1100);
    let above = Rect::new(1950, 1000, 2050, 3000);
    let rects = [line, inverted, above];
    assert_eq!(
        landing_components(&rects, &CUT),
        vec![vec![line, inverted, above]]
    );
    assert_eq!(
        landing_components(&rects, &CUT),
        scanned_components(&rects, &CUT)
    );
}

#[test]
fn a_runs_end_asks_its_pad_and_a_run_through_none() {
    // An m2 line right from the cut, 0.28 um wide: the pad is the cut and
    // the line, each 60 nm wider.
    let end = [Rect::new(-140, -140, 2000, 140)];
    assert_eq!(pads(&end), vec![Rect::new(-190, -200, 190, 200)]);
    let through = [Rect::new(-2000, -140, 2000, 140)];
    assert_eq!(pads(&through), vec![]);
    // A line wider than twice the cut asks none.
    let wide = [Rect::new(-140, -300, 2000, 300)];
    assert_eq!(pads(&wide), vec![]);
}

#[test]
fn the_far_stations_metal_sets_the_pads_span() {
    // A branch up at 0.63 um, the far station's, widens the span that the
    // pad covers to the branch's top: the room's case.
    let branched = [
        Rect::new(-140, -140, 2000, 140),
        Rect::new(490, -140, 770, 280),
    ];
    assert_eq!(pads(&branched), vec![Rect::new(-190, -200, 190, 340)]);
}

#[test]
fn metal_in_the_corridor_asks_none() {
    // Metal of the line's 0.2 um behind the cut, in the corridor.
    let crowded = [
        Rect::new(-140, -140, 2000, 140),
        Rect::new(-400, -140, -300, 140),
        Rect::new(-300, -10, -140, 10),
    ];
    assert_eq!(pads(&crowded), vec![]);
}
