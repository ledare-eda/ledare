// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rounds' outcomes, their finishing and the enclosures' findings on
//! gf180mcuD's rules, each the old relaxed_rules.py's on the same shapes
//! before its port; the old relaxed_rules_test.py tested the rounds through `_core`.
//! The finishing's cases are the old relaxed_rules_test.py's tests of
//! `_withdrawn_notches`, whose helper is the crate's alone now.

use std::convert::Infallible;

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use relaxed_fill::{Drawn, Reading};
use relaxed_room::{Bases, DeckPlates, PlateMetal};

use super::*;

fn gf() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("GF180MCUD").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("it has layout rules")
}

fn r(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn s(layer: &str, x0: i64, y0: i64, x1: i64, y1: i64, net: &str) -> Kept {
    Kept {
        layer: layer.into(),
        rect: r(x0, y0, x1, y1),
        net: net.into(),
        relaxed_strip: false,
    }
}

fn own(shape: Kept) -> Scoped {
    Scoped::made(shape)
}

const BOX: Rect = Rect {
    x0: -3000,
    y0: -3000,
    x1: 3000,
    y1: 3000,
};

fn room(bbox: Rect) -> Room {
    Room {
        bbox,
        least: tech::LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: Default::default(),
        checked_sites: Vec::new(),
    }
}

/// The crate `relaxed_fill`'s reading of the landings at a cut, with no
/// drawings, as the old relaxed_rules.py's own readings (`Landings`).
struct Read(Reading);

impl Candidates<Infallible> for Read {
    fn read(
        &mut self,
        tech: &Tech,
        cut: usize,
        at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        let drawn = Drawn::new();
        Landings {
            reading: self.0,
            drawn: &drawn,
            directed: true,
        }
        .read(tech, cut, at, shapes)
    }
}

fn options<'a>(
    images: &'a HashMap<String, String>,
    groups: &'a [Vec<HashSet<String>>],
) -> Options<'a> {
    Options {
        images,
        matched_groups: groups,
        no_end_pads: &[],
        no_notch_fill: &[],
        stated_why: "no_end_pads",
        keep_pins: false,
        match_pads: false,
        cut_vias: None,
    }
}

/// Each outcome's cut, by its place, its pad and why.
fn outcomes(found: &[EndPad]) -> Vec<(usize, Option<Rect>, &str)> {
    found
        .iter()
        .map(|o| (o.cut, o.pad.as_ref().map(|p| p.shape.rect), o.why.as_str()))
        .collect()
}

/// The old relaxed_rules_test.py's
/// `EndPadsTest.test_a_pad_that_a_withdrawn_pad_covered_goes_without_too`:
/// two via1 cuts of a's along an m1 line, the lower beside
/// a's relaxed enclosure of the contact below, and y's metal down to its
/// right. The first reading pads both; the second reads the lower cut on
/// the wider line, whose pad y's metal leaves no room for, and the upper,
/// whose wider pad faces the enclosure across a gap that nothing fills
/// without the lower's, so `withdrawn_notches` withdraws the upper. Once
/// the upper is withdrawn, reconciliation revalidates the lower cut's
/// smaller surviving candidate (-190, -95)..(190, 285), which clears y and
/// leaves no notch, while the withdrawn upper stays unpadded. Without y's
/// metal, both are drawn.
#[test]
fn a_pad_that_a_withdrawn_pad_covered_goes_without_too() {
    let gf = gf();
    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let cuts = [own(lower.clone()), own(upper.clone())];
    // In `_in_order`'s order: layer, rectangle, net, a strip after.
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    let obstacles: Vec<Scoped> = [
        strip,
        s("m1", -130, -95, 130, 805, "a"),
        s("m1", 270, -740, 530, -340, "y"),
        lower,
        upper,
    ]
    .into_iter()
    .map(own)
    .collect();
    let images = HashMap::new();
    let found = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("an answer");
    assert_eq!(
        outcomes(&found),
        [
            (0, Some(r(-190, -95, 190, 285)), ""),
            (
                1,
                None,
                "same-net notch spacing, where a pad that a later reading withdrew covered the gap when this one or a pad tied to it was judged"
            )
        ]
    );
    // The drawing has no notch, which `Layout.finish` refuses and DRC
    // finds (the crate's `notch_sites`).
    let mut drawn: Vec<Kept> = obstacles.iter().map(|o| o.shape.clone()).collect();
    for o in &found {
        drawn.extend(o.pad.iter().map(|p| p.shape.clone()));
        drawn.extend(o.fills.iter().cloned());
    }
    assert_eq!(sites(&drawn), []);
    let without: Vec<Scoped> = obstacles
        .into_iter()
        .filter(|o| o.shape.net != "y")
        .collect();
    let found = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &cuts,
        &without,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("an answer");
    assert!(found.iter().all(|o| o.pad.is_some()), "{found:?}");
}

/// The old relaxed_rules_test.py's `_padded`: a via1 cut at (x, y) on the end of an
/// m1 line from the cell's nearer side along x, and its pad.
fn padded(cuts: &mut Vec<Scoped>, net: &str, x: i64, y: i64) -> EndPad {
    let line = if x > 0 {
        r(x, y - 140, x + 800, y + 140)
    } else {
        r(x - 800, y - 140, x, y + 140)
    };
    cuts.push(own(s("via1", x - 130, y - 130, x + 130, y + 130, net)));
    EndPad {
        cut: cuts.len() - 1,
        line: own(Kept {
            layer: "m1".into(),
            rect: line,
            net: net.into(),
            relaxed_strip: false,
        }),
        pad: Some(own(s("m1", x - 190, y - 190, x + 190, y + 190, net))),
        why: String::new(),
        fills: vec![],
    }
}

fn withdrawn(
    pads: Vec<EndPad>,
    cuts: &[Scoped],
    notch: Kept,
    images: &HashMap<String, String>,
    groups: &[Vec<HashSet<String>>],
) -> Vec<(Option<Rect>, String)> {
    let gf = gf();
    let mut obstacles = vec![own(notch)];
    obstacles.extend(pads.iter().map(|p| p.line.clone()));
    withdrawn_notches::<Infallible>(&gf, &gf, &room(BOX), pads, cuts, &obstacles, images, groups)
        .expect("an answer")
        .into_iter()
        .map(|o| (o.pad.map(|p| p.shape.rect), o.why))
        .collect()
}

fn nets(names: &[&str]) -> HashSet<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// The notch sites that `shapes` leave, as `Layout.finish` reads them
/// (`connectivity::notch_sites`): each a corner meeting or not.
fn sites(shapes: &[Kept]) -> Vec<bool> {
    let gf = gf();
    let read: Vec<spacing::Shape<'_>> = shapes
        .iter()
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    connectivity::notch_sites::<Infallible>(&read, &gf, None)
        .expect("an answer")
        .into_iter()
        .map(|site| site.points.is_some() && site.shapes.is_none())
        .collect()
}

/// a and b match, and b and c: a's pad stands across a notch from a's
/// metal, so a, b and then c go without, as each group's pads go alike or
/// not at all (`test_a_withdrawn_pad_s_matched_groups_go_without_in_turn`).
#[test]
fn a_withdrawn_pads_matched_groups_go_without_in_turn() {
    let mut cuts = Vec::new();
    let pads: Vec<EndPad> = [("a", -2000), ("b", 0), ("c", 2000)]
        .into_iter()
        .map(|(net, x)| padded(&mut cuts, net, x, 0))
        .collect();
    let groups = vec![
        vec![nets(&["a"]), nets(&["b"])],
        vec![nets(&["b"]), nets(&["c"])],
    ];
    let found = withdrawn(
        pads,
        &cuts,
        s("m1", -1710, -190, -1400, 190, "a"),
        &HashMap::new(),
        &groups,
    );
    assert_eq!(found, vec![(None, UNCOVERED_NOTCH.to_string()); 3]);
}

/// Four pads, each the others' images about the cell's centre lines: one
/// stands across a notch from its net's metal, so its images go without,
/// and theirs, the diagonal one among them
/// (`test_a_withdrawn_pad_s_mirror_images_go_without_in_turn`).
#[test]
fn a_withdrawn_pads_mirror_images_go_without_in_turn() {
    let mut cuts = Vec::new();
    let mut pads = Vec::new();
    for x in [-1000, 1000] {
        for y in [-1000, 1000] {
            pads.push(padded(&mut cuts, "n", x, y));
        }
    }
    let images: HashMap<String, String> = [("n".to_string(), "n".to_string())].into();
    let found = withdrawn(pads, &cuts, s("m1", 400, 810, 710, 1190, "n"), &images, &[]);
    assert_eq!(found, vec![(None, UNCOVERED_NOTCH.to_string()); 4]);
}

/// A pad whose corner stands 141 nm from a's metal, diagonally, under m1's
/// 230 nm space: no gap faces it, but the corner meeting is one that
/// `Layout.finish` refuses, so the pad goes without
/// (`test_a_pad_whose_corner_meets_its_net_s_metal_goes_without`).
#[test]
fn a_pad_whose_corner_meets_its_nets_metal_goes_without() {
    let mut cuts = Vec::new();
    let pad = padded(&mut cuts, "a", 0, 0);
    let corner = s("m1", 290, 290, 700, 700, "a");
    // With the pad, the drawing meets the corner at a corner site, which
    // `Layout.finish` refuses; without it, it is clean.
    let (line, drawn) = (
        pad.line.shape.clone(),
        pad.pad.clone().expect("a pad").shape,
    );
    assert_eq!(sites(&[line.clone(), drawn, corner.clone()]), [true]);
    assert_eq!(sites(&[line, corner.clone()]), Vec::<bool>::new());
    let found = withdrawn(vec![pad], &cuts, corner, &HashMap::new(), &[]);
    assert_eq!(found, [(None, UNCOVERED_NOTCH.to_string())]);
}

/// Two cuts on one rectangle but for `relaxed_strip`, which `_shape_key`
/// ties, come in the order in which they were first decided, as Python's
/// dict kept them, however often the rounds run, in either order given
/// (commit 3005a3253).
#[test]
fn ends_that_tie_come_in_the_order_decided() {
    let gf = gf();
    let images = HashMap::new();
    let cut = s("via1", -130, -130, 130, 130, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..cut.clone()
    };
    let line = s("m1", -140, -1000, 140, 190, "a");
    for (first, second) in [(&cut, &strip), (&strip, &cut)] {
        let cuts = [own(first.clone()), own(second.clone())];
        let obstacles = [own(line.clone()), own(first.clone())];
        for _ in 0..30 {
            let found = end_pads(
                &gf,
                &gf,
                &room(BOX),
                &cuts,
                &obstacles,
                &options(&images, &[]),
                &mut Read(Reading::EndPads),
            )
            .expect("an answer");
            let order: Vec<usize> = found.iter().map(|o| o.cut).collect();
            assert_eq!(order, [0, 1]);
        }
    }
}

/// A matched member's nets are a set: a pad's lookup among them is one,
/// however many nets the member has, where a list of them made N pads
/// against an N-net member quadratic (commit 3005a3253); and the pairs of
/// the proposals' shapes are each given once, none kept.
#[test]
fn a_matched_members_nets_are_looked_up_once_a_pad() {
    let n = 400;
    let nets_of =
        |prefix: &str| -> HashSet<String> { (0..n).map(|i| format!("{prefix}{i}")).collect() };
    let group = vec![nets_of("a"), nets_of("b")];
    let pads: Vec<Proposal> = (0..n)
        .map(|i| {
            let x = 2000 * i as i64;
            let cut = own(s("via1", x, 0, x + 260, 260, &format!("a{i}")));
            let pad = own(s("m1", x - 60, -60, x + 320, 320, &format!("a{i}")));
            Proposal {
                members: vec![(i, cut.clone(), cut, pad, String::new())],
                fills: vec![],
                axes: vec![],
                cluster: Some(i),
                partnered: BTreeSet::new(),
            }
        })
        .collect();
    let mut contested = BTreeMap::new();
    PROBES.with(|probes| probes.set(0));
    match_fills(&pads, &mut contested, std::slice::from_ref(&group), true);
    // Each pad looked up once in each of the two members, in the first
    // round, which withholds them all; the second finds none to look up.
    assert_eq!(PROBES.with(std::cell::Cell::get), 2 * n);
    assert_eq!(contested.len(), n);
    // The proposals' pads, 2 um apart, each in the next one's squares of the
    // index: each given once, with the next, as they are found.
    let gf = gf();
    let judge = Judge {
        room_tech: &gf,
        room: &room(r(-10_000, -10_000, 2_000 * n as i64, 10_000)),
    };
    let groups: Vec<Vec<Kept>> = pads.iter().map(Proposal::drawn).collect();
    PAIRS.with(|pairs| pairs.set(0));
    judge
        .pairs(&groups, |_, _, _, _| Ok(()))
        .expect("an answer");
    assert_eq!(PAIRS.with(std::cell::Cell::get), n - 1);
}

/// Withdrawn pads on one layer across the N nets of one matched group, a
/// member each: the group's pads on the layer are looked up once, N
/// lookups, where every pad visited looked them all up again, N² (commit 3005a3253's
/// re-check), and every pad is tied.
#[test]
fn a_matched_groups_pads_on_a_layer_are_looked_up_once() {
    let n = 300;
    let net = |i: usize| format!("n{i}");
    let group: Vec<HashSet<String>> = (0..n).map(|i| HashSet::from([net(i)])).collect();
    let x = |i: usize| 2000 * i as i64;
    let cuts: Vec<Scoped> = (0..n)
        .map(|i| own(s("via1", x(i), 0, x(i) + 260, 260, &net(i))))
        .collect();
    let outcomes: Vec<EndPad> = (0..n)
        .map(|i| EndPad {
            cut: i,
            line: own(s("m1", x(i) - 10, -1000, x(i) + 270, 320, &net(i))),
            pad: Some(own(s("m1", x(i) - 60, -60, x(i) + 320, 320, &net(i)))),
            why: String::new(),
            fills: vec![],
        })
        .collect();
    TIES.with(|ties| ties.set(0));
    let tied = tied_pads(
        &outcomes,
        &cuts,
        &BTreeSet::from([0]),
        &[],
        &HashMap::new(),
        std::slice::from_ref(&group),
    )
    .expect("an answer");
    assert_eq!(tied, (0..n).collect::<BTreeSet<usize>>());
    assert_eq!(TIES.with(std::cell::Cell::get), n);
}

/// The crate `relaxed_fill`'s reading of the landings at a cut among every
/// shape of its net, as the rounds gave them before their index: the
/// answers that the index's must be.
struct Whole(Reading);

impl Candidates<Infallible> for Whole {
    fn read(
        &mut self,
        tech: &Tech,
        _cut: usize,
        at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        let metals: Vec<Metal<'_>> = shapes.all().iter().map(|s| s.shape.metal()).collect();
        let found =
            relaxed_fill::landings(tech, self.0, &Drawn::new(), true, at.shape.metal(), &metals)?;
        let net = &at.shape.net;
        Ok(found
            .into_iter()
            .map(|(layer, line, pad, scope)| {
                let kept = |rect| Kept {
                    layer: layer.clone(),
                    rect,
                    net: net.clone(),
                    relaxed_strip: false,
                };
                let line_own = scope.is_empty();
                (
                    Scoped {
                        shape: kept(line),
                        scope,
                        source: 0,
                        own: line_own,
                    },
                    own(kept(pad)),
                )
            })
            .collect())
    }
}

/// 500 via1 cuts of one net, each on an m1 shape of its own and at the end
/// of a narrow m2 line of its own: each cut's reading inspects, in the
/// index, the shapes about it and the components at it, a few, not the
/// net's 1,500 at each (commit 3005a3253), and at least its own; and the
/// rounds answer as they did among the whole net, under both readings.
#[test]
fn a_nets_separate_vias_read_their_own_metal() {
    let gf = gf();
    let n: i64 = 500;
    let x = |i: i64| 2000 * i;
    let cuts: Vec<Scoped> = (0..n)
        .map(|i| own(s("via1", x(i) - 130, -130, x(i) + 130, 130, "a")))
        .collect();
    let mut shapes: Vec<Scoped> = cuts.clone();
    for i in 0..n {
        shapes.push(own(s("m1", x(i) - 200, -200, x(i) + 200, 200, "a")));
        shapes.push(own(s("m2", x(i) - 140, -140, x(i) + 140, 1500, "a")));
    }
    let bbox = r(-3000, -3000, x(n) + 3000, 3000);
    let images = HashMap::new();
    for reading in [Reading::Enclosures, Reading::EndPads] {
        let whole = end_pads(
            &gf,
            &gf,
            &room(bbox),
            &cuts,
            &shapes,
            &options(&images, &[]),
            &mut Whole(reading),
        )
        .expect("an answer");
        EACH_READING.with(|each| each.borrow_mut().clear());
        let indexed = end_pads(
            &gf,
            &gf,
            &room(bbox),
            &cuts,
            &shapes,
            &options(&images, &[]),
            &mut Read(reading),
        )
        .expect("an answer");
        let each = EACH_READING.with(|each| each.borrow().clone());
        assert_eq!(indexed, whole, "{reading:?}");
        assert!(!indexed.is_empty(), "{reading:?}");
        assert!(each.len() >= cuts.len(), "{} readings", each.len());
        // The entries of a few grid squares about the cut, its own and its
        // neighbours', on each conductor: at most 40 a reading here, where
        // the whole net was 1,500; and at least its own, which the index
        // finds, so that a reading that went round it, scanning its
        // bucket, counts none. Each reading's own count, not their mean.
        for (n, inspected) in each.iter().enumerate() {
            assert!(
                (1..=40).contains(inspected),
                "{reading:?}: reading {n} inspected {inspected}"
            );
        }
    }
}

/// A via1 cut at the end of an m1 line, among 2,000 more via1 shapes of
/// its net at its place: the end pads read the components of m1 and m2,
/// the guideline's conductors at via1, and so build those alone, never
/// via1's, whose coincident shapes would each be compared with every
/// other, 2,000,000 (commit 6ccc798ba); the enclosures build none.
#[test]
fn components_are_built_for_the_conductors_asked_alone() {
    let gf = gf();
    let cuts = vec![own(s("via1", -130, -130, 130, 130, "a"))];
    let mut shapes: Vec<Scoped> = (0..2000)
        .map(|_| own(s("via1", -130, -130, 130, 130, "a")))
        .collect();
    shapes.push(own(s("m1", -140, -1000, 140, 190, "a")));
    let images = HashMap::new();
    for (reading, most) in [(Reading::EndPads, 100), (Reading::Enclosures, 0)] {
        JOINS.with(|joins| joins.set(0));
        end_pads(
            &gf,
            &gf,
            &room(BOX),
            &cuts,
            &shapes,
            &options(&images, &[]),
            &mut Read(reading),
        )
        .expect("an answer");
        let joins = JOINS.with(std::cell::Cell::get);
        assert!(joins <= most, "{reading:?}: {joins} joins");
    }
}

/// A via1 cut at the end of an m2 line drawn 500 times over at one place,
/// a conductor that the end pads ask for: their first reading of its
/// components builds them of the sweep's pairs, the 500 one box to it, a
/// few steps a shape, where adding each to the index's components compared
/// it with every coincident one, 250,501 in all (commit 6ccc798ba); and the
/// rounds answer as the whole net's reading does.
#[test]
fn coincident_shapes_build_their_components_in_a_few_steps_each() {
    let gf = gf();
    let n = 500;
    let cuts = vec![own(s("via1", -130, -130, 130, 130, "a"))];
    let mut shapes = cuts.clone();
    for _ in 0..n {
        shapes.push(own(s("m2", -140, -140, 140, 1500, "a")));
    }
    let images = HashMap::new();
    let pads = |candidates: &mut dyn Candidates<Infallible>| {
        end_pads(
            &gf,
            &gf,
            &room(BOX),
            &cuts,
            &shapes,
            &options(&images, &[]),
            candidates,
        )
        .expect("an answer")
    };
    let whole = pads(&mut Whole(Reading::EndPads));
    JOINS.with(|joins| joins.set(0));
    let indexed = pads(&mut Read(Reading::EndPads));
    let joins = JOINS.with(std::cell::Cell::get);
    assert_eq!(indexed, whole);
    assert!(!indexed.is_empty());
    assert!(n <= joins && joins <= 4 * n, "{joins} steps");
}

/// An m2 line from a via1 cut, an inverted bridge from x = 2,001 back to
/// 1,999 below it, across a square's edge, and a line below the bridge,
/// which the bridge joins to the first, as the touch predicate reads it:
/// the end pads read the three as one component, as the whole net's
/// reading does, and pad nothing, where a component of the line alone
/// asked a pad (commit 6ccc798ba).
#[test]
fn an_inverted_bridge_joins_as_the_whole_net_reads() {
    let gf = gf();
    let cuts = vec![own(s("via1", 1870, -130, 2130, 130, "a"))];
    let mut shapes = cuts.clone();
    shapes.push(own(s("m2", 1860, -140, 2140, 1000, "a")));
    shapes.push(own(Kept {
        layer: "m2".into(),
        rect: Rect::new(2001, -250, 1999, 0),
        net: "a".into(),
        relaxed_strip: false,
    }));
    shapes.push(own(s("m2", 1860, -1000, 2140, -200, "a")));
    let images = HashMap::new();
    let pads = |candidates: &mut dyn Candidates<Infallible>| {
        end_pads(
            &gf,
            &gf,
            &room(BOX),
            &cuts,
            &shapes,
            &options(&images, &[]),
            candidates,
        )
        .expect("an answer")
    };
    let whole = pads(&mut Whole(Reading::EndPads));
    assert_eq!(pads(&mut Read(Reading::EndPads)), whole);
    assert!(
        whole.iter().all(|outcome| outcome.pad.is_none()),
        "{whole:?}"
    );
}

/// A MIM capacitor's array of cuts between its plates, one net: the
/// reading of the landings at each cut takes the net's shapes on its
/// landing conductors by their index, not the net's thousands of cuts at
/// each (commit 2d208e41a), in the rounds, their finishing and the enclosures' check
/// alike: for the enclosures the m5 plate, on the one conductor of the cut
/// that gf180mcuD gives a relaxed enclosure (capm is no metal), and for
/// the end pads none, as it names no conductor at capm_via.
#[test]
fn a_capacitors_cuts_read_its_plates_alone() {
    let gf = gf();
    let (n, pitch) = (40, 760);
    let cuts: Vec<Scoped> = (0..n * n)
        .map(|i| {
            let (x, y) = ((i % n) * pitch, (i / n) * pitch);
            own(s("capm_via", x, y, x + 260, y + 260, "top"))
        })
        .collect();
    let far = n * pitch + 1000;
    let plates = [
        own(s("capm", -1000, -1000, far, far, "top")),
        own(s("m5", -1000, -1000, far, far, "top")),
    ];
    let shapes: Vec<Scoped> = cuts.iter().chain(&plates).cloned().collect();
    let bbox = r(-2000, -2000, far + 1000, far + 1000);
    // Each reading's entries inspected.
    let counted = |read: &mut dyn FnMut()| {
        EACH_READING.with(|each| each.borrow_mut().clear());
        read();
        EACH_READING.with(|each| each.borrow().clone())
    };
    let images = HashMap::new();
    for (reading, given) in [(Reading::Enclosures, 1), (Reading::EndPads, 0)] {
        let each = counted(&mut || {
            end_pads(
                &gf,
                &gf,
                &room(bbox),
                &cuts,
                &shapes,
                &options(&images, &[]),
                &mut Read(reading),
            )
            .expect("an answer");
        });
        // Each cut read in the first round at least; the plate inspected
        // once in each square of the index about the cut, at most four, in
        // each reading.
        assert!(each.len() >= cuts.len(), "{} readings", each.len());
        for inspected in &each {
            assert!(
                (given..=4 * given).contains(inspected),
                "{reading:?}: {inspected} inspected"
            );
        }
    }
    let each = counted(&mut || {
        enclosure_findings(
            &gf,
            &gf,
            &room(bbox),
            &cuts,
            &shapes,
            &[],
            &[],
            &mut Read(Reading::Enclosures),
        )
        .map_err(|_| "no answer")
        .expect("an answer");
    });
    assert_eq!(each.len(), cuts.len());
    for inspected in &each {
        assert!((1..=4).contains(inspected), "{inspected} inspected");
    }
}

/// Mirroring joins a pair, four at the corners of a rectangle, closed
/// under both mirrors, and three of those four, which aren't; a candidate
/// whose images aren't among them stands alone, closed
/// (the old relaxed_rules.py's `_mirror_groups`).
#[test]
fn mirroring_joins_pairs_and_corners_closed_or_not() {
    let x = (Axis::X, 0);
    let y = (Axis::Y, 0);
    // Corner k's image about x is k ^ 1, about y k ^ 2.
    let corners = |present: &[u8]| -> Vec<MirrorGroup> {
        let keys: Vec<u8> = present.to_vec();
        let images: Vec<Vec<(Mirror, u8)>> = present
            .iter()
            .map(|&k| vec![(x, k ^ 1), (y, k ^ 2)])
            .collect();
        mirror_groups(&keys, &images)
    };
    assert_eq!(
        corners(&[0, 1, 2, 3]),
        [MirrorGroup {
            numbers: vec![0, 1, 2, 3],
            axes: vec![x, y],
            closed: true,
        }]
    );
    assert_eq!(
        corners(&[0, 1, 2]),
        [MirrorGroup {
            numbers: vec![0, 1, 2],
            axes: vec![x, y],
            closed: false,
        }]
    );
    // A pair about x, and a lone corner apart from them, by its key.
    assert_eq!(
        corners(&[0, 1, 6]),
        [
            MirrorGroup {
                numbers: vec![0, 1],
                axes: vec![x],
                closed: true,
            },
            MirrorGroup {
                numbers: vec![2],
                axes: vec![],
                closed: true,
            },
        ]
    );
}

fn statement(kind: Relaxed, nets: &[&str], layers: &[&str], at: &[&str]) -> Relaxation {
    Relaxation {
        kind,
        nets: nets.iter().map(|n| n.to_string()).collect(),
        layers: layers.iter().map(|l| l.to_string()).collect(),
        why: "why".into(),
        at: at.iter().map(|a| a.to_string()).collect(),
    }
}

/// A statement covers a line by its net and layer, and a `NoEndPads` that
/// names vias only a cut that one of them drew; never a cut or a line that
/// another drawing drew (the old relaxed_rules.py's `covers`).
#[test]
fn a_statement_covers_the_cells_own_ends_by_net_layer_and_via() {
    let line = own(s("m1", 0, 0, 280, 2000, "a"));
    let cut = own(s("via1", 10, 10, 270, 270, "a"));
    let vias: HashMap<(String, Rect), String> =
        [(("via1".to_string(), cut.shape.rect), "V1".to_string())].into();
    let pads = |nets: &[&str], layers: &[&str], at: &[&str]| {
        statement(Relaxed::NoEndPads, nets, layers, at)
    };
    assert!(covers(&pads(&[], &[], &[]), &line, Some(&cut), None));
    assert!(covers(&pads(&["a"], &["m1"], &[]), &line, None, None));
    assert!(!covers(&pads(&["b"], &[], &[]), &line, Some(&cut), None));
    assert!(!covers(&pads(&[], &["m2"], &[]), &line, Some(&cut), None));
    assert!(covers(
        &pads(&[], &[], &["V1"]),
        &line,
        Some(&cut),
        Some(&vias)
    ));
    assert!(!covers(
        &pads(&[], &[], &["V2"]),
        &line,
        Some(&cut),
        Some(&vias)
    ));
    assert!(!covers(&pads(&[], &[], &["V1"]), &line, Some(&cut), None));
    assert!(!covers(&pads(&[], &[], &["V1"]), &line, None, Some(&vias)));
    // Another kind names no vias, whatever its `at`.
    let fills = statement(Relaxed::NoNotchFill, &[], &[], &["V2"]);
    assert!(covers(&fills, &line, Some(&cut), Some(&vias)));
    let theirs = Scoped {
        scope: "X1".into(),
        ..cut.clone()
    };
    assert!(!covers(&pads(&[], &[], &[]), &line, Some(&theirs), None));
    let their_line = Scoped {
        scope: "X1".into(),
        ..line.clone()
    };
    assert!(!covers(&pads(&[], &[], &[]), &their_line, Some(&cut), None));
}

/// The old routing/lowering/end_rooms_test.py's
/// `EndRoomsTest.test_a_statement_at_vias_covers_the_cuts_that_they_drew`,
/// which tested the old relaxed_rules.py's `covers` until it went (E-3): G13 reads
/// which via drew a cut from the cell's named cuts, so that a statement of
/// `no_end_pads` at vias covers the cuts that they drew, and one of no vias
/// covers every cut.
#[test]
fn a_statement_at_vias_covers_the_cuts_that_they_drew() {
    let line = own(s("m2", 0, 0, 2000, 280, "link"));
    let cut = own(s("via1", 0, 10, 260, 270, "link"));
    let other = own(s("via1", 1700, 10, 1960, 270, "link"));
    let vias: HashMap<(String, Rect), String> = [
        (("via1".to_string(), cut.shape.rect), "va".to_string()),
        (("via1".to_string(), other.shape.rect), "vb".to_string()),
    ]
    .into();
    let stated = Relaxation {
        why: "the test's via".into(),
        ..statement(Relaxed::NoEndPads, &["link"], &[], &["va"])
    };
    assert!(covers(&stated, &line, Some(&cut), Some(&vias)));
    assert!(!covers(&stated, &line, Some(&other), Some(&vias)));
    let whole = Relaxation {
        why: "every via".into(),
        ..statement(Relaxed::NoEndPads, &["link"], &[], &[])
    };
    assert!(covers(&whole, &line, Some(&other), Some(&vias)));
}

/// The old relaxed_rules_test.py's `test_a_cut_without_room_records_why`'s check: a
/// via2 in a 280 nm m2 line, 10 nm on each side, has room for its relaxed
/// enclosure's pad, which a `least_enclosures` statement explains, or the
/// pass's outcome, or nothing; the finding the relaxed ends' 70 nm and
/// the 1,870 nm that the line's ends reach.
#[test]
fn an_enclosure_finding_says_what_explains_it() {
    let gf = gf();
    let cut = s("via2", -130, -130, 130, 130, "a");
    let line = s("m2", -140, -2000, 140, 2000, "a");
    let cuts = [own(cut.clone())];
    let finished = vec![own(line.clone()), own(cut.clone())];
    let stated = [Relaxation {
        why: "measured coupling".into(),
        ..statement(Relaxed::LeastEnclosures, &["a"], &["m2"], &[])
    }];
    let found = |outcomes: &[(Kept, String, String)], statements: &[Relaxation]| {
        enclosure_findings(
            &gf,
            &gf,
            &room(BOX),
            &cuts,
            &finished,
            outcomes,
            statements,
            &mut Read(Reading::Enclosures),
        )
        .map_err(|_| "no answer")
        .expect("an answer")
    };
    let target = Kept {
        layer: "m2".into(),
        ..cut.clone()
    };
    let finding = |explained: Explained| Finding {
        line: target.clone(),
        target: 70,
        drawn: 1870,
        explained,
    };
    assert_eq!(
        found(&[], &stated),
        [finding(Explained::Stated("measured coupling".into()))]
    );
    let outcome = (cut.clone(), "m2".to_string(), "a reason".to_string());
    assert_eq!(
        found(&[outcome], &[]),
        [finding(Explained::Outcome("a reason".into()))]
    );
    assert_eq!(found(&[], &[]), [finding(Explained::Unexplained)]);
}

// The old relaxed_rules_test.py's `GrownPlateTest`'s cases of the end pads, ported
// (E-1a): pads at cuts beside a gf180mcuD MIM unit, 5 um square, its bottom
// plate of net bot enclosing its top plate by 0.6 um, which must keep
// MIMTM.1's 1.2 um from the plate as its decks grow it, by the crate's
// `end_pads`, each cut's landing the case's own, as its `read` gave it.

/// The case's landings, by their cut's rectangle: each a line and its pad
/// (the old relaxed_rules_test.py's `pads`, which its `read` gave of a via4).
struct Given(Vec<(Rect, Kept, Kept)>);

impl Candidates<Infallible> for Given {
    fn read(
        &mut self,
        _tech: &Tech,
        _cut: usize,
        at: &Scoped,
        _shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        if at.shape.layer != "via4" {
            return Ok(vec![]);
        }
        Ok((self.0.iter())
            .filter(|(cut, _, _)| *cut == at.shape.rect)
            .map(|(_, line, pad)| (own(line.clone()), own(pad.clone())))
            .collect())
    }
}

/// The room of a box, the capacitor bases of `shapes` and the plates that
/// their decks grow, as the old relaxed_rules.py's `capacitor_spacing` and
/// `grown_plates` read them (the drawing program's `room_of`).
fn plate_room(tech: &Tech, bbox: Rect, shapes: &[Kept]) -> Room {
    let viewed: Vec<spacing::Shape> = (shapes.iter())
        .map(|k| spacing::Shape {
            layer: &k.layer,
            rect: k.rect,
            net: &k.net,
        })
        .collect();
    let bases = Bases::new(
        spacing::capacitor_spaces(tech, &viewed)
            .into_iter()
            .map(|(i, space)| ((shapes[i].layer.clone(), shapes[i].rect), space)),
    );
    let plates: Vec<relaxed_room::Plate> = spacing::deck_plates(tech, &viewed)
        .into_iter()
        .map(|p| relaxed_room::Plate {
            layer: p.layer.to_string(),
            space: p.space,
            parts: p
                .parts
                .iter()
                .map(|(_, part, reach)| (*part, *reach))
                .collect(),
        })
        .collect();
    let mut reaches: Vec<(String, Rect)> = Vec::new();
    for plate in &plates {
        let mut seen: Vec<Rect> = Vec::new();
        for &(_, reach) in &plate.parts {
            if !seen.contains(&reach) {
                seen.push(reach);
                reaches.push((
                    plate.layer.clone(),
                    r(
                        reach.x0 - plate.space,
                        reach.y0 - plate.space,
                        reach.x1 + plate.space,
                        reach.y1 + plate.space,
                    ),
                ));
            }
        }
    }
    let plate_metal: Vec<Kept> = (shapes.iter())
        .filter(|k| {
            reaches
                .iter()
                .any(|(l, w)| k.layer == *l && k.rect.overlaps(w))
        })
        .cloned()
        .collect();
    let mut room = room(bbox);
    room.capacitor_bases = bases;
    room.deck_plates = plates.into();
    room.plate_metal = plate_metal.into();
    room
}

#[test]
fn two_end_pads_keep_the_plates_space_together() {
    // GrownPlateTest.test_two_end_pads_keep_the_plates_space_together: a
    // leg of the plate's metal right of it, within the reach, and a line
    // of the plate's net up and right of it, each with a via4 whose pad G13
    // reads: the leg's spans it, 60 nm above and below, touching the plate,
    // so that it grows the plate within the reach; the line's reaches 15 nm
    // left of it. Each pad alone keeps 1.2 um; the two together stood 1.199
    // um apart. Both go without, as two pads that want the same room do.
    let gf = gf();
    let leg = s("m4", 5600, 2400, 6060, 2680, "bot");
    let wire = s("m4", 7274, 2740, 7554, 4000, "bot");
    let on_leg = s("via4", 5700, 2410, 5960, 2670, "bot");
    let on_wire = s("via4", 7284, 2750, 7544, 3010, "bot");
    let shapes = vec![
        s("capm", 0, 0, 5000, 5000, "top"),
        s("m4", -600, -600, 5600, 5600, "bot"),
        leg.clone(),
        wire.clone(),
        on_leg.clone(),
        on_wire.clone(),
    ];
    let given = || {
        Given(vec![
            (
                on_leg.rect,
                leg.clone(),
                s("m4", 5600, 2340, 6060, 2740, "bot"),
            ),
            (
                on_wire.rect,
                wire.clone(),
                s("m4", 7259, 2740, 7554, 3020, "bot"),
            ),
        ])
    };
    let room = plate_room(&gf, r(-5000, -5000, 12000, 10000), &shapes);
    let obstacles: Vec<Scoped> = shapes.iter().cloned().map(own).collect();
    let images = HashMap::new();
    for (cuts, drawn) in [
        (vec![on_leg.clone()], vec![true]),
        (vec![on_wire.clone()], vec![true]),
        (vec![on_leg.clone(), on_wire.clone()], vec![false, false]),
    ] {
        let cuts: Vec<Scoped> = cuts.into_iter().map(own).collect();
        let found = end_pads(
            &gf,
            &gf,
            &room,
            &cuts,
            &obstacles,
            &options(&images, &[]),
            &mut given(),
        )
        .expect("an answer");
        let padded: Vec<bool> = found.iter().map(|o| o.pad.is_some()).collect();
        assert_eq!(padded, drawn, "{:?}", outcomes(&found));
        if cuts.len() == 2 {
            assert!(
                found.iter().all(|o| o.why
                    == "a neighbouring cut's pad wants the same room, and neither takes it"),
                "{:?}",
                outcomes(&found)
            );
        }
    }
}

#[test]
fn a_mirrored_pair_of_pads_keeps_the_plates_space() {
    // GrownPlateTest.test_a_mirrored_pair_of_pads_keeps_the_plates_space: a
    // cell mirrored about y = 6.53 um, its net bot its own image: a leg of
    // the plate's metal up from a unit's plate to a via4 at its end, whose
    // pad, touching the plate, runs 50 nm past the leg's end, so that it
    // grows the plate within the reach; and the leg's image, a line of bot
    // that no plate holds, with its via's pad, the pad's image. Each pad
    // alone keeps 1.2 um, 1.21 um; the two, one mirrored group that one
    // reading judges together, stood 1.16 um apart. On the finished
    // geometry both go without, saying the plate's space.
    let gf = gf();
    let leg = s("m4", 2360, 5600, 2640, 5900, "bot");
    let image = s("m4", 2360, 7160, 2640, 7460, "bot");
    let cut = s("via4", 2370, 5630, 2630, 5890, "bot");
    let cut_image = s("via4", 2370, 7170, 2630, 7430, "bot");
    let shapes = vec![
        s("capm", 0, 0, 5000, 5000, "top"),
        s("m4", -600, -600, 5600, 5600, "bot"),
        leg.clone(),
        image.clone(),
        cut.clone(),
        cut_image.clone(),
    ];
    let mut given = Given(vec![
        (cut.rect, leg, s("m4", 2300, 5570, 2700, 5950, "bot")),
        (
            cut_image.rect,
            image,
            s("m4", 2300, 7110, 2700, 7490, "bot"),
        ),
    ]);
    let room = plate_room(&gf, r(-8000, -2000, 13000, 15060), &shapes);
    let obstacles: Vec<Scoped> = shapes.iter().cloned().map(own).collect();
    let images: HashMap<String, String> = [("bot".to_string(), "bot".to_string())].into();
    let cuts: Vec<Scoped> = [cut, cut_image].into_iter().map(own).collect();
    let found = end_pads(
        &gf,
        &gf,
        &room,
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut given,
    )
    .expect("an answer");
    let got: Vec<(bool, &str)> = found
        .iter()
        .map(|o| (o.pad.is_some(), o.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [
            (false, "the MIM plate's space"),
            (false, "the MIM plate's space")
        ]
    );
}

// The old relaxed_rules_test.py's `EndPadTest` and `EndPadsTest`, ported (E-1b):
// the readings of a cut's end pads, the judgement of one, and the pad
// loop: mirrored cuts padded both or neither, whatever their order, and
// each cut's end judged once.

/// `shapes` in the old relaxed_rules.py's `_in_order`'s order, by layer, rectangle
/// and net, a drawn one before a relaxed strip, then by source, as its
/// `end_pads` took its obstacles.
fn ordered(mut shapes: Vec<Scoped>) -> Vec<Scoped> {
    shapes.sort_by_key(|o| {
        let q = o.shape.rect;
        let key = (o.shape.layer.clone(), q.x0, q.y0, q.x1, q.y1);
        (key, o.shape.net.clone(), o.shape.relaxed_strip, o.source)
    });
    shapes
}

/// The old relaxed_rules.py's `end_pad_candidates_at_cut`, the crate
/// `relaxed_fill`'s reading: each landing at `cut` among `shapes`, its
/// layer, its line and its pad.
fn candidates_at(cut: &Kept, shapes: &[Kept]) -> Vec<(String, Rect, Rect)> {
    let metal: Vec<relaxed_room::Metal<'_>> = shapes.iter().map(Kept::metal).collect();
    relaxed_fill::end_pad_candidates(&gf(), cut.metal(), &metal).expect("an answer")
}

/// The old relaxed_rules_test.py's `_judged`'s reading: the one landing given, a
/// line and its pad, at any cut.
struct OneLanding(Kept, Kept);

impl Candidates<Infallible> for OneLanding {
    fn read(
        &mut self,
        _tech: &Tech,
        _cut: usize,
        _at: &Scoped,
        _shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        Ok(vec![(own(self.0.clone()), own(self.1.clone()))])
    }
}

/// The old relaxed_rules_test.py's `_judged`: the outcome of `cut`'s end pad
/// `pad`, at the end of `line`, among `obstacles`, as `end_pads` judges a
/// pad that its candidates give and no mirror image joins.
fn judged(cut: &Kept, line: &Kept, pad: &Kept, obstacles: &[Kept], room: &Room) -> EndPad {
    let gf = gf();
    let images = HashMap::new();
    let obstacles = ordered(obstacles.iter().cloned().map(own).collect());
    let mut found = end_pads(
        &gf,
        &gf,
        room,
        &[own(cut.clone())],
        &obstacles,
        &options(&images, &[]),
        &mut OneLanding(line.clone(), pad.clone()),
    )
    .expect("an answer");
    assert_eq!(found.len(), 1, "{found:?}");
    found.remove(0)
}

#[test]
fn a_pad_only_at_a_line_at_most_twice_the_cuts_width() {
    // EndPadTest.test_a_pad_only_at_a_line_at_most_twice_the_cuts_width.
    let cut = s("via1", -130, -130, 130, 130, "a");
    let narrow = s("m1", -140, -1000, 140, 190, "a");
    let wide = s("m1", -300, -1000, 300, 190, "a");
    assert_eq!(candidates_at(&cut, &[narrow]).len(), 1);
    assert_eq!(candidates_at(&cut, &[wide]), []);
}

#[test]
fn a_contact_pads_poly_but_not_m1() {
    // EndPadTest.test_a_contact_pads_poly_but_not_m1: DMF.5's deck reads a
    // contact on poly, not the m1 above it, as an S/D strap's contacts
    // have.
    let cut = s("contact", -110, -110, 110, 110, "a");
    let metal = s("m1", -115, -1000, 115, 170, "a");
    let poly = s("poly", -140, -1000, 140, 180, "a");
    assert_eq!(candidates_at(&cut, &[metal]), []);
    let layers: Vec<String> = (candidates_at(&cut, &[poly]).into_iter())
        .map(|(layer, ..)| layer)
        .collect();
    assert_eq!(layers, ["poly"]);
}

#[test]
fn a_gate_whose_edge_is_under_its_heads_contact_is_its_line() {
    // EndPadTest.test_a_gate_whose_edge_is_under_its_heads_contact_is_its_line:
    // a gate head's first contact whose centre is over its gate's edge, as
    // a row of 0.35 um gates on gf180mcuD draws it at the left end and its
    // mirror image at the right, is the end of the gate's line on both
    // sides, as the deck reads it (DMF.5's `span_at` takes a span whose
    // edge is at the centre), and the pads are each other's images.
    let mut shapes = vec![s("poly", -38890, 1725, 38890, 2085, "g")];
    for x in [-38890, -38020, 37670, 38540] {
        shapes.push(s("poly", x, 1725, x + 350, 7405, "g"));
    }
    let cuts = [
        s("contact", -38650, 1795, -38430, 2015, "g"),
        s("contact", 38430, 1795, 38650, 2015, "g"),
    ];
    let pads: Vec<Vec<Rect>> = (cuts.iter())
        .map(|cut| {
            (candidates_at(cut, &shapes).into_iter())
                .map(|(.., pad)| pad)
                .collect()
        })
        .collect();
    assert_eq!(
        pads,
        [
            vec![r(-38960, 1725, -38470, 2085)],
            vec![r(38470, 1725, 38960, 2085)]
        ]
    );
}

#[test]
fn a_pad_reads_only_the_metal_joined_to_its_cut() {
    // EndPadTest.test_a_pad_reads_only_the_metal_joined_to_its_cut.
    let cut = s("via1", 0, 0, 260, 260, "a");
    let landing = s("m1", -700, -70, 260, 330, "a");
    let separate = s("m1", 250, 900, 530, 2400, "a");
    let found: Vec<(String, Rect)> = (candidates_at(&cut, &[landing.clone(), separate.clone()])
        .into_iter())
    .map(|(layer, _, pad)| (layer, pad))
    .collect();
    assert_eq!(found, [("m1".to_string(), r(-60, -130, 320, 390))]);
    let bridge = s("m1", 250, 330, 530, 900, "a");
    assert_eq!(candidates_at(&cut, &[landing, bridge, separate]), []);
}

#[test]
fn a_pad_keeps_a_corner_overlap_wide() {
    // EndPadTest.test_a_pad_keeps_a_corner_overlap_wide.
    let line = s("m2", 0, 0, 1200, 280, "vss");
    let pad = s("m2", -480, -320, 40, 70, "vss");
    let cut = s("via1", -420, -180, -160, 80, "vss");
    let outcome = judged(
        &cut,
        &line,
        &pad,
        std::slice::from_ref(&line),
        &room(r(-2000, -2000, 2000, 2000)),
    );
    assert_eq!(
        outcome,
        EndPad {
            cut: 0,
            line: own(line),
            pad: None,
            why: "same-net corner neck".into(),
            fills: vec![],
        }
    );
}

#[test]
fn a_pad_keeps_the_box_and_the_abutment_margin() {
    // EndPadTest.test_a_pad_keeps_the_box_and_the_abutment_margin.
    let line = s("m1", 0, -500, 230, 500, "a");
    let pad = s("m1", 0, -200, 500, 200, "a");
    let cut = s("via1", 100, -130, 360, 130, "a");
    let bbox = r(-1000, -1000, 500, 1000);
    let why = |room: Room| judged(&cut, &line, &pad, std::slice::from_ref(&line), &room).why;
    assert_eq!(why(room(bbox)), "");
    let abutting = Room {
        abutting: vec![geometry::Side::Right],
        ..room(bbox)
    };
    assert_eq!(why(abutting), "metal or cut spacing, or abutment");
    assert_eq!(why(room(r(-1000, -1000, 495, 1000))), "cell boundary");
}

#[test]
fn a_same_net_corner_is_measured_from_corner_to_corner() {
    // EndPadTest.test_a_same_net_corner_is_measured_from_corner_to_corner:
    // a piece of the pad's own net 200 nm beyond it along x and along y is
    // 283 nm from it, beyond m2's 280: no notch.
    let cut = s("via1", 70, 70, 330, 330, "a");
    let line = s("m2", 60, -1000, 340, 340, "a");
    let pad = s("m2", 0, 0, 400, 400, "a");
    let corner = s("m2", 600, 600, 900, 900, "a");
    let outcome = judged(&cut, &line, &pad, &[line.clone(), corner], &room(BOX));
    assert_eq!(outcome.pad.map(|p| p.shape), Some(pad));
}

#[test]
fn a_poly_pad_keeps_pl5as_space_from_comp() {
    // EndPadTest.test_a_poly_pad_keeps_pl5as_space_from_comp: a poly pad
    // keeps the 110 nm at which the layout draws poly from diffusion and
    // from taps (DFM.7 and DFM.8 beyond PL.5a's least, 100), and covers
    // neither, which would make a gate; but a pad that the poly already
    // covers isn't drawn, nor judged.
    let cut = s("contact", -110, -110, 110, 110, "a");
    let line = s("poly", -140, -1000, 140, 170, "a");
    let pad = s("poly", -210, -180, 210, 180, "a");
    let room = room(r(-2000, -2000, 2000, 2000));
    for layer in ["diff", "tap"] {
        for (x0, why) in [
            (320, ""),
            (310, "poly-to-diffusion spacing"),
            (250, "poly-to-diffusion spacing"),
            (200, "poly-to-diffusion spacing"),
        ] {
            let comp = s(layer, x0, -200, 600, 200, "");
            let outcome = judged(&cut, &line, &pad, &[line.clone(), comp], &room);
            assert_eq!(outcome.why, why, "{layer} at {x0}");
        }
    }
    let covered = s("poly", -210, -180, 210, 180, "a");
    let diff = s("diff", 250, -200, 600, 200, "");
    let outcome = judged(&cut, &line, &pad, &[line.clone(), covered, diff], &room);
    assert_eq!(outcome.why, "already covered");
}

/// The old relaxed_rules_test.py's `_via1`: a via1 at (x, 0) on the end of a
/// narrow m1 line from below, the cell's own.
fn via1(net: &str, x: i64) -> (Scoped, Scoped) {
    (
        own(s("via1", x - 130, -130, x + 130, 130, net)),
        own(s("m1", x - 140, -1000, x + 140, 190, net)),
    )
}

/// The old relaxed_rules_test.py's `_theirs`: `pair`, a cut and its line, the cut
/// a subcell `first`'s that the cell places, by the scope that it carries.
fn theirs((cut, line): (Scoped, Scoped)) -> (Scoped, Scoped) {
    (
        Scoped {
            scope: "first".into(),
            ..cut
        },
        line,
    )
}

/// A `no_end_pads` statement of `nets` on `layers` for `why`.
fn no_end_pads(nets: &[&str], layers: &[&str], why: &str) -> Relaxation {
    Relaxation {
        why: why.into(),
        ..statement(Relaxed::NoEndPads, nets, layers, &[])
    }
}

/// The old relaxed_rules_test.py's `EndPadsTest._pads`: the end pads of `pairs`'
/// cuts among their shapes and `others`, in `BOX`, as `end_pads` gave
/// them, with the cuts.
fn pads_of(
    pairs: &[(Scoped, Scoped)],
    others: &[Kept],
    images: &[(&str, &str)],
    stated: &[Relaxation],
    reading: &mut dyn Candidates<Infallible>,
) -> (Vec<Scoped>, Vec<EndPad>) {
    let gf = gf();
    let cuts: Vec<Scoped> = pairs.iter().map(|(cut, _)| cut.clone()).collect();
    let mut shapes: Vec<Scoped> = (pairs.iter())
        .flat_map(|(cut, line)| [cut.clone(), line.clone()])
        .collect();
    shapes.extend(others.iter().cloned().map(own));
    let images: HashMap<String, String> = (images.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let options = Options {
        no_end_pads: stated,
        ..options(&images, &[])
    };
    let found = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &cuts,
        &ordered(shapes),
        &options,
        reading,
    )
    .expect("an answer");
    (cuts, found)
}

/// Each outcome's cut's net, whether it takes a pad, and why.
fn padded_or_why<'a>(cuts: &'a [Scoped], found: &'a [EndPad]) -> Vec<(&'a str, bool, &'a str)> {
    (found.iter())
        .map(|o| {
            (
                cuts[o.cut].shape.net.as_str(),
                o.pad.is_some(),
                o.why.as_str(),
            )
        })
        .collect()
}

/// The old relaxed_rules_test.py's `_reflected`: `q` mirrored about x = 0.
fn reflected(q: Rect) -> Rect {
    r(-q.x1, q.y0, -q.x0, q.y1)
}

const PAIRED: [(&str, &str); 2] = [("p", "q"), ("q", "p")];

#[test]
fn mirrored_cuts_are_padded_both_or_neither_in_either_order() {
    // EndPadsTest.test_mirrored_cuts_are_padded_both_or_neither_in_either_order.
    let (p, q) = (via1("p", -1000), via1("q", 1000));
    let near_q = s("m1", 1210, -500, 1500, 500, "z");
    for order in [[p.clone(), q.clone()], [q.clone(), p.clone()]] {
        let (_, free) = pads_of(&order, &[], &PAIRED, &[], &mut Read(Reading::EndPads));
        let rects: Vec<Rect> = (free.iter())
            .map(|o| o.pad.as_ref().expect("a pad").shape.rect)
            .collect();
        assert_eq!(rects.len(), 2);
        assert_eq!(reflected(rects[0]), rects[1]);
        let (cuts, blocked) = pads_of(
            &order,
            std::slice::from_ref(&near_q),
            &PAIRED,
            &[],
            &mut Read(Reading::EndPads),
        );
        assert_eq!(
            padded_or_why(&cuts, &blocked),
            [
                ("p", false, "its mirror image's pad has no room"),
                ("q", false, "metal or cut spacing, or abutment")
            ]
        );
    }
}

#[test]
fn a_paired_nets_cut_without_a_mirrored_cut_takes_none() {
    // EndPadsTest.test_a_paired_nets_cut_without_a_mirrored_cut_takes_none.
    let p = [via1("p", -1000)];
    let (cuts, pads) = pads_of(&p, &[], &PAIRED, &[], &mut Read(Reading::EndPads));
    assert_eq!(
        padded_or_why(&cuts, &pads),
        [("p", false, "its net's mirror image has no cut padded alike")]
    );
    let (_, alone) = pads_of(&p, &[], &[], &[], &mut Read(Reading::EndPads));
    assert!(alone[0].pad.is_some());
}

#[test]
fn a_statement_keeps_a_cut_and_its_mirror_image_unpadded() {
    // EndPadsTest.test_a_statement_keeps_a_cut_and_its_mirror_image_unpadded.
    let (cuts, pads) = pads_of(
        &[via1("p", -1000), via1("q", 1000)],
        &[],
        &PAIRED,
        &[no_end_pads(&["p"], &["m1"], "measured load")],
        &mut Read(Reading::EndPads),
    );
    assert_eq!(
        padded_or_why(&cuts, &pads),
        [("p", false, "no_end_pads"), ("q", false, "no_end_pads")]
    );
}

#[test]
fn a_statement_covers_no_foreign_cut() {
    // EndPadsTest.test_a_statement_covers_no_foreign_cut: a cut of a
    // subcell that the cell places, which its own statements answer for,
    // by the scope that it carries (`Scoped.scope`): the cell's statement
    // of its net covers it not, and its end is judged as unstated, padded
    // where it has room; the cell's own cut on the net, beside it, is the
    // statement's.
    let (mine, others) = (via1("p", -1000), theirs(via1("p", 1000)));
    let stated = [no_end_pads(&["p"], &["m1"], "measured load")];
    let (cuts, pads) = pads_of(
        &[mine.clone(), others.clone()],
        &[],
        &[],
        &stated,
        &mut Read(Reading::EndPads),
    );
    let got: Vec<(&Scoped, bool, &str)> = (pads.iter())
        .map(|o| (&cuts[o.cut], o.pad.is_some(), o.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(&mine.0, false, "no_end_pads"), (&others.0, true, "")]
    );
    assert!(!covers(&stated[0], &others.1, Some(&others.0), None));
    assert!(covers(&stated[0], &mine.1, Some(&mine.0), None));
}

/// The old relaxed_rules_test.py's `_theirs_lines`: the crate's reading of the
/// landings at a cut, the end pads' or the enclosures', each line of a cut
/// of `nets`, every cut's where none, a placed block X1's, which the cell
/// doesn't draw, by the scope that the line carries (`Layout._relax`).
struct TheirLines<'a>(Reading, &'a [&'a str]);

impl Candidates<Infallible> for TheirLines<'_> {
    fn read(
        &mut self,
        tech: &Tech,
        cut: usize,
        at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        let mut found = Read(self.0).read(tech, cut, at, shapes)?;
        if self.1.is_empty() || self.1.contains(&at.shape.net.as_str()) {
            for (line, _) in &mut found {
                line.scope = "X1".into();
            }
        }
        Ok(found)
    }
}

#[test]
fn a_foreign_mirror_image_is_kept_by_its_image() {
    // EndPadsTest.test_a_foreign_mirror_image_is_kept_by_its_image: q's
    // cut, a subcell's (`Scoped.scope`), the mirror image of p's, which the
    // cell's statement keeps unpadded: q's is kept so by its image, which
    // the outcome says apart from a statement's own coverage.
    let stated = [no_end_pads(&["p"], &["m1"], "measured load")];
    let p = via1("p", -1000);
    let expected = [
        ("p", false, "no_end_pads"),
        ("q", false, "its mirror image keeps no pad by a statement"),
    ];
    let pairs = [p.clone(), theirs(via1("q", 1000))];
    let (cuts, pads) = pads_of(&pairs, &[], &PAIRED, &stated, &mut Read(Reading::EndPads));
    assert_eq!(padded_or_why(&cuts, &pads), expected);
    // So too where q's cut is the cell's but its line a placed block's,
    // which the cell doesn't draw, by the scope that the line carries.
    let pairs = [p, via1("q", 1000)];
    let (cuts, pads) = pads_of(
        &pairs,
        &[],
        &PAIRED,
        &stated,
        &mut TheirLines(Reading::EndPads, &["q"]),
    );
    assert_eq!(padded_or_why(&cuts, &pads), expected);
}

/// A caller's own reading: where a child's shape, of scope "child" and
/// source 2, is among the net's shapes, `line` as a placed block X1's,
/// source 4, with `answer` its pad; else none.
struct ChildsReading {
    line: Kept,
    answer: Scoped,
}

impl Candidates<Infallible> for ChildsReading {
    fn read(
        &mut self,
        _tech: &Tech,
        _cut: usize,
        _at: &Scoped,
        shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        let childs = |s: &Scoped| s.scope == "child" && s.source == 2;
        if !shapes.all().iter().any(childs) {
            return Ok(vec![]);
        }
        let line = Scoped {
            shape: self.line.clone(),
            scope: "X1".into(),
            source: 4,
            own: false,
        };
        Ok(vec![(line, self.answer.clone())])
    }
}

#[test]
fn a_callers_reading_sees_and_keeps_each_drawings_shapes() {
    // EndPadsTest.test_a_callers_reading_sees_and_keeps_each_drawings_shapes:
    // a caller's own reading gets its net's shapes as drawn, each with its
    // drawing and its source, and its lines and pads come back as it gave
    // them: a reading that answers only where a child's shape is among
    // them pads the cut, its pad and line keeping their drawings and
    // sources, and a pad that the child's metal covers is covered, as the
    // old Python said (commit 3005a3253).
    let gf = gf();
    let (cut, line) = via1("a", 0);
    let child = Scoped {
        scope: "child".into(),
        source: 2,
        ..line.clone()
    };
    let pad = Scoped {
        shape: s("m1", -200, -190, 200, 190, "a"),
        scope: "p".into(),
        source: 3,
        own: false,
    };
    let inside = own(s("m1", -100, -190, 100, 100, "a"));
    let images = HashMap::new();
    let pads = |answer: &Scoped| {
        end_pads(
            &gf,
            &gf,
            &room(BOX),
            std::slice::from_ref(&cut),
            &ordered(vec![cut.clone(), child.clone()]),
            &options(&images, &[]),
            &mut ChildsReading {
                line: line.shape.clone(),
                answer: answer.clone(),
            },
        )
        .expect("an answer")
    };
    let found = pads(&pad);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].pad.as_ref(), Some(&pad));
    assert_eq!(
        (found[0].line.scope.as_str(), found[0].line.source),
        ("X1", 4)
    );
    let found = pads(&inside);
    let got: Vec<(bool, &str)> = (found.iter())
        .map(|o| (o.pad.is_some(), o.why.as_str()))
        .collect();
    assert_eq!(got, [(false, "already covered")]);
}

#[test]
fn each_cuts_end_is_judged_once() {
    // EndPadsTest.test_each_cuts_end_is_judged_once: one cut is padded, so
    // the loop reads the cuts again; the other, blocked, keeps its one
    // outcome.
    let crowd = s("m1", 1210, -500, 1500, 500, "z");
    let (cuts, pads) = pads_of(
        &[via1("a", -1000), via1("b", 1000)],
        &[crowd],
        &[],
        &[],
        &mut Read(Reading::EndPads),
    );
    let got: Vec<(&str, bool)> = (padded_or_why(&cuts, &pads).into_iter())
        .map(|(net, padded, _)| (net, padded))
        .collect();
    assert_eq!(got, [("a", true), ("b", false)]);
}

#[test]
fn two_pads_that_want_the_same_room_both_go_without() {
    // EndPadsTest.test_two_pads_that_want_the_same_room_both_go_without:
    // a's and b's pads, each with room alone, 260 nm from the other's line,
    // past m1's drawn space of 255 (`Tech.drawn_space`), would stand 200 nm
    // apart, under it: neither is drawn, whichever cut comes first, and
    // alike in a mirror of the cell. Judged one after the other, the first
    // had taken its pad and left the second none. 55 nm further apart, at
    // m1's drawn 255, the pads meet the space, and both are drawn.
    let (a, b) = (via1("a", -300), via1("b", 300));
    let contested = "a neighbouring cut's pad wants the same room, and neither takes it";
    for order in [[a.clone(), b.clone()], [b.clone(), a.clone()]] {
        let (cuts, pads) = pads_of(&order, &[], &[], &[], &mut Read(Reading::EndPads));
        assert_eq!(
            padded_or_why(&cuts, &pads),
            [("a", false, contested), ("b", false, contested)]
        );
    }
    for alone in [a, b] {
        let (_, pads) = pads_of(&[alone], &[], &[], &[], &mut Read(Reading::EndPads));
        assert_eq!(pads.len(), 1, "{pads:?}");
        assert!(pads[0].pad.is_some(), "{pads:?}");
    }
    let apart = [via1("a", -330), via1("b", 325)];
    for order in [apart.clone(), [apart[1].clone(), apart[0].clone()]] {
        let (_, pads) = pads_of(&order, &[], &[], &[], &mut Read(Reading::EndPads));
        let whys: Vec<&str> = pads.iter().map(|o| o.why.as_str()).collect();
        assert_eq!(whys, ["", ""]);
        let rect = |o: &EndPad| o.pad.as_ref().expect("a pad").shape.rect;
        assert_eq!(rect(&pads[1]).x0 - rect(&pads[0]).x1, 255);
    }
}

#[test]
fn a_short_line_padded_at_both_ends_is_read_again() {
    // EndPadsTest.test_a_short_line_padded_at_both_ends_is_read_again:
    // each end's pad changes the line that the other end reads, 500 nm on:
    // each end is judged again, until the line there is wider than twice
    // the cut's width, which the deck doesn't read as narrow; each end
    // keeps one outcome, its latest.
    let gf = gf();
    let line = s("m3", -140, 0, 140, 950, "a");
    let cuts = [
        s("via2", -130, 10, 130, 270, "a"),
        s("via2", -130, 680, 130, 940, "a"),
    ];
    let scoped: Vec<Scoped> = cuts.iter().cloned().map(own).collect();
    let mut obstacles = vec![own(line.clone())];
    obstacles.extend(scoped.iter().cloned());
    let images = HashMap::new();
    let pads = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &scoped,
        &ordered(obstacles),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("an answer");
    let each: Vec<usize> = pads.iter().map(|o| o.cut).collect();
    assert_eq!(each, [0, 1]);
    let widths: Vec<i64> = (pads.iter())
        .map(|o| o.pad.as_ref().map_or(0, |p| p.shape.rect.width()))
        .collect();
    assert_eq!(widths, [640, 640]);
    let mut shapes = vec![line];
    shapes.extend(cuts.iter().cloned());
    shapes.extend(
        pads.iter()
            .filter_map(|o| o.pad.as_ref().map(|p| p.shape.clone())),
    );
    for cut in &cuts {
        assert_eq!(candidates_at(cut, &shapes), [], "{cut:?}");
    }
}

#[test]
fn an_end_that_a_later_pad_covers_keeps_no_outcome() {
    // EndPadsTest.test_an_end_that_a_later_pad_covers_keeps_no_outcome: p's
    // via2 and via3 stand at one place on the end of an m3 line, and q's
    // via2 at its mirror image, without a via3: the first reading pads the
    // via2s, a mirrored pair, and leaves p's via3 without, as it has no
    // mirrored cut, but the via2's pad pads the via3's end on m3 too, as
    // the double tail's stacks have it. The finished drawing reads no end
    // there, nor does the deck, so the via3 keeps no outcome of its m3,
    // which would stand for an end that the cell doesn't have.
    let gf = gf();
    let stack = |net: &str, x: i64, layers: &[&str]| {
        let mut shapes: Vec<Kept> = (layers.iter())
            .map(|layer| s(layer, x - 130, -130, x + 130, 130, net))
            .collect();
        shapes.push(s("m3", x - 140, -1000, x + 140, 190, net));
        shapes
    };
    let mut shapes = stack("p", -1000, &["via2", "via3"]);
    shapes.extend(stack("q", 1000, &["via2"]));
    let cuts: Vec<Kept> = (shapes.iter())
        .filter(|s| s.layer.starts_with("via"))
        .cloned()
        .collect();
    let images: HashMap<String, String> = (PAIRED.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let obstacles = ordered(shapes.iter().cloned().map(own).collect());
    let pads_of_cuts = |cuts: &[Kept]| {
        let cuts: Vec<Scoped> = cuts.iter().cloned().map(own).collect();
        end_pads(
            &gf,
            &gf,
            &room(BOX),
            &cuts,
            &obstacles,
            &options(&images, &[]),
            &mut Read(Reading::EndPads),
        )
        .expect("an answer")
    };
    let via3: Vec<Kept> = cuts.iter().filter(|c| c.layer == "via3").cloned().collect();
    let alone: Vec<(String, String, String)> = (pads_of_cuts(&via3).into_iter())
        .map(|o| (via3[o.cut].layer.clone(), o.line.shape.layer, o.why))
        .collect();
    assert_eq!(
        alone,
        [(
            "via3".to_string(),
            "m3".to_string(),
            "its net's mirror image has no cut padded alike".to_string()
        )]
    );
    let pads = pads_of_cuts(&cuts);
    let got: Vec<(&str, &str, bool)> = (pads.iter())
        .map(|o| {
            (
                cuts[o.cut].layer.as_str(),
                cuts[o.cut].net.as_str(),
                o.pad.is_some(),
            )
        })
        .collect();
    assert_eq!(got, [("via2", "p", true), ("via2", "q", true)]);
    let mut drawn = shapes.clone();
    drawn.extend(
        pads.iter()
            .filter_map(|o| o.pad.as_ref().map(|p| p.shape.clone())),
    );
    assert_eq!(candidates_at(&via3[0], &drawn), []);
}

// The old relaxed_rules_test.py's `NotchFillTest`, ported (E-1b): the same-net
// fill of the notches that end pads would leave: drawn where it keeps the
// PDK's rules, between metal that its layer joins, never toward another
// net, alike in a matched group and in a mirror of the cell, and left out
// where a block declines it.

/// The old relaxed_rules_test.py's `_fill`: a relaxed strip of `net`'s m1.
fn fill(net: &str, rect: Rect) -> Kept {
    Kept {
        relaxed_strip: true,
        ..s("m1", rect.x0, rect.y0, rect.x1, rect.y1, net)
    }
}

/// The old relaxed_rules_test.py's `_bar`: m1 below the ends of `via1`'s lines,
/// which joins those that it reaches on the layer.
fn bar(net: &str, x0: i64, x1: i64) -> Kept {
    s("m1", x0, -1000, x1, -700, net)
}

/// The old relaxed_rules_test.py's `_placed`: a cut and its line on `net`, moved
/// up by `dy`, after reflecting them about x = 0 where `reflect`.
fn placed((cut, line): &(Scoped, Scoped), net: &str, dy: i64, reflect: bool) -> (Scoped, Scoped) {
    let moved = |o: &Scoped| {
        let q = if reflect {
            reflected(o.shape.rect)
        } else {
            o.shape.rect
        };
        own(Kept {
            rect: r(q.x0, q.y0 + dy, q.x1, q.y1 + dy),
            net: net.into(),
            ..o.shape.clone()
        })
    };
    (moved(cut), moved(line))
}

/// `shapes`, each of `net` where given, moved up by `dy`, after reflecting
/// them about x = 0 where `reflect`.
fn moved_metal(shapes: &[Kept], net: &str, dy: i64, reflect: bool) -> Vec<Kept> {
    (shapes.iter())
        .map(|k| {
            let q = if reflect { reflected(k.rect) } else { k.rect };
            Kept {
                rect: r(q.x0, q.y0 + dy, q.x1, q.y1 + dy),
                net: net.into(),
                ..k.clone()
            }
        })
        .collect()
}

/// A `no_notch_fill` statement of `nets` on `layers` for `why`.
fn no_notch_fill(nets: &[&str], layers: &[&str], why: &str) -> Relaxation {
    Relaxation {
        why: why.into(),
        ..statement(Relaxed::NoNotchFill, nets, layers, &[])
    }
}

/// Matched groups, each by its members' nets.
fn groups(of: &[&[&[&str]]]) -> Vec<Vec<HashSet<String>>> {
    (of.iter())
        .map(|group| group.iter().map(|member| nets(member)).collect())
        .collect()
}

/// The old relaxed_rules_test.py's `NotchFillTest._pads`: the end pads of `pairs`'
/// cuts among their shapes and `others`, in `room`, as `end_pads` gave
/// them, with the cuts.
fn pads_in(
    pairs: &[(Scoped, Scoped)],
    others: &[Kept],
    room: &Room,
    images: &[(&str, &str)],
    groups: &[Vec<HashSet<String>>],
    no_notch_fill: &[Relaxation],
) -> (Vec<Scoped>, Vec<EndPad>) {
    let gf = gf();
    let cuts: Vec<Scoped> = pairs.iter().map(|(cut, _)| cut.clone()).collect();
    let mut shapes: Vec<Scoped> = (pairs.iter())
        .flat_map(|(cut, line)| [cut.clone(), line.clone()])
        .collect();
    shapes.extend(others.iter().cloned().map(own));
    let images: HashMap<String, String> = (images.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let options = Options {
        no_notch_fill,
        ..options(&images, groups)
    };
    let found = end_pads(
        &gf,
        &gf,
        room,
        &cuts,
        &ordered(shapes),
        &options,
        &mut Read(Reading::EndPads),
    )
    .expect("an answer");
    (cuts, found)
}

/// Each outcome's cut's left edge, whether it goes without, and why,
/// sorted.
fn by_place(cuts: &[Scoped], found: &[EndPad]) -> Vec<(i64, bool, String)> {
    let mut got: Vec<(i64, bool, String)> = (found.iter())
        .map(|o| (cuts[o.cut].shape.rect.x0, o.pad.is_none(), o.why.clone()))
        .collect();
    got.sort();
    got
}

/// The shapes of `pairs` and `others`, as drawn.
fn drawn_of(pairs: &[(Scoped, Scoped)], others: &[Kept]) -> Vec<Kept> {
    let mut drawn: Vec<Kept> = (pairs.iter())
        .flat_map(|(cut, line)| [cut.shape.clone(), line.shape.clone()])
        .collect();
    drawn.extend(others.iter().cloned());
    drawn
}

#[test]
fn two_pads_of_one_net_that_leave_a_notch_are_filled() {
    // NotchFillTest.test_two_pads_of_one_net_that_leave_a_notch_are_filled:
    // a's two cuts' pads, 400 nm wide, would stand 180 nm apart, under m1's
    // 230, a notch where their lines join below: both are drawn, whichever
    // cut comes first, with the gap filled over the run along which they
    // face each other, after which a's metal leaves no notch. They stand
    // off the cell's mirror axes, two neighbours, not a mirrored pair
    // (`a_mirrored_cell_is_filled_as_its_mirror_image`). Of two nets, they
    // both go without (EndPadsTest).
    let (left, right) = (via1("a", 710), via1("a", 1290));
    let bar = bar("a", 570, 1430);
    let fill = fill("a", r(910, -190, 1090, 190));
    for order in [[left.clone(), right.clone()], [right.clone(), left.clone()]] {
        let (_, pads) = pads_in(
            &order,
            std::slice::from_ref(&bar),
            &room(BOX),
            &[],
            &[],
            &[],
        );
        let got: Vec<(&str, &[Kept])> = (pads.iter())
            .map(|p| (p.why.as_str(), p.fills.as_slice()))
            .collect();
        let fills = [fill.clone()];
        assert_eq!(got, [("", &fills[..]); 2]);
        let mut drawn = drawn_of(&[left.clone(), right.clone()], std::slice::from_ref(&bar));
        drawn.extend(
            pads.iter()
                .filter_map(|p| p.pad.as_ref().map(|q| q.shape.clone())),
        );
        assert!(!sites(&drawn).is_empty());
        drawn.push(fill.clone());
        assert_eq!(sites(&drawn), []);
    }
}

#[test]
fn metal_that_only_other_layers_join_isnt_filled() {
    // NotchFillTest.test_metal_that_only_other_layers_join_isnt_filled:
    // without the m1 that joins the two lines, which only other layers
    // would join, a fill would join them on m1 too: both pads go without.
    let (_, pads) = pads_in(
        &[via1("a", 710), via1("a", 1290)],
        &[],
        &room(BOX),
        &[],
        &[],
        &[],
    );
    let why = "same-net notch spacing with a neighbouring pad, beside more of its net that \
               its layer doesn't join it to, which a fill would join there";
    let got: Vec<(bool, usize, &str)> = (pads.iter())
        .map(|p| (p.pad.is_some(), p.fills.len(), p.why.as_str()))
        .collect();
    assert_eq!(got, [(false, 0, why); 2]);
}

/// a's via1 at 0, and more of a beside its pad, which its line stands 240
/// nm from and joins below.
fn beside_more() -> ((Scoped, Scoped), Vec<Kept>) {
    let beside = vec![s("m1", 380, -1000, 660, 190, "a"), bar("a", -140, 660)];
    (via1("a", 0), beside)
}

#[test]
fn a_pad_beside_more_of_its_net_is_filled_but_not_toward_another() {
    // NotchFillTest.test_a_pad_beside_more_of_its_net_is_filled_but_not_toward_another:
    // a's pad would stand 180 nm from more of a, which its line stands 240
    // nm from and joins below, ending where it does: the gap beside the pad
    // is filled. Where that metal is z's, the pad goes without, and nothing
    // is filled toward z. Nor is the gap where it stands over a gate that
    // keeps other nets' metal off.
    let (pair, beside) = beside_more();
    let pair = [pair];
    let (_, pads) = pads_in(&pair, &beside, &room(BOX), &[], &[], &[]);
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert!(pads[0].pad.is_some());
    assert_eq!(pads[0].fills, [fill("a", r(200, -190, 380, 190))]);
    let z = s("m1", 380, -1000, 660, 190, "z");
    let (_, pads) = pads_in(&pair, &[z], &room(BOX), &[], &[], &[]);
    let got: Vec<(bool, usize, &str)> = (pads.iter())
        .map(|p| (p.pad.is_some(), p.fills.len(), p.why.as_str()))
        .collect();
    assert_eq!(got, [(false, 0, "metal or cut spacing, or abutment")]);
    let gate = relaxed_room::KeepOff {
        rect: r(250, -100, 330, 100),
        nets: vec![],
    };
    let kept_off = Room {
        keep_off: vec![gate],
        ..room(BOX)
    };
    let (_, pads) = pads_in(&pair, &beside, &kept_off, &[], &[], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(
            false,
            "same-net notch spacing, whose fill has no room beside other nets"
        )]
    );
}

#[test]
fn a_fill_keeps_off_a_transistors_gate() {
    // NotchFillTest.test_a_fill_keeps_off_a_transistors_gate: the gap
    // beside a's pad over poly that crosses diffusion, a gate that no
    // statement keeps metal off, of the cell or a child's alike, as the
    // pass reads them flat: the pad goes without, as a fill there would
    // cover the gate, whose cover a matched group may need alike. Over
    // poly alone, or diffusion alone, it is filled.
    let (pair, beside) = beside_more();
    let pair = [pair];
    let poly = s("poly", 260, -150, 320, 150, "g");
    let diff = s("diff", 220, -60, 360, 60, "");
    let both = [beside.clone(), vec![poly.clone(), diff.clone()]].concat();
    let (_, pads) = pads_in(&pair, &both, &room(BOX), &[], &[], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(
            false,
            "same-net notch spacing, whose fill would stand over a transistor's gate"
        )]
    );
    for alone in [poly, diff] {
        let layer = alone.layer.clone();
        let (_, pads) = pads_in(&pair, &with(&beside, alone), &room(BOX), &[], &[], &[]);
        let got: Vec<(&str, usize)> = pads
            .iter()
            .map(|p| (p.why.as_str(), p.fills.len()))
            .collect();
        assert_eq!(got, [("", 1)], "{layer}");
    }
}

fn with(shapes: &[Kept], more: Kept) -> Vec<Kept> {
    let mut all = shapes.to_vec();
    all.push(more);
    all
}

#[test]
fn a_fill_joins_no_capacitors_bottom_plate() {
    // NotchFillTest.test_a_fill_joins_no_capacitors_bottom_plate: where the
    // metal beside a's pad is a capacitor's bottom plate, a fill would join
    // the pad, and the cut under it, to the plate: the pad goes without.
    let (pair, beside) = beside_more();
    let plate = Room {
        capacitor_bases: Bases::new(vec![(("m1".into(), beside[0].rect), 300)]),
        ..room(BOX)
    };
    let (_, pads) = pads_in(&[pair], &beside, &plate, &[], &[], &[]);
    let got: Vec<(bool, usize, &str)> = (pads.iter())
        .map(|p| (p.pad.is_some(), p.fills.len(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(
            false,
            0,
            "same-net notch spacing, beside a capacitor's bottom plate, which a fill would join"
        )]
    );
}

#[test]
fn a_fill_keeps_another_nets_space_that_its_pad_keeps() {
    // NotchFillTest.test_a_fill_keeps_another_nets_space_that_its_pad_keeps:
    // a sliver of z below the gap beside a's pad stands 265 nm from the
    // pad, past m1's drawn space of 255 (`Tech.drawn_space`), and 250 nm
    // from the fill: the pad goes without. With every shape at least a line
    // wide, metal of another net that faces a fill faces the pad or the
    // metal that it fills toward as near, so a shape narrower than a line,
    // as no drawing of Ledare's has, is what the fill alone stands too
    // near. Without it the pad is drawn and filled.
    let pair = [(
        own(s("via1", -130, -130, 130, 130, "a")),
        own(s("m1", -140, -190, 140, 1000, "a")),
    )];
    let beside = vec![
        s("m1", 380, -190, 660, 1000, "a"),
        s("m1", -140, 1000, 660, 1300, "a"),
    ];
    let sliver = s("m1", 289, -442, 291, -440, "z");
    let (_, pads) = pads_in(&pair, &beside, &room(BOX), &[], &[], &[]);
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert_eq!(pads[0].fills, [fill("a", r(200, -190, 380, 190))]);
    let (_, pads) = pads_in(&pair, &with(&beside, sliver), &room(BOX), &[], &[], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(
            false,
            "same-net notch spacing, whose fill has no room beside other nets"
        )]
    );
}

#[test]
fn a_notch_too_short_to_fill_keeps_the_pad_out() {
    // NotchFillTest.test_a_notch_too_short_to_fill_keeps_the_pad_out: more
    // of a beside the pad, ending below it, over a run of 100 nm, under
    // m1's least width: a fill there would trade the notch for a width
    // violation.
    let beside = [s("m1", 380, -1000, 660, -90, "a"), bar("a", -140, 660)];
    let (_, pads) = pads_in(&[via1("a", 0)], &beside, &room(BOX), &[], &[], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(
            false,
            "same-net notch spacing, over a run narrower than a line, too short to fill"
        )]
    );
}

#[test]
fn a_matched_groups_pads_are_filled_alike_or_not_at_all() {
    // NotchFillTest.test_a_matched_groups_pads_are_filled_alike_or_not_at_all:
    // p's and q's pads, of a matched pair's own nets, each beside more of
    // its net: filled alike, as each stands about its pad, moved or
    // mirrored. Where q's pad needs no fill, p's goes without, and q's is
    // drawn.
    let group = groups(&[&[&["p"], &["q"]]]);
    let pairs = [via1("p", -2000), via1("q", 1500)];
    let p_beside = vec![
        s("m1", -1620, -1000, -1340, 190, "p"),
        bar("p", -2140, -1340),
    ];
    for q_beside in [
        vec![s("m1", 1880, -1000, 2160, 190, "q"), bar("q", 1360, 2160)],
        vec![s("m1", 840, -1000, 1120, 190, "q"), bar("q", 840, 1640)],
    ] {
        let others = [p_beside.clone(), q_beside].concat();
        let (_, pads) = pads_in(&pairs, &others, &room(BOX), &[], &group, &[]);
        let got: Vec<(&str, usize)> = pads
            .iter()
            .map(|x| (x.why.as_str(), x.fills.len()))
            .collect();
        assert_eq!(got, [("", 1); 2]);
    }
    let (cuts, pads) = pads_in(&pairs, &p_beside, &room(BOX), &[], &group, &[]);
    assert_eq!(
        padded_or_why(&cuts, &pads),
        [
            ("p", false, "its matched group's pads aren't filled alike"),
            ("q", true, "")
        ]
    );
    let (_, alone) = pads_in(&pairs, &p_beside, &room(BOX), &[], &[], &[]);
    assert!(alone.iter().all(|x| x.pad.is_some()), "{alone:?}");
}

#[test]
fn matched_groups_withhold_together_in_any_order() {
    // NotchFillTest.test_matched_groups_withhold_together_in_any_order:
    // mirrored pairs (p, q) and (r, s), r's and s's fill p's and q's moved
    // up, in matched groups (p, r) and (q, t), where t's pad needs no fill.
    // (q, t) isn't alike, which withholds (p, q); then (p, r) isn't, which
    // withholds (r, s): neither pair is drawn, whichever group is judged
    // first, rather than r filled and its partner p not.
    let images = [("p", "q"), ("q", "p"), ("r", "s"), ("s", "r")];
    let p = via1("p", -1500);
    let p_beside = vec![s("m1", -1120, -1000, -840, 190, "p"), bar("p", -1640, -840)];
    let q = placed(&p, "q", 0, true);
    let q_beside = moved_metal(&p_beside, "q", 0, true);
    let r_ = placed(&p, "r", 1500, false);
    let s_ = placed(&q, "s", 1500, false);
    let t = placed(&via1("t", 0), "t", 1500, false);
    let others = [
        p_beside.clone(),
        q_beside.clone(),
        moved_metal(&p_beside, "r", 1500, false),
        moved_metal(&q_beside, "s", 1500, false),
    ]
    .concat();
    let pairs = [p, q, r_, s_, t];
    let both = groups(&[&[&["p"], &["r"]], &[&["q"], &["t"]]]);
    let withheld = "its matched group's pads aren't filled alike";
    for order in [both.clone(), both.iter().rev().cloned().collect()] {
        let (cuts, pads) = pads_in(&pairs, &others, &room(BOX), &images, &order, &[]);
        let mut got = padded_or_why(&cuts, &pads);
        got.sort();
        assert_eq!(
            got,
            [
                ("p", false, withheld),
                ("q", false, withheld),
                ("r", false, withheld),
                ("s", false, withheld),
                ("t", true, "")
            ]
        );
    }
    let (_, alone) = pads_in(&pairs, &others, &room(BOX), &images, &[], &[]);
    let whys: Vec<&str> = alone.iter().map(|x| x.why.as_str()).collect();
    assert_eq!(whys, [""; 5]);
}

#[test]
fn a_mirrored_cell_is_filled_as_its_mirror_image() {
    // NotchFillTest.test_a_mirrored_cell_is_filled_as_its_mirror_image: a
    // cell of two pads of a that leave a notch between them and, on one
    // side alone, a pad beside more of b, and its mirror image, take
    // mirrored pads and fills. A mirrored pair of cuts whose pads only one
    // side's metal would fill takes neither; with the same metal beside
    // both, each is filled with its own net's.
    let pairs = [via1("a", -290), via1("a", 290), via1("b", 1500)];
    let others = vec![
        bar("a", -430, 430),
        s("m1", 1880, -1000, 2160, 190, "b"),
        bar("b", 1360, 2160),
    ];
    let drawn = |pads: &[EndPad]| -> BTreeSet<(String, i64, i64, i64, i64)> {
        (pads.iter())
            .flat_map(|o| {
                o.pad
                    .iter()
                    .map(|p| p.shape.clone())
                    .chain(o.fills.iter().cloned())
            })
            .map(|k| (k.net, k.rect.x0, k.rect.y0, k.rect.x1, k.rect.y1))
            .collect()
    };
    let (_, found) = pads_in(&pairs, &others, &room(BOX), &[], &[], &[]);
    let mirrored_pairs: Vec<(Scoped, Scoped)> = (pairs.iter())
        .map(|pair| placed(pair, &pair.0.shape.net, 0, true))
        .collect();
    let mirrored_others: Vec<Kept> = (others.iter())
        .map(|k| moved_metal(std::slice::from_ref(k), &k.net, 0, true).remove(0))
        .collect();
    let (_, mirrored) = pads_in(&mirrored_pairs, &mirrored_others, &room(BOX), &[], &[], &[]);
    assert_eq!(drawn(&found).len(), 5);
    let expected: BTreeSet<(String, i64, i64, i64, i64)> = (drawn(&found).into_iter())
        .map(|(net, x0, y0, x1, y1)| (net, -x1, y0, -x0, y1))
        .collect();
    assert_eq!(drawn(&mirrored), expected);
    let pairs = [via1("p", -1500), via1("q", 1500)];
    let p_beside = vec![s("m1", -1120, -1000, -840, 190, "p"), bar("p", -1640, -840)];
    let (_, pads) = pads_in(&pairs, &p_beside, &room(BOX), &PAIRED, &[], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|x| (x.pad.is_some(), x.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(false, "its mirror image's pad isn't filled alike"); 2]
    );
    let q_beside = moved_metal(&p_beside, "q", 0, true);
    let both = [p_beside, q_beside].concat();
    let (cuts, pads) = pads_in(&pairs, &both, &room(BOX), &PAIRED, &[], &[]);
    let whys: Vec<&str> = pads.iter().map(|x| x.why.as_str()).collect();
    assert_eq!(whys, ["", ""]);
    let fill_nets: Vec<(&str, BTreeSet<&str>)> = (pads.iter())
        .map(|x| {
            let nets = x.fills.iter().map(|f| f.net.as_str()).collect();
            (cuts[x.cut].shape.net.as_str(), nets)
        })
        .collect();
    let pq = BTreeSet::from(["p", "q"]);
    assert_eq!(fill_nets, [("p", pq.clone()), ("q", pq)]);
    let of = |x: &EndPad, net: &str| -> Vec<Rect> {
        x.fills
            .iter()
            .filter(|f| f.net == net)
            .map(|f| f.rect)
            .collect()
    };
    let reflected_p: Vec<Rect> = of(&pads[0], "p").into_iter().map(reflected).collect();
    assert_eq!(of(&pads[1], "q"), reflected_p);
}

#[test]
fn a_foreign_pad_that_needs_a_fill_is_its_own() {
    // NotchFillTest.test_a_foreign_pad_that_needs_a_fill_is_its_own: a's
    // cut at 1290, a subcell's (`Scoped.scope`), whose pad stands 90 nm
    // from more of a's m1, a notch that a fill closes: the cell's
    // `no_notch_fill` of m1 keeps it out not, and it is drawn with its
    // fill. Joined by its fill to a pad of the cell's own, which the
    // statement covers, it goes without by its partner.
    let stated = [no_notch_fill(&[], &["m1"], "measured load")];
    let right = via1("a", 1290);
    let near = s("m1", 700, -1000, 1000, 190, "a");
    let bar = bar("a", 570, 1430);
    let near_bar = [near, bar.clone()];
    let (_, alone) = pads_in(
        std::slice::from_ref(&right),
        &near_bar,
        &room(BOX),
        &[],
        &[],
        &stated,
    );
    let got: Vec<(bool, &str)> = alone
        .iter()
        .map(|x| (x.pad.is_some(), x.why.as_str()))
        .collect();
    assert_eq!(got, [(false, "no_notch_fill")]);
    let right = theirs(right);
    let (_, found) = pads_in(
        std::slice::from_ref(&right),
        &near_bar,
        &room(BOX),
        &[],
        &[],
        &stated,
    );
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].pad.is_some());
    assert!(!found[0].fills.is_empty());
    assert_eq!(found[0].why, "");
    let left = via1("a", 710);
    let (cuts, pads) = pads_in(&[left, right], &[bar], &room(BOX), &[], &[], &stated);
    assert_eq!(
        by_place(&cuts, &pads),
        [
            (580, true, "no_notch_fill".to_string()),
            (
                1160,
                true,
                "the pad that its fill joins keeps no fill by a statement".to_string()
            )
        ]
    );
}

#[test]
fn a_mirrored_pair_in_a_stated_cluster_is_judged_member_by_member() {
    // NotchFillTest.test_a_mirrored_pair_in_a_stated_cluster_is_judged_member_by_member:
    // two mirrored pairs of p and q, its image: p's cuts at -1290 and -710
    // and q's at 710 and 1290, each net's two pads joined by a fill of
    // their notch, so that the pairs are one cluster. q's cut at 710, a
    // subcell's (`Scoped.scope`), stands in one proposal with p's at -710,
    // the cell's own, which the cell's `no_notch_fill` of p covers: p's go
    // without by the statement, and the cell's own q at 1290 by it too, as
    // before, but the subcell's q by its partner, member by member, not by
    // the proposal it shares.
    let mut pairs = vec![
        via1("p", -1290),
        via1("p", -710),
        via1("q", 710),
        via1("q", 1290),
    ];
    let bars = [bar("p", -1430, -570), bar("q", 570, 1430)];
    let (_, pads) = pads_in(&pairs, &bars, &room(BOX), &PAIRED, &[], &[]);
    let got: Vec<(&str, bool)> = pads
        .iter()
        .map(|x| (x.why.as_str(), !x.fills.is_empty()))
        .collect();
    assert_eq!(got, [("", true); 4]);
    let stated = [no_notch_fill(&["p"], &["m1"], "measured load")];
    pairs[2] = theirs(pairs[2].clone());
    let (cuts, pads) = pads_in(&pairs, &bars, &room(BOX), &PAIRED, &[], &stated);
    let stated_fill = "no_notch_fill".to_string();
    assert_eq!(
        by_place(&cuts, &pads),
        [
            (-1420, true, stated_fill.clone()),
            (-840, true, stated_fill.clone()),
            (
                580,
                true,
                "the pad that its fill joins keeps no fill by a statement".to_string()
            ),
            (1160, true, stated_fill),
        ]
    );
}

#[test]
fn a_decline_keeps_out_the_pads_that_need_a_fill() {
    // NotchFillTest.test_a_decline_keeps_out_the_pads_that_need_a_fill: a
    // `no_notch_fill` statement of a keeps a's two pads out, as they need a
    // fill, but b's, which needs none, is drawn.
    let (cuts, pads) = pads_in(
        &[via1("a", 710), via1("a", 1290), via1("b", -1500)],
        &[bar("a", 570, 1430)],
        &room(BOX),
        &[],
        &[],
        &[no_notch_fill(&[], &["m1"], "measured load")],
    );
    assert_eq!(
        padded_or_why(&cuts, &pads),
        [
            ("b", true, ""),
            ("a", false, "no_notch_fill"),
            ("a", false, "no_notch_fill")
        ]
    );
}

// The old relaxed_rules_test.py's `EnclosureTest`, ported (E-1b): G13's relaxed
// enclosures, as 5.3 item 3 asks: a cut's metal grown to the relaxed
// figure on its sides and at a pair of its ends, where room allows, by the
// end pads' rounds, a decline honoured, and the check of the finished cell.

/// The old relaxed_rules_test.py's `_via2`: a via2 at (x, 0) in a long m2 line
/// `width` wide.
fn via2(net: &str, x: i64, width: i64) -> (Scoped, Scoped) {
    (
        own(s("via2", x - 130, -130, x + 130, 130, net)),
        own(s("m2", x - width / 2, -2000, x + width / 2, 2000, net)),
    )
}

/// The old relaxed_rules_test.py's `_via2_at`: a via2 at (x, y) in an m2 line 280
/// nm wide and 1.2 um long.
fn via2_at(net: &str, x: i64, y: i64) -> (Scoped, Scoped) {
    (
        own(s("via2", x - 130, y - 130, x + 130, y + 130, net)),
        own(s("m2", x - 140, y - 600, x + 140, y + 600, net)),
    )
}

/// A `least_enclosures` statement of `nets` on `layers` for `why`.
fn least_enclosures(nets: &[&str], layers: &[&str], why: &str) -> Relaxation {
    Relaxation {
        why: why.into(),
        ..statement(Relaxed::LeastEnclosures, nets, layers, &[])
    }
}

/// The old relaxed_rules_test.py's `EnclosureTest._pads`: the relaxed enclosures
/// of `pairs`' cuts among their shapes and `others`, in `room`, by the end
/// pads' rounds on the enclosures' reading, as `end_pads` gave them, with
/// the cuts.
#[allow(clippy::too_many_arguments)]
fn enclosures_of(
    pairs: &[(Scoped, Scoped)],
    others: &[Kept],
    room: &Room,
    images: &[(&str, &str)],
    groups: &[Vec<HashSet<String>>],
    stated: &[Relaxation],
    match_pads: bool,
    keep_pins: bool,
) -> (Vec<Scoped>, Vec<EndPad>) {
    let gf = gf();
    let cuts: Vec<Scoped> = pairs.iter().map(|(cut, _)| cut.clone()).collect();
    let mut shapes: Vec<Scoped> = (pairs.iter())
        .flat_map(|(cut, line)| [cut.clone(), line.clone()])
        .collect();
    shapes.extend(others.iter().cloned().map(own));
    let images: HashMap<String, String> = (images.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    let options = Options {
        no_end_pads: stated,
        stated_why: "least_enclosures",
        match_pads,
        keep_pins,
        ..options(&images, groups)
    };
    let found = end_pads(
        &gf,
        &gf,
        room,
        &cuts,
        &ordered(shapes),
        &options,
        &mut Read(Reading::Enclosures),
    )
    .expect("an answer");
    (cuts, found)
}

/// The enclosures of `pairs` among `others` in `BOX`, with `images`.
fn enclosed(pairs: &[(Scoped, Scoped)], others: &[Kept], images: &[(&str, &str)]) -> Vec<EndPad> {
    enclosures_of(pairs, others, &room(BOX), images, &[], &[], false, false).1
}

fn pad_rect(o: &EndPad) -> Rect {
    o.pad.as_ref().expect("a pad").shape.rect
}

#[test]
fn a_cut_at_the_least_enclosure_is_relaxed() {
    // EnclosureTest.test_a_cut_at_the_least_enclosure_is_relaxed: m2's
    // least enclosure of via2, 10 nm on the sides and 60 at the ends,
    // relaxed, is 15 and 70. A via2 in a 280 nm line, 10 nm on each side,
    // its ends far past: the pad grows the sides to 15 nm, as wide as the
    // line along it within 70 nm of the cut, after which the cut is
    // relaxed. In a 300 nm line it already is.
    let gf = gf();
    let relaxed = (gf.relaxed_enclosure("m2", "via2"))
        .expect("an answer")
        .expect("a relaxed enclosure");
    assert_eq!((relaxed.sides, relaxed.ends), (15, 70));
    let pair = via2("a", 0, 280);
    let pads = enclosed(std::slice::from_ref(&pair), &[], &[]);
    assert_eq!(pads.len(), 1);
    assert_eq!(pad_rect(&pads[0]), r(-145, -200, 145, 200));
    let pad = pads[0].pad.as_ref().expect("a pad");
    let finished = [pair.1.shape.metal(), pad.shape.metal()];
    let again = relaxed_fill::enclosure_candidates(&gf, pair.0.shape.metal(), &finished);
    assert_eq!(again.expect("an answer"), []);
    assert_eq!(enclosed(&[via2("a", 0, 300)], &[], &[]), []);
}

#[test]
fn no_room_is_recorded_and_a_decline_honoured() {
    // EnclosureTest.test_no_room_is_recorded_and_a_decline_honoured:
    // another net's m2 275 nm from where the pad would reach, under m2's
    // 280, leaves no room, which the pass records; a `least_enclosures`
    // statement keeps the least, which the check names with its reason.
    // (The Python's findings' kind, "enclosure", is the check's:
    // `enclosure_findings` finds only enclosures.)
    let gf = gf();
    let (cut, line) = via2("a", 0, 280);
    let pair = [(cut.clone(), line.clone())];
    let near = s("m2", 420, -2000, 700, 2000, "z");
    let pads = enclosed(&pair, &[near], &[]);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(got, [(false, "metal or cut spacing, or abutment")]);
    let stated = [least_enclosures(&["a"], &["m2"], "measured coupling")];
    let (cuts, pads) = enclosures_of(&pair, &[], &room(BOX), &[], &[], &stated, false, false);
    let whys: Vec<&str> = pads.iter().map(|p| p.why.as_str()).collect();
    assert_eq!(whys, ["least_enclosures"]);
    // The pass's outcomes as the check takes them: each cut, by the place
    // that the outcome gives, its line's layer and why.
    let outcomes: Vec<(Kept, String, String)> = (pads.iter())
        .map(|p| {
            (
                cuts[p.cut].shape.clone(),
                p.line.shape.layer.clone(),
                p.why.clone(),
            )
        })
        .collect();
    let findings = |cut: &Scoped,
                    outcomes: &[(Kept, String, String)],
                    statements: &[Relaxation],
                    reading: &mut dyn Candidates<Infallible>| {
        (enclosure_findings(
            &gf,
            &gf,
            &room(BOX),
            std::slice::from_ref(cut),
            &ordered(vec![cut.clone(), line.clone()]),
            outcomes,
            statements,
            reading,
        )
        .map_err(|_| "no answer")
        .expect("an answer")
        .into_iter())
        .map(|f| (f.line.layer, f.explained))
        .collect::<Vec<_>>()
    };
    let read = || Read(Reading::Enclosures);
    assert_eq!(
        findings(&cut, &outcomes, &stated, &mut read()),
        [(
            "m2".to_string(),
            Explained::Stated("measured coupling".to_string()),
        )]
    );
    let unexplained = || [("m2".to_string(), Explained::Unexplained)];
    assert_eq!(findings(&cut, &[], &[], &mut read()), unexplained());
    // A subcell's cut (`Scoped.scope`), which the cell's statement
    // explains not.
    let (theirs, _) = theirs((cut.clone(), line.clone()));
    assert_eq!(findings(&theirs, &[], &stated, &mut read()), unexplained());
    // A landing that the cell doesn't draw, a placed block's at its cut, by
    // the scope that its line carries (`Layout._relax`), which the cell's
    // statement explains not either.
    let mut placed_lines = TheirLines(Reading::Enclosures, &[]);
    assert_eq!(
        findings(&cut, &[], &stated, &mut placed_lines),
        unexplained()
    );
}

#[test]
fn mirrored_cuts_relaxed_alike_in_a_mirrored_cell() {
    // EnclosureTest.test_mirrored_cuts_relaxed_alike_in_a_mirrored_cell:
    // cuts of p and q, mirror images, take mirrored pads; another net's
    // metal crowding q's alone keeps both at the least.
    let pairs = [via2("p", -1500, 280), via2("q", 1500, 280)];
    let pads = enclosed(&pairs, &[], &PAIRED);
    assert_eq!(reflected(pad_rect(&pads[0])), pad_rect(&pads[1]));
    let crowd = s("m2", 1920, -2000, 2200, 2000, "z");
    let pads = enclosed(&pairs, &[crowd], &PAIRED);
    let padded: Vec<bool> = pads.iter().map(|p| p.pad.is_some()).collect();
    assert_eq!(padded, [false, false]);
}

/// The old relaxed_rules_test.py's `_ITSELF`: a net that is its own mirror image,
/// as a block that states its symmetry gives the finishing it.
const ITSELF: [(&str, &str); 1] = [("a", "a")];

/// A view of a rectangle: as drawn, or mirrored.
type Flip = fn(Rect) -> Rect;

#[test]
fn four_mirrored_cuts_relaxed_all_or_none_in_every_mirror() {
    // EnclosureTest.test_four_mirrored_cuts_relaxed_all_or_none_in_every_mirror:
    // via2s of one net at the corners of a rectangle, each in a short m2
    // line, each the others' images under the two mirrors: all four take
    // their pads, each the image of the others; with another net's metal
    // crowding one, none does; the cell as drawn and mirrored about either
    // axis gives the same. The net is its own image, as a block that states
    // its symmetry gives it; where none is stated, the crowded one alone
    // goes without.
    let corners = [(-1500, -1500), (-1500, 1500), (1500, -1500), (1500, 1500)];
    let pairs: Vec<(Scoped, Scoped)> = corners.iter().map(|&(x, y)| via2_at("a", x, y)).collect();
    let crowd = s("m2", 1920, 900, 2200, 2100, "z");
    let views: [(&str, Flip); 3] = [
        ("drawn", |q| q),
        ("mirrored about x = 0", reflected),
        ("mirrored about y = 0", |q| r(q.x0, -q.y1, q.x1, -q.y0)),
    ];
    let spacing = "metal or cut spacing, or abutment";
    for (name, flip) in views {
        let seen_one = |o: &Scoped| {
            own(Kept {
                rect: flip(o.shape.rect),
                ..o.shape.clone()
            })
        };
        let seen: Vec<(Scoped, Scoped)> = (pairs.iter())
            .map(|(cut, line)| (seen_one(cut), seen_one(line)))
            .collect();
        let pads = enclosed(&seen, &[], &ITSELF);
        let whys: Vec<&str> = pads.iter().map(|p| p.why.as_str()).collect();
        assert_eq!(whys, [""; 4], "{name}");
        let rects: BTreeSet<(i64, i64, i64, i64)> = (pads.iter())
            .filter_map(|p| p.pad.as_ref().map(|q| q.shape.rect))
            .map(|q| (q.x0, q.y0, q.x1, q.y1))
            .collect();
        let expected: BTreeSet<(i64, i64, i64, i64)> = (corners.iter())
            .map(|&(x, y)| (x - 145, y - 200, x + 145, y + 200))
            .collect();
        assert_eq!(rects, expected, "{name}");
        let crowded = [Kept {
            rect: flip(crowd.rect),
            ..crowd.clone()
        }];
        let pads = enclosed(&seen, &crowded, &ITSELF);
        assert!(pads.iter().all(|p| p.pad.is_none()), "{name}");
        let mut whys: Vec<&str> = pads.iter().map(|p| p.why.as_str()).collect();
        whys.sort();
        let mut expected = vec!["its mirror image's pad has no room"; 3];
        expected.push(spacing);
        expected.sort();
        assert_eq!(whys, expected, "{name}");
        let pads = enclosed(&seen, &crowded, &[]);
        let mut whys: Vec<&str> = pads.iter().map(|p| p.why.as_str()).collect();
        whys.sort();
        assert_eq!(whys, ["", "", "", spacing], "{name}");
    }
}

#[test]
fn a_matched_groups_bare_pads_alike_or_not_at_all() {
    // EnclosureTest.test_a_matched_groups_bare_pads_alike_or_not_at_all:
    // via2 landings of a matched group's two private nets, moved copies,
    // both m2 lines 280 nm wide, another net's metal crowding b's: a's pad,
    // which needs no fill, goes without for its group, in the cell and in
    // its mirror image; the end pads, which match fills alone, would draw
    // it.
    let pairs = [via2("a", -1500, 280), via2("b", 1500, 280)];
    let crowd = s("m2", 1920, -2000, 2200, 2000, "z");
    let group = groups(&[&[&["a"], &["b"]]]);
    let matched = "its matched group's pads aren't drawn alike";
    let spacing = "metal or cut spacing, or abutment";
    let crowded = std::slice::from_ref(&crowd);
    let (cuts, pads) = enclosures_of(&pairs, crowded, &room(BOX), &[], &group, &[], true, false);
    assert_eq!(
        padded_or_why(&cuts, &pads),
        [("a", false, matched), ("b", false, spacing)]
    );
    let mirrored: Vec<(Scoped, Scoped)> = (pairs.iter())
        .map(|pair| placed(pair, &pair.0.shape.net, 0, true))
        .collect();
    let mirrored_crowd = moved_metal(crowded, "z", 0, true);
    let (cuts, pads) = enclosures_of(
        &mirrored,
        &mirrored_crowd,
        &room(BOX),
        &[],
        &group,
        &[],
        true,
        false,
    );
    let mut got: Vec<(&str, &str)> = (padded_or_why(&cuts, &pads).into_iter())
        .map(|(net, _, why)| (net, why))
        .collect();
    got.sort();
    assert_eq!(got, [("a", matched), ("b", spacing)]);
    let (_, pads) = enclosures_of(&pairs, crowded, &room(BOX), &[], &group, &[], false, false);
    assert!(pads[0].pad.is_some(), "{pads:?}");
    // Uncrowded, both take theirs alike.
    let (_, pads) = enclosures_of(&pairs, &[], &room(BOX), &[], &group, &[], true, false);
    let size = |o: &EndPad| {
        let q = pad_rect(o);
        (q.width(), q.spans().1)
    };
    assert_eq!(size(&pads[0]), size(&pads[1]));
}

#[test]
fn a_pad_over_its_nets_pin_is_kept_out() {
    // EnclosureTest.test_a_pad_over_its_nets_pin_is_kept_out: where
    // `keep_pins`, a pad that would overlap a pin of its net on its layer,
    // what a parent lands on, goes without (`ON_PIN`); its net's pin on
    // another layer keeps nothing out, and without `keep_pins` the pad is
    // drawn over its pin.
    let pair = [via2("a", 0, 280)];
    let pin = s("m2", -140, -200, 140, 200, "a");
    let pinned = |pin: &Kept| Room {
        pins: vec![pin.clone()],
        ..room(BOX)
    };
    let (_, pads) = enclosures_of(&pair, &[], &pinned(&pin), &[], &[], &[], false, true);
    let got: Vec<(bool, &str)> = pads
        .iter()
        .map(|p| (p.pad.is_some(), p.why.as_str()))
        .collect();
    assert_eq!(
        got,
        [(false, "its net's pin, the metal that a parent lands on")]
    );
    let on_m3 = Kept {
        layer: "m3".into(),
        ..pin.clone()
    };
    let (_, pads) = enclosures_of(&pair, &[], &pinned(&on_m3), &[], &[], &[], false, true);
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert!(pads[0].pad.is_some());
    let (_, pads) = enclosures_of(&pair, &[], &pinned(&pin), &[], &[], &[], false, false);
    assert_eq!(pads.len(), 1, "{pads:?}");
    assert!(pads[0].pad.is_some());
}

#[test]
fn a_foreign_cut_is_judged_only_on_layers_the_cells_own_metal_draws() {
    // A placed block's or subcell's cut (`own: false`) is judged only on a
    // conductor whose end (for EndPads, `draws_end`) or cut overlap (for
    // Enclosures) is drawn by the cell's own metal (`own: true`), never on
    // another layer of the cut and never by a non-own (`pass_through`) copy.
    let gf = gf();
    let foreign = |shape: Kept| Scoped {
        shape,
        scope: String::new(),
        source: 1,
        own: false,
    };
    let cut = foreign(s("via2", -130, -130, 130, 130, "a"));
    // Child's m2 line running down to y = -1000 with 60 nm enclosure on left,
    // right and top (< 70 nm GF180MCU D relaxed end enclosure, so Enclosures
    // genuinely proposes an m2 pad), and child's m3 line running up to
    // y = 1000 (far stations at y = -630 on m2 and y = 630 on m3).
    let child_m2 = foreign(s("m2", -190, -1000, 190, 190, "a"));
    let child_m3 = foreign(s("m3", -140, -190, 140, 1000, "a"));
    let mut drawn = Drawn::new();
    drawn.push("m2", "a", "X1".into(), child_m2.shape.rect);
    drawn.push("m3", "a", "X1".into(), child_m3.shape.rect);
    let images = HashMap::new();
    let run_cut = |reading: Reading, cut_in: &Scoped, parent_m3: Scoped| {
        let mut reading = Landings {
            reading,
            drawn: &drawn,
            directed: reading == Reading::EndPads,
        };
        end_pads::<Infallible>(
            &gf,
            &gf,
            &room(BOX),
            std::slice::from_ref(cut_in),
            &ordered(vec![
                cut_in.clone(),
                child_m2.clone(),
                child_m3.clone(),
                parent_m3,
            ]),
            &options(&images, &[]),
            &mut reading,
        )
        .expect("end_pads")
    };
    let run = |reading: Reading, parent_m3: Scoped| run_cut(reading, &cut, parent_m3);

    // Positive control: with `own: true` on the cut, the exact same geometry
    // produces BOTH m2 and m3 candidates for EndPads AND for Enclosures.
    let own_m3_over = own(s("m3", -140, -190, 140, 1000, "a"));
    let own_cut = own(cut.shape.clone());
    let mut ctrl_end: Vec<String> = run_cut(Reading::EndPads, &own_cut, own_m3_over.clone())
        .into_iter()
        .map(|o| o.line.shape.layer)
        .collect();
    ctrl_end.sort();
    assert_eq!(ctrl_end, ["m2", "m3"]);
    let mut ctrl_enc: Vec<String> = run_cut(Reading::Enclosures, &own_cut, own_m3_over.clone())
        .into_iter()
        .map(|o| o.line.shape.layer)
        .collect();
    ctrl_enc.sort();
    assert_eq!(ctrl_enc, ["m2", "m3"]);

    // 1. Parent's own m3 overlaps the cut and reaches its far station (y = 630),
    // with no parent m2: EndPads and Enclosures both judge m3 alone, never m2.
    let end_layers: Vec<String> = run(Reading::EndPads, own_m3_over.clone())
        .into_iter()
        .map(|o| o.line.shape.layer)
        .collect();
    assert_eq!(end_layers, ["m3"]);
    let enc_layers: Vec<String> = run(Reading::Enclosures, own_m3_over)
        .into_iter()
        .map(|o| o.line.shape.layer)
        .collect();
    assert_eq!(enc_layers, ["m3"]);

    // 2. Parent's own m3 stands at the far station (y = 630) without overlapping
    // the cut (y = -130..130): EndPads judges m3, Enclosures judges neither.
    let own_m3_near = own(s("m3", -140, 200, 140, 1000, "a"));
    let near_end_layers: Vec<String> = run(Reading::EndPads, own_m3_near.clone())
        .into_iter()
        .map(|o| o.line.shape.layer)
        .collect();
    assert_eq!(near_end_layers, ["m3"]);
    assert!(run(Reading::Enclosures, own_m3_near).is_empty());

    // 3. A non-own m3 copy (pass_through: `own: false`) over the cut triggers
    // neither EndPads nor Enclosures on either layer.
    let copied_m3 = Scoped {
        shape: s("m3", -140, -190, 140, 1000, "a"),
        scope: "X1".into(),
        source: 1,
        own: false,
    };
    assert!(run(Reading::EndPads, copied_m3.clone()).is_empty());
    assert!(run(Reading::Enclosures, copied_m3).is_empty());
}

#[test]
fn ineligible_foreign_conductor_is_rejected_before_building_components() {
    // On a shared net with hundreds of foreign m2 rectangles and no own m2,
    // `Landings::read` on a foreign via2 rejects m2 via `own_near` before
    // building m2's `Components`, keeping `JOINS` and `LANDING_READS` bounded
    // to the few m3 shapes instead of the 400 foreign m2 shapes.
    let gf = gf();
    let foreign = |shape: Kept| Scoped {
        shape,
        scope: String::new(),
        source: 1,
        own: false,
    };
    let cut = foreign(s("via2", -130, -130, 130, 130, "a"));
    let child_m3 = foreign(s("m3", -140, -190, 140, 1000, "a"));
    let parent_m3 = own(s("m3", -140, -190, 140, 1000, "a"));
    let mut drawn = Drawn::new();
    drawn.push("m3", "a", "X1".into(), child_m3.shape.rect);
    let mut obstacles = vec![cut.clone(), child_m3, parent_m3];
    for k in 0..400 {
        let x0 = k * 1_000;
        let m2 = foreign(s("m2", x0 - 190, -1000, x0 + 190, 190, "a"));
        drawn.push("m2", "a", "X1".into(), m2.shape.rect);
        obstacles.push(m2);
    }
    let big_box = Rect::new(-5_000, -5_000, 410_000, 5_000);
    let images = HashMap::new();
    let mut reading = Landings {
        reading: Reading::EndPads,
        drawn: &drawn,
        directed: true,
    };
    JOINS.with(|j| j.set(0));
    LANDING_READS.with(|r| r.set(0));
    let outcomes = end_pads::<Infallible>(
        &gf,
        &gf,
        &room(big_box),
        std::slice::from_ref(&cut),
        &ordered(obstacles),
        &options(&images, &[]),
        &mut reading,
    )
    .expect("end_pads");
    let joins = JOINS.with(std::cell::Cell::get);
    let reads = LANDING_READS.with(std::cell::Cell::get);
    let layers: Vec<&str> = outcomes
        .iter()
        .map(|o| o.line.shape.layer.as_str())
        .collect();
    assert_eq!(layers, ["m3"]);
    assert!(
        joins < 50,
        "m2 components should not be built for ineligible foreign conductor: JOINS={joins}"
    );
    assert!(
        reads < 50,
        "foreign m2 shapes should not be scanned: LANDING_READS={reads}"
    );
}

#[test]
fn exposed_end_after_withdrawal_is_rejudged_not_stamped_with_unrelated_blocker() {
    // 1. `reconcile_surviving` drops a stale `COVERED` outcome on an unowned
    // foreign cut and returns any exposed cut in `unjudged_cuts` instead of
    // fabricating a blocker from withdrawals elsewhere in the cell.
    let gf = gf();
    let foreign_cut = Scoped {
        shape: s("via1", -130, -130, 130, 130, "a"),
        scope: "X1".into(),
        source: 1,
        own: false,
    };
    let child_m1 = Scoped {
        shape: s("m1", -140, -190, 140, 1000, "a"),
        scope: "X1".into(),
        source: 1,
        own: false,
    };
    let exposed_cut = own(s("via1", 2000 - 130, -130, 2000 + 130, 130, "b"));
    let exposed_m1 = own(s("m1", 2000 - 140, -190, 2000 + 140, 1000, "b"));
    let cuts = [foreign_cut.clone(), exposed_cut.clone()];
    let ordered_idx = [0usize, 1usize];
    let obstacles = ordered(vec![foreign_cut, child_m1.clone(), exposed_cut, exposed_m1]);
    let mut drawn = Drawn::new();
    drawn.push("m1", "a", "X1".into(), child_m1.shape.rect);
    let added_shapes = HashSet::from([s("m1", -190, -190, 190, 190, "a")]);
    let outcomes = vec![EndPad {
        cut: 0,
        line: child_m1,
        pad: None,
        why: COVERED.into(),
        fills: Vec::new(),
    }];
    let mut reading = Landings {
        reading: Reading::EndPads,
        drawn: &drawn,
        directed: true,
    };
    let Surviving { kept, unjudged, .. } = reconcile_surviving::<Infallible>(
        &gf,
        &gf,
        &room(Rect::new(-3000, -3000, 5000, 5000)),
        &outcomes,
        &cuts,
        &ordered_idx,
        &obstacles,
        &added_shapes,
        &HashSet::new(),
        &HashMap::new(),
        &mut reading,
    )
    .expect("reconcile_surviving");
    assert!(
        kept.is_empty(),
        "stale foreign COVERED must be dropped: {kept:?}"
    );
    assert_eq!(unjudged, vec![1]);

    // 2. End-to-end through `end_pads`: net `a` triggers a real withdrawal in
    // `withdrawn_notches` (as in `a_pad_that_a_withdrawn_pad_covered_goes_without_too`),
    // while an isolated cut on net `b` is suppressed during the initial rounds
    // and exposed only after the withdrawal. Re-judging runs the full proposal
    // checks on net `b`:
    //   - when unblocked, net `b` gets its pad drawn (never a fabricated notch blocker);
    //   - when blocked by another net `c`, net `b` gets its real spacing blocker.
    struct HiddenUntilWithdrawn {
        inner: Read,
        hidden_cut: usize,
        hide_calls: usize,
    }
    impl Candidates<Infallible> for HiddenUntilWithdrawn {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut == self.hidden_cut && self.hide_calls > 0 {
                self.hide_calls -= 1;
                return Ok(Vec::new());
            }
            self.inner.read(tech, cut, at, shapes)
        }
    }

    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    let b_cut = s("via1", 3000 - 130, -130, 3000 + 130, 130, "b");
    let b_m1 = s("m1", 3000 - 140, -190, 3000 + 140, 1000, "b");
    let cuts = [own(lower.clone()), own(upper.clone()), own(b_cut.clone())];
    let base_obstacles = vec![
        own(strip),
        own(s("m1", -130, -95, 130, 805, "a")),
        own(s("m1", 270, -740, 530, -340, "y")),
        own(lower),
        own(upper),
        own(b_cut),
        own(b_m1),
    ];
    let images = HashMap::new();
    let big_room = room(Rect::new(-3000, -3000, 6000, 3000));

    // Subcase A: net `b` is isolated and unblocked -> re-judging draws its pad.
    let mut cand_unblocked = HiddenUntilWithdrawn {
        inner: Read(Reading::EndPads),
        hidden_cut: 2,
        hide_calls: 2,
    };
    let found = end_pads(
        &gf,
        &gf,
        &big_room,
        &cuts,
        &ordered(base_obstacles.clone()),
        &options(&images, &[]),
        &mut cand_unblocked,
    )
    .expect("end_pads unblocked");
    let b_outcome = found
        .iter()
        .find(|o| o.cut == 2)
        .expect("outcome for cut 2");
    assert!(
        b_outcome.pad.is_some() && b_outcome.why.is_empty(),
        "isolated exposed end on net b must be padded, not given a fabricated blocker: {b_outcome:?}"
    );
    let a_upper = found
        .iter()
        .find(|o| o.cut == 1)
        .expect("outcome for cut 1");
    assert_eq!(a_upper.why, UNCOVERED_NOTCH);

    // Subcase B: another net `c` blocks net `b` -> re-judging records SPACING.
    let mut blocked_obstacles = base_obstacles;
    blocked_obstacles.push(own(s("m1", 3220, -300, 3500, 300, "c")));
    let mut cand_blocked = HiddenUntilWithdrawn {
        inner: Read(Reading::EndPads),
        hidden_cut: 2,
        hide_calls: 2,
    };
    let found_blocked = end_pads(
        &gf,
        &gf,
        &big_room,
        &cuts,
        &ordered(blocked_obstacles),
        &options(&images, &[]),
        &mut cand_blocked,
    )
    .expect("end_pads blocked");
    let b_blocked = found_blocked
        .iter()
        .find(|o| o.cut == 2)
        .expect("outcome for cut 2");
    assert!(b_blocked.pad.is_none());
    assert_eq!(
        b_blocked.why, SPACING,
        "blocked exposed end on net b must get its real spacing blocker: {b_blocked:?}"
    );
}

#[test]
fn late_round_pad_acquiring_second_conductor_on_enrolled_foreign_cut_is_judged() {
    // A foreign `via2` (`target`, index 0) is already enrolled before round 1
    // because parent `m3` lands on it. Four chained `m2` cuts cascade across
    // rounds 1..4; the pad placed in round 4 reaches `target` on `m2`.
    // Round 5 must run on the affected worklist (without re-reading unrelated
    // already-decided cuts) and pad `target` on `m2` as well as `m3`.
    let gf = gf();
    let target = Scoped {
        shape: s("via2", -130, -130, 130, 130, "a"),
        scope: "X1".into(),
        source: 1,
        own: false,
    };
    let chain_x = |k: i64| 2_000 * (k + 1);
    let mut cuts: Vec<Scoped> = vec![target.clone()];
    for k in 0..4 {
        let x = chain_x(k);
        cuts.push(own(s("via1", x - 130, -130, x + 130, 130, "a")));
    }
    // Add 20 unrelated cuts on other nets to verify round 5 reads only the
    // affected worklist rather than rescanning every enrolled cut.
    for u in 0..20_i64 {
        let x = 20_000 + u * 2_000;
        cuts.push(own(s(
            "via1",
            x - 130,
            -130,
            x + 130,
            130,
            &format!("u{u}"),
        )));
    }
    let obstacles = ordered(cuts.clone());
    let m3_line = own(s("m3", -140, -190, 140, 1000, "a"));
    let m3_pad = own(s("m3", -200, -190, 200, 190, "a"));
    let m2_line = own(s("m2", -1000, -140, 190, 140, "a"));
    let m2_pad = own(s("m2", -190, -200, 190, 200, "a"));
    let pad_for = |k: i64| {
        let x = chain_x(k);
        own(s("m2", x - 190, -190, x + 190, 190, "a"))
    };
    let line_for = |k: i64| {
        let x = chain_x(k);
        own(s("m2", x - 140, -190, x + 140, 1000, "a"))
    };

    struct FourRoundCascade {
        m3_line: Scoped,
        m3_pad: Scoped,
        m2_line: Scoped,
        m2_pad: Scoped,
        chain_lines: Vec<Scoped>,
        chain_pads: Vec<Scoped>,
        unrelated_reads: usize,
    }
    impl Candidates<Infallible> for FourRoundCascade {
        fn read(
            &mut self,
            _tech: &Tech,
            cut: usize,
            _at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            let has_pad = |pad: &Scoped| shapes.all().iter().any(|s| s.shape == pad.shape);
            match cut {
                0 => {
                    let mut out = vec![(self.m3_line.clone(), self.m3_pad.clone())];
                    // `target` acquires its `m2` landing only after round 4 adds `chain_pads[3]`.
                    if has_pad(&self.chain_pads[3]) {
                        out.push((self.m2_line.clone(), self.m2_pad.clone()));
                    }
                    Ok(out)
                }
                1 => Ok(vec![(
                    self.chain_lines[0].clone(),
                    self.chain_pads[0].clone(),
                )]),
                2..=4 => {
                    let k = cut - 1;
                    if has_pad(&self.chain_pads[k - 1]) {
                        Ok(vec![(
                            self.chain_lines[k].clone(),
                            self.chain_pads[k].clone(),
                        )])
                    } else {
                        Ok(Vec::new())
                    }
                }
                _ => {
                    self.unrelated_reads += 1;
                    Ok(Vec::new())
                }
            }
        }
    }

    let mut cand = FourRoundCascade {
        m3_line,
        m3_pad,
        m2_line,
        m2_pad,
        chain_lines: (0..4).map(line_for).collect(),
        chain_pads: (0..4).map(pad_for).collect(),
        unrelated_reads: 0,
    };
    let round4_pad = pad_for(3).shape;
    let target_cut = target.clone();
    let mut discover = |added: &Kept| -> Vec<Scoped> {
        if *added == round4_pad {
            vec![target_cut.clone()]
        } else {
            Vec::new()
        }
    };
    let images = HashMap::new();
    let big_room = room(Rect::new(-5_000, -5_000, 70_000, 5_000));
    let found = end_pads_discovering(
        &gf,
        &gf,
        &big_room,
        &mut cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
        &mut discover,
    )
    .expect("end_pads_discovering");

    let mut target_layers: Vec<(&str, bool)> = found
        .iter()
        .filter(|o| o.cut == 0)
        .map(|o| (o.line.shape.layer.as_str(), o.pad.is_some()))
        .collect();
    target_layers.sort();
    assert_eq!(
        target_layers,
        vec![("m2", true), ("m3", true)],
        "target must be padded on both m3 (round 1) and m2 (round 5): {found:?}"
    );
    // Unrelated cuts were read only during the initial 4 rounds (4 * 20 = 80),
    // never rescanned in round 5+ when only `target` was in the affected worklist.
    assert_eq!(cand.unrelated_reads, 80);
}

#[test]
fn spacing_blocker_from_disappeared_provisional_pad_is_revalidated() {
    // Net `a` (as in `a_pad_that_a_withdrawn_pad_covered_goes_without_too`)
    // draws provisional pads in round 1 (`upper` around y = 485..745, x = -190..190)
    // and withdraws them in round 2 / `withdrawn_notches`. Cut `b` stands right
    // beside `upper`'s provisional pad (x = 460, gap < 230 nm to x = 190 + wider
    // pad edge) and is read in round 2 while `upper`'s provisional pad is present,
    // so round 2 records `SPACING` on `b`. Once `upper`'s pad disappears,
    // `reconcile_surviving` revalidates `b` (not an intentional withdrawal) and
    // draws `b`'s pad against the surviving geometry.
    struct DelayedCut {
        inner: Read,
        delayed_cut: usize,
        skip_rounds: usize,
    }
    impl Candidates<Infallible> for DelayedCut {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut == self.delayed_cut && self.skip_rounds > 0 {
                self.skip_rounds -= 1;
                return Ok(Vec::new());
            }
            self.inner.read(tech, cut, at, shapes)
        }
    }

    let gf = gf();
    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    // `b` is a vertical m1 line [510, 770] x [425, 1400] with via1 [510, 770] x [485, 745]:
    // - `b_m1` (x0 = 510) clears `upper`'s round-1 pad (x1 = 190) and round-2
    //   pad (x1 = 250) by >= 260 nm (GF180MCU D relaxed m1 space), so `a` runs
    //   its full withdrawal sequence;
    // - `b` is delayed 2 rounds so round 3 judges `b`'s end pad [450, 830] x [425, 805]
    //   against `upper`'s provisional round-2 pad (x1 = 250 -> gap 200 nm < 260 nm),
    //   recording `SPACING` on `b`;
    // - once `withdrawn_notches` withdraws `upper`'s pad, `reconcile_surviving`
    //   revalidates `b` (not an intentional withdrawal) and draws `b`'s pad
    //   against `a`'s surviving obstacle (x1 = 130 -> gap 320 nm >= 260 nm).
    let b_cut = s("via1", 510, 485, 770, 745, "b");
    let b_m1 = s("m1", 510, 425, 770, 1400, "b");
    let cuts = [own(lower.clone()), own(upper.clone()), own(b_cut.clone())];
    let obstacles = ordered(vec![
        own(strip),
        own(s("m1", -130, -95, 130, 805, "a")),
        own(s("m1", 270, -740, 530, -340, "y")),
        own(lower),
        own(upper),
        own(b_cut),
        own(b_m1),
    ]);
    let images = HashMap::new();
    let mut cand = DelayedCut {
        inner: Read(Reading::EndPads),
        delayed_cut: 2,
        skip_rounds: 2,
    };
    let found = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
    )
    .expect("end_pads");
    let b_outcome = found.iter().find(|o| o.cut == 2).expect("outcome for b");
    assert!(
        b_outcome.pad.is_some() && b_outcome.why.is_empty(),
        "b must draw its pad once a's provisional pad disappears: {found:?}"
    );
    let a_lower = found
        .iter()
        .find(|o| o.cut == 0)
        .expect("outcome for lower");
    let a_upper = found
        .iter()
        .find(|o| o.cut == 1)
        .expect("outcome for upper");
    // With `a_upper` kept withdrawn (`UNCOVERED_NOTCH`), `a_lower` recovers
    // its smaller surviving pad (-190..190) cleanly with zero notches.
    assert!(
        a_lower.pad.is_some() && a_lower.why.is_empty(),
        "a_lower should converge to its smaller surviving pad: {found:?}"
    );
    assert_eq!(a_upper.why, UNCOVERED_NOTCH);
    let mut drawn: Vec<Kept> = obstacles.iter().map(|o| o.shape.clone()).collect();
    for o in &found {
        drawn.extend(o.pad.iter().map(|p| p.shape.clone()));
        drawn.extend(o.fills.iter().cloned());
    }
    assert_eq!(sites(&drawn), []);
}

#[test]
fn late_round_component_bridge_beyond_discovery_radius_schedules_cut() {
    // Cut 0 (`target`) at (0, 0) has two disconnected m1 pieces:
    //   - near piece covering the cut: [-190, 190] x [-140, 140] and vertical
    //     leg [-140, 140] x [-2500, -140];
    //   - far-station piece at x = -630: [-1000, -400] x [-140, 140] and vertical
    //     leg [-1000, -720] x [-2500, -140].
    // The two legs stop 580 nm apart at y = -2500 (2,500 nm below `target`,
    // well outside `end_pad_window` = 1,000 nm). Four chained cuts cascade
    // across rounds 1..4, and the round-4 pad bridges [-720, -140] x [-2500, -2220].
    // Component-merge scheduling must enqueue `target` for round 5 and draw its pad.
    let gf = gf();
    let target_cut = own(s("via1", -130, -130, 130, 130, "a"));
    let chain_x = |k: i64| 3_000 + 2_000 * k;
    let mut cuts: Vec<Scoped> = vec![target_cut.clone()];
    for k in 0..4 {
        let x = chain_x(k);
        cuts.push(own(s("via1", x - 130, -130, x + 130, 130, "a")));
    }
    let bridge_pad = own(s("m1", -720, -2500, -140, -2220, "a"));
    let bridge_line = own(s("m1", -720, -2500, -140, -2220, "a"));
    let chain_pad = |k: i64| {
        if k == 3 {
            bridge_pad.clone()
        } else {
            let x = chain_x(k);
            own(s("m2", x - 190, -190, x + 190, 190, "a"))
        }
    };
    let chain_line = |k: i64| {
        if k == 3 {
            bridge_line.clone()
        } else {
            let x = chain_x(k);
            own(s("m2", x - 140, -190, x + 140, 1000, "a"))
        }
    };
    let mut obstacles = cuts.clone();
    // Near piece covering `target` + leg down to y = -2500 (right edge stops at 190).
    obstacles.push(own(s("m1", -190, -140, 190, 140, "a")));
    obstacles.push(own(s("m1", -140, -2500, 140, -140, "a")));
    // Far-station piece at x = -630 + leg down to y = -2500 (gap of 210 nm to
    // near piece at y = 0 would be a notch; keep gap 250 nm: [-1000, -440]).
    obstacles.push(own(s("m1", -1000, -140, -440, 140, "a")));
    obstacles.push(own(s("m1", -1000, -2500, -720, -140, "a")));
    let obstacles = ordered(obstacles);

    struct BridgeCascade {
        read_target: Read,
        chain_lines: Vec<Scoped>,
        chain_pads: Vec<Scoped>,
    }
    impl Candidates<Infallible> for BridgeCascade {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut == 0 {
                return self.read_target.read(tech, cut, at, shapes);
            }
            let k = cut - 1;
            let ready = k == 0
                || shapes
                    .all()
                    .iter()
                    .any(|s| s.shape == self.chain_pads[k - 1].shape);
            if ready {
                Ok(vec![(
                    self.chain_lines[k].clone(),
                    self.chain_pads[k].clone(),
                )])
            } else {
                Ok(Vec::new())
            }
        }
    }

    let mut cand = BridgeCascade {
        read_target: Read(Reading::EndPads),
        chain_lines: (0..4).map(chain_line).collect(),
        chain_pads: (0..4).map(chain_pad).collect(),
    };
    let images = HashMap::new();
    let big_room = room(Rect::new(-5_000, -5_000, 15_000, 5_000));
    let found = end_pads(
        &gf,
        &gf,
        &big_room,
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
    )
    .expect("end_pads");
    let target_outcome = found
        .iter()
        .find(|o| o.cut == 0 && o.line.shape.layer == "m1")
        .expect("target must be scheduled and judged after round-4 component bridge");
    assert!(
        target_outcome.pad.is_some(),
        "target must draw its m1 pad after round-4 bridge: {target_outcome:?}"
    );
}

#[test]
fn mirror_partner_with_no_image_pad_is_reopened_with_exposed_member() {
    // Mirror pair `p` (x = -2000) and `q` (x = +2000) across x = 0, alongside
    // net `a`'s withdrawal. While `p` is suppressed in the initial rounds, `q`
    // gets `NO_IMAGE_PAD`. Once net `a`'s withdrawal triggers reconciliation and
    // `p` becomes eligible, retry must reopen `q` together with `p` so the
    // mirror group draws both pads.
    struct HiddenPartner {
        inner: Read,
        hidden_cut: usize,
        hide_calls: usize,
    }
    impl Candidates<Infallible> for HiddenPartner {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut == self.hidden_cut && self.hide_calls > 0 {
                self.hide_calls -= 1;
                return Ok(Vec::new());
            }
            self.inner.read(tech, cut, at, shapes)
        }
    }

    let gf = gf();
    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    let (p_cut, p_m1) = via1("p", -2000);
    let (q_cut, q_m1) = via1("q", 2000);
    let cuts = [
        own(lower.clone()),
        own(upper.clone()),
        p_cut.clone(),
        q_cut.clone(),
    ];
    let obstacles = ordered(vec![
        own(strip),
        own(s("m1", -130, -95, 130, 805, "a")),
        own(s("m1", 270, -740, 530, -340, "y")),
        own(lower),
        own(upper),
        p_cut,
        p_m1,
        q_cut,
        q_m1,
    ]);
    let images = HashMap::from([
        ("p".to_string(), "q".to_string()),
        ("q".to_string(), "p".to_string()),
    ]);
    let mut cand = HiddenPartner {
        inner: Read(Reading::EndPads),
        hidden_cut: 2,
        hide_calls: 2,
    };
    let found = end_pads(
        &gf,
        &gf,
        &room(Rect::new(-4000, -4000, 4000, 4000)),
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
    )
    .expect("end_pads");
    let p_outcome = found.iter().find(|o| o.cut == 2).expect("outcome for p");
    let q_outcome = found.iter().find(|o| o.cut == 3).expect("outcome for q");
    assert!(
        p_outcome.pad.is_some() && q_outcome.pad.is_some(),
        "mirror pair (p, q) must reopen and draw both pads together: p={p_outcome:?}, q={q_outcome:?}"
    );
}

#[test]
fn replacement_pad_blocker_from_disappeared_provisional_pad_is_revalidated() {
    // Variant of `spacing_blocker_from_disappeared_provisional_pad_is_revalidated`
    // where `b` ALREADY drew a smaller pad in round 1 (`Some(P_b1)`), then in
    // round 2 `b`'s replacement pad (`P_b2`) collided with `upper`'s provisional
    // round-1 pad (`Some -> None` with `SPACING`). Once `upper`'s pad is
    // withdrawn, `reconcile_surviving` sees `P_b2` is no longer blocked against
    // the surviving geometry and re-judges `b` so `b` draws its pad, while
    // `a_lower` (whose replacement is still blocked by permanent obstacle `y`)
    // keeps `SPACING`.
    struct TwoStageB {
        inner: Read,
        b_cut: usize,
        b_line1: Scoped,
        b_pad1: Scoped,
        b_line2: Scoped,
        b_pad2: Scoped,
    }
    impl Candidates<Infallible> for TwoStageB {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut != self.b_cut {
                return self.inner.read(tech, cut, at, shapes);
            }
            let has_pad1 = shapes.all().iter().any(|s| s.shape == self.b_pad1.shape);
            if has_pad1 {
                Ok(vec![(self.b_line2.clone(), self.b_pad2.clone())])
            } else {
                Ok(vec![(self.b_line1.clone(), self.b_pad1.clone())])
            }
        }
    }

    let gf = gf();
    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    // `b` is at [540, 800] x [485, 745] with m1 [540, 800] x [425, 1400]:
    // - round 1 `b_pad1` [480, 860] x [425, 805] clears `upper`'s round-1 pad
    //   (x1 = 190 -> gap 290 >= 260) AND `upper`'s round-2 pad (x1 = 250 ->
    //   gap 230... keep `b_m1` at x0 = 560, `b_pad1` x0 = 510 -> clears 250 by 260);
    // - round 2 replacement `b_pad2` [430, 890] x [425, 805] collides with
    //   `upper`'s provisional round-1 pad (x1 = 190 -> gap 240 < 260 -> SPACING),
    //   but clears `a`'s surviving obstacle (x1 = 130 -> gap 300 >= 260).
    let b_cut = s("via1", 560, 485, 820, 745, "b");
    let b_m1 = s("m1", 560, 425, 820, 1400, "b");
    let b_line1 = own(s("m1", 560, 425, 820, 1400, "b"));
    let b_pad1 = own(s("m1", 510, 425, 880, 805, "b"));
    let b_line2 = own(s("m1", 510, 425, 880, 1400, "b"));
    let b_pad2 = own(s("m1", 430, 425, 910, 805, "b"));
    let cuts = [own(lower.clone()), own(upper.clone()), own(b_cut.clone())];
    let obstacles = ordered(vec![
        own(strip),
        own(s("m1", -130, -95, 130, 805, "a")),
        own(s("m1", 270, -740, 530, -340, "y")),
        own(lower),
        own(upper),
        own(b_cut),
        own(b_m1),
    ]);
    let images = HashMap::new();
    let mut cand = TwoStageB {
        inner: Read(Reading::EndPads),
        b_cut: 2,
        b_line1,
        b_pad1,
        b_line2,
        b_pad2,
    };
    let found = end_pads(
        &gf,
        &gf,
        &room(BOX),
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
    )
    .expect("end_pads");
    let b_outcome = found.iter().find(|o| o.cut == 2).expect("outcome for b");
    assert!(
        b_outcome.pad.is_some() && b_outcome.why.is_empty(),
        "b must draw its pad after upper's provisional pad disappears: {found:?}"
    );
    let a_lower = found
        .iter()
        .find(|o| o.cut == 0)
        .expect("outcome for lower");
    let a_upper = found
        .iter()
        .find(|o| o.cut == 1)
        .expect("outcome for upper");
    // With `a_upper` kept withdrawn (`UNCOVERED_NOTCH`), `a_lower` recovers
    // its smaller surviving pad (-190..190) and `b` converges to `b_pad2`,
    // with zero notches.
    assert!(
        a_lower.pad.is_some() && a_lower.why.is_empty(),
        "a_lower should converge to its smaller surviving pad: {found:?}"
    );
    assert_eq!(a_upper.why, UNCOVERED_NOTCH);
    let mut drawn: Vec<Kept> = obstacles.iter().map(|o| o.shape.clone()).collect();
    for o in &found {
        drawn.extend(o.pad.iter().map(|p| p.shape.clone()));
        drawn.extend(o.fills.iter().cloned());
    }
    assert_eq!(sites(&drawn), []);
}

#[test]
fn late_fourth_mirror_member_reopens_ambiguous_image_group() {
    // Four mirrored corners across both x = 0 and y = 0 (`images["a"] = "b"`):
    // round 1 has only three corners readable -> all three receive
    // `AMBIGUOUS_IMAGE`. A trigger cut's round-1 pad discovers the fourth
    // corner for round 2; reopening the `AMBIGUOUS_IMAGE` partners together
    // with the fourth corner closes the mirror group so all four draw pads.
    let gf = gf();
    let corner = |net: &str, x: i64, y: i64| {
        let cut = own(s("via1", x - 130, y - 130, x + 130, y + 130, net));
        let line = if y > 0 {
            own(s("m1", x - 140, y - 190, x + 140, y + 1000, net))
        } else {
            own(s("m1", x - 140, y - 1000, x + 140, y + 190, net))
        };
        (cut, line)
    };
    let (c0, l0) = corner("a", -1000, -1000);
    let (c1, l1) = corner("b", 1000, -1000);
    let (c2, l2) = corner("b", -1000, 1000);
    let (c3, l3) = corner("a", 1000, 1000);
    // An independent trigger cut on net `t` (self-mirrored: `images` omits `t`)
    // whose round-1 pad discovers the 4th corner `c3` for round 2.
    let (t_cut, t_line) = via1("t", 0);
    let mut cuts = vec![t_cut.clone(), c0.clone(), c1.clone(), c2.clone()];
    let obstacles = ordered(vec![t_cut, t_line, c0, l0, c1, l1, c2, l2, c3.clone(), l3]);
    let images = HashMap::from([
        ("a".to_string(), "b".to_string()),
        ("b".to_string(), "a".to_string()),
    ]);
    let mut discover = |added: &Kept| -> Vec<Scoped> {
        if added.net == "t" {
            vec![c3.clone()]
        } else {
            Vec::new()
        }
    };
    let found = end_pads_discovering(
        &gf,
        &gf,
        &room(Rect::new(-4000, -4000, 4000, 4000)),
        &mut cuts,
        &obstacles,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
        &mut discover,
    )
    .expect("end_pads_discovering");
    let mut corner_outcomes: Vec<(usize, bool, &str)> = found
        .iter()
        .filter(|o| o.cut >= 1)
        .map(|o| (o.cut, o.pad.is_some(), o.why.as_str()))
        .collect();
    corner_outcomes.sort_by_key(|o| o.0);
    assert_eq!(
        corner_outcomes,
        vec![(1, true, ""), (2, true, ""), (3, true, ""), (4, true, ""),],
        "all four mirror corners must draw pads once the fourth corner closes the group: {found:?}"
    );
}

#[test]
fn retry_pass_converges_past_round_one_on_reopened_twin_vias() {
    // A twin-via pair on a narrow 260 nm m1 strip must run multiple rounds to
    // converge (round 1: 380 nm pads -> round 2: 500 nm -> round 3: 620 nm).
    // When judged in a post-withdrawal retry pass:
    //   1. Unobstructed, the retry pass must run past round 1 all the way to
    //      the converged 620 nm pads (90..710), never freezing undersized
    //      round-1 pads (210..590).
    //   2. When a static obstacle blocks the round-3 620 nm pad (90..710) with
    //      SPACING (while leaving room for 380 nm and 500 nm), both vias must
    //      fail with SPACING and terminate at the fixed point rather than
    //      freezing undersized round-1 pads.
    let gf = gf();
    let lower = s("via1", 270, 830, 530, 1090, "y");
    let upper = s("via1", 270, 1350, 530, 1610, "y");
    let y_m1 = s("m1", 270, 770, 530, 1670, "y");

    // Subcase A: trigger a real withdrawal on unrelated net `a` while hiding
    // the twin vias until reconciliation so they are judged solely in retry.
    struct HideUntilRetry {
        inner: Read,
        hidden: [usize; 2],
        hide_calls: [usize; 2],
    }
    impl Candidates<Infallible> for HideUntilRetry {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            for (slot, &target) in self.hidden.iter().enumerate() {
                if cut == target && self.hide_calls[slot] > 0 {
                    self.hide_calls[slot] -= 1;
                    return Ok(Vec::new());
                }
            }
            self.inner.read(tech, cut, at, shapes)
        }
    }

    let a_lower = s("via1", -3130, -35, -2870, 225, "a");
    let a_upper = s("via1", -3130, 485, -2870, 745, "a");
    let a_strip = Kept {
        relaxed_strip: true,
        ..s("m1", -3180, -95, -2820, 220, "a")
    };
    let cuts = [
        own(a_lower.clone()),
        own(a_upper.clone()),
        own(lower.clone()),
        own(upper.clone()),
    ];
    let obstacles = ordered(vec![
        own(a_strip),
        own(s("m1", -3130, -95, -2870, 805, "a")),
        own(s("m1", -2730, -740, -2470, -340, "z")),
        own(a_lower),
        own(a_upper),
        own(y_m1.clone()),
        own(lower.clone()),
        own(upper.clone()),
    ]);
    let images = HashMap::new();
    let mut hidden_retry = HideUntilRetry {
        inner: Read(Reading::EndPads),
        hidden: [2, 3],
        hide_calls: [2, 2],
    };
    let found_retry = end_pads(
        &gf,
        &gf,
        &room(Rect::new(-5000, -2000, 3000, 3000)),
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut hidden_retry,
    )
    .expect("end_pads retry unobstructed");
    let twin_retry: Vec<(usize, Option<Rect>, &str)> = found_retry
        .iter()
        .filter(|o| o.cut >= 2)
        .map(|o| (o.cut, o.pad.as_ref().map(|p| p.shape.rect), o.why.as_str()))
        .collect();
    assert_eq!(
        twin_retry,
        vec![
            (2, Some(Rect::new(90, 770, 710, 1150)), ""),
            (3, Some(Rect::new(90, 1290, 710, 1670)), ""),
        ],
        "twin vias judged in retry must converge to 620 nm pads: {found_retry:?}"
    );

    // Subcase B: static obstacle `q` at x1 = -160 leaves room for round-1
    // (210..590) and round-2 (150..650) pads, but blocks round-3 (90..710)
    // with SPACING (gap 250 < 260 nm).
    let blocked_cuts = [own(lower.clone()), own(upper.clone())];
    let blocked_obstacles = ordered(vec![
        own(y_m1),
        own(s("m1", -440, 770, -160, 1670, "q")),
        own(lower),
        own(upper),
    ]);
    let found_blocked = end_pads(
        &gf,
        &gf,
        &room(Rect::new(-1000, 0, 2000, 3000)),
        &blocked_cuts,
        &blocked_obstacles,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("end_pads blocked round 3");
    assert_eq!(
        outcomes(&found_blocked),
        vec![(0, None, SPACING), (1, None, SPACING)],
        "twin vias blocked in round 3 must not freeze undersized round-1/2 pads: {found_blocked:?}"
    );
}

#[test]
fn stale_replacement_blocker_is_reopened_when_surviving_pad_shrinks() {
    // Net `a` runs the `a_pad_that_a_withdrawn_pad_covered_goes_without_too`
    // sequence on `lower` (cut 0) and `upper` (cut 1): in round 1 `upper` draws
    // a provisional pad on net `a`, and in round 2 / `withdrawn_notches` it is
    // withdrawn. Cut 2 (`c`, on net `a` at x = 2000) reads a small pad
    // `c_pad_small` whenever `upper`'s provisional pad is absent, and a wider
    // replacement pad `c_pad_big` whenever `upper`'s provisional pad is present:
    //   - Round 1: `c` draws `c_pad_small` (x1 = 2190, clearing permanent
    //     obstacle `z` at x0 = 2470 by 280 >= 260 nm).
    //   - Round 2: `upper`'s provisional pad is in net `a`'s shapes, so `c`
    //     requests `c_pad_big` (x1 = 2250, gap 220 < 260 nm to `z` -> SPACING),
    //     replacing `Some(c_pad_small)` with `None (SPACING)`.
    //   - After `upper` is withdrawn, `c_pad_big` STILL hits permanent obstacle
    //     `z`, while `c`'s surviving candidate shrinks back to `c_pad_small`,
    //     which fits cleanly. Reconciliation must reopen `c` so it converges to
    //     `c_pad_small`.
    struct WidenedByUpper {
        inner: Read,
        c_cut: usize,
        upper_pad_y: i64,
        c_line_small: Scoped,
        c_pad_small: Scoped,
        c_line_big: Scoped,
        c_pad_big: Scoped,
        saw_big: bool,
    }
    impl Candidates<Infallible> for WidenedByUpper {
        fn read(
            &mut self,
            tech: &Tech,
            cut: usize,
            at: &Scoped,
            shapes: &NetShapes,
        ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
            if cut != self.c_cut {
                return self.inner.read(tech, cut, at, shapes);
            }
            let upper_padded = shapes.all().iter().any(|s| {
                s.shape.layer == "m1"
                    && s.shape.rect.y0 == self.upper_pad_y
                    && s.shape.rect.width() >= 380
            });
            if upper_padded {
                self.saw_big = true;
                Ok(vec![(self.c_line_big.clone(), self.c_pad_big.clone())])
            } else {
                Ok(vec![(self.c_line_small.clone(), self.c_pad_small.clone())])
            }
        }
    }

    let gf = gf();
    let lower = s("via1", -130, -35, 130, 225, "a");
    let upper = s("via1", -130, 485, 130, 745, "a");
    let c_cut = s("via1", 2000 - 130, -130, 2000 + 130, 130, "a");
    let strip = Kept {
        relaxed_strip: true,
        ..s("m1", -180, -95, 180, 220, "a")
    };
    let c_m1 = s("m1", 2000 - 130, -190, 2000 + 130, 800, "a");
    let c_line_small = own(c_m1.clone());
    let c_pad_small = own(s("m1", 2000 - 190, -190, 2000 + 190, 190, "a"));
    let c_line_big = own(s("m1", 2000 - 190, -190, 2000 + 190, 800, "a"));
    let c_pad_big = own(s("m1", 2000 - 250, -190, 2000 + 250, 190, "a"));
    let z_obs = s("m1", 2470, -300, 2750, 300, "z");
    let cuts = [own(lower.clone()), own(upper.clone()), own(c_cut.clone())];
    let obstacles = ordered(vec![
        own(strip),
        own(s("m1", -130, -95, 130, 805, "a")),
        own(s("m1", 270, -740, 530, -340, "y")),
        own(c_m1),
        own(z_obs),
        own(lower),
        own(upper),
        own(c_cut),
    ]);
    let images = HashMap::new();
    let test_room = room(Rect::new(-2000, -2000, 4000, 2500));
    // Verify `c_pad_big` still hits permanent obstacle `z` on the base geometry.
    let base_near = index_of(obstacles.iter().map(|o| &o.shape));
    assert_eq!(
        pad_blocker(&gf, &test_room, c_pad_big.shape.metal(), &base_near).expect("pad_blocker"),
        SPACING
    );
    let mut cand = WidenedByUpper {
        inner: Read(Reading::EndPads),
        c_cut: 2,
        upper_pad_y: 425,
        c_line_small,
        c_pad_small: c_pad_small.clone(),
        c_line_big,
        c_pad_big,
        saw_big: false,
    };
    let found = end_pads(
        &gf,
        &gf,
        &test_room,
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut cand,
    )
    .expect("end_pads");
    assert!(
        cand.saw_big,
        "test must exercise c requesting its wider replacement pad while upper's provisional pad is present"
    );
    let c_outcome = found.iter().find(|o| o.cut == 2).expect("outcome for c");
    assert_eq!(
        c_outcome.pad.as_ref().map(|p| p.shape.rect),
        Some(c_pad_small.shape.rect),
        "c must reopen and converge to its smaller surviving pad after upper disappears: {found:?}"
    );
    assert!(c_outcome.why.is_empty());
    let a_lower = found.iter().find(|o| o.cut == 0).expect("lower");
    let a_upper = found.iter().find(|o| o.cut == 1).expect("upper");
    assert!(
        a_lower.pad.is_some() && a_lower.why.is_empty(),
        "lower also recovers its smaller surviving pad once upper is withdrawn: {found:?}"
    );
    assert_eq!(a_upper.why, UNCOVERED_NOTCH);
    let mut drawn: Vec<Kept> = obstacles.iter().map(|o| o.shape.clone()).collect();
    for o in &found {
        drawn.extend(o.pad.iter().map(|p| p.shape.clone()));
        drawn.extend(o.fills.iter().cloned());
    }
    assert_eq!(sites(&drawn), []);
}

#[test]
fn retry_cycle_detection_tracks_enrolled_cuts_and_unjudged_ends() {
    // Cuts 0 and 1 are twin vias blocked in round 3 (`SPACING`), so pass 0
    // produces [(0, None, SPACING), (1, None, SPACING)]. During retry pass 1,
    // their temporary round-1 pad discovers a brand-new cut 2 (`cuts.len()`
    // grows 2 -> 3) while cuts 0 and 1 still end with the exact same
    // `(None, SPACING)` outcomes. Cycle detection must see the newly enrolled
    // cut / missing end and judge cut 2 rather than terminating early.
    let gf = gf();
    let lower = s("via1", 270, 830, 530, 1090, "y");
    let upper = s("via1", 270, 1350, 530, 1610, "y");
    let late = s("via1", 2500 - 130, 830, 2500 + 130, 1090, "b");
    let mut cuts = vec![own(lower.clone()), own(upper.clone())];
    let obstacles = ordered(vec![
        own(s("m1", 270, 770, 530, 1670, "y")),
        own(s("m1", -440, 770, -160, 1670, "q")),
        own(s("m1", 2500 - 140, 770, 2500 + 140, 2000, "b")),
        own(lower),
        own(upper),
        own(late.clone()),
    ]);
    let images = HashMap::new();
    let mut discover_calls = 0usize;
    let mut discover = |_shape: &Kept| -> Vec<Scoped> {
        discover_calls += 1;
        // Fire only during retry pass 1 (after pass 0's round-1 and round-2
        // pads/fills have already been added) so `cuts` grows inside retry.
        if discover_calls == 7 {
            vec![own(late.clone())]
        } else {
            Vec::new()
        }
    };
    let found = end_pads_discovering(
        &gf,
        &gf,
        &room(Rect::new(-1000, 0, 4000, 3000)),
        &mut cuts,
        &obstacles,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
        &mut discover,
    )
    .expect("end_pads_discovering");
    assert_eq!(cuts.len(), 3, "late cut must be discovered during retry");
    let late_outcome = found
        .iter()
        .find(|o| o.cut == 2)
        .expect("late cut 2 must be judged, not dropped by cycle termination");
    assert!(
        late_outcome.pad.is_some() && late_outcome.why.is_empty(),
        "late cut 2 must draw its pad: {found:?}"
    );
}

#[test]
fn marker_views_govern_poly_pad_sizing_notches_and_simultaneous_pairs() {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{
        GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker,
    };

    let gf_base = gf();
    let mut pdk = gf_base.pdk().clone();
    let layout = pdk.layout.get_or_insert_default();
    let add_marker = |layers: &mut Vec<Layer>, name: &str, gds: i32| {
        layers.push(Layer {
            name: name.into(),
            gds: MessageField::some(GdsLayer {
                layer: gds,
                datatype: 0,
                ..Default::default()
            }),
            min_width_nm: 500,
            min_space_nm: 500,
            ..Default::default()
        });
    };
    add_marker(&mut layout.layers, "mark_poly", 210);
    add_marker(&mut layout.layers, "mark_hi", 211);
    let outside_all = || {
        ["diff", "poly", "nwell"]
            .into_iter()
            .map(|l| MarkerSpace {
                layer: l.into(),
                space_nm: 240,
                ..Default::default()
            })
            .collect::<Vec<_>>()
    };
    layout.mos_markers.push(MosMarker {
        layer: "mark_poly".into(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        layers: vec![MarkerLayer {
            name: "poly".into(),
            min_width_nm: 420,
            min_space_nm: 430,
            ..Default::default()
        }],
        outside: outside_all(),
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_hi".into(),
        diffusion_enclosure_nm: 200,
        poly_enclosure_nm: 200,
        layers: vec![MarkerLayer {
            name: "poly".into(),
            min_width_nm: 420,
            min_space_nm: 500,
            ..Default::default()
        }],
        outside: outside_all(),
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".into(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".into(),
            markers: vec!["mark_poly".into()],
            ..Default::default()
        },
    ];
    let marked_tech = Tech::new(pdk).expect("valid marked tech");

    // 1. Candidate sizing under mark_poly:
    //    end_pad_candidates sizes poly pad to at least marked min_width (420 nm > 360 nm)
    let cut_a = s("contact", -290, 70, -70, 290, "a");
    let line_a = s("poly", -1000, 0, 0, 360, "a");
    let band = s("mark_poly", -1500, -500, 1500, 2200, "");
    let end_sized = relaxed_fill::end_pad_candidates(
        &marked_tech,
        cut_a.metal(),
        &[band.metal(), line_a.metal()],
    )
    .expect("marked end_pad_candidates");
    assert_eq!(end_sized.len(), 1);
    assert_eq!(
        end_sized[0].2.width(),
        420,
        "end pad width under mark_poly must use marked min_width 420 nm"
    );

    // 2. Two different-net poly end pads facing vertically under `mark_poly`
    //    (min_space = 430 nm vs base 240 nm):
    //    Line A y=[0, 360], pad A grows +70 nm up to y1=430;
    //    Line B y=[880, 1240], pad B grows -70 nm down to y0=810.
    //    Each pad alone clears the other's original landing by 450 nm (>= 430 nm),
    //    while both pads together stand 380 nm apart (< 430 nm marked minimum,
    //    well above base 240 nm).
    let cut_b = s("contact", -290, 950, -70, 1170, "b");
    let line_b = s("poly", -1000, 880, 0, 1240, "b");
    let cuts = [own(cut_a.clone()), own(cut_b.clone())];
    let obs_marked = ordered(vec![
        own(band.clone()),
        own(line_a.clone()),
        own(line_b.clone()),
        own(cut_a.clone()),
        own(cut_b.clone()),
    ]);
    let obs_unmarked = ordered(vec![
        own(line_a.clone()),
        own(line_b.clone()),
        own(cut_a.clone()),
        own(cut_b.clone()),
    ]);
    let mut test_room = room(Rect::new(-2500, -1500, 2500, 3000));
    test_room.allow_min_space = vec![statements::Relaxation {
        kind: statements::Relaxed::AllowMinSpace,
        nets: vec![],
        layers: vec!["poly".into()],
        at: vec![],
        why: "test marked minimum".into(),
    }];
    let images = HashMap::new();

    // Verify each pad individually passes pad_blocker against the full marked geometry!
    let near_marked = index_of(obs_marked.iter().map(|o| &o.shape));
    assert_eq!(
        pad_blocker(
            &marked_tech,
            &test_room,
            s("poly", -390, -70, 30, 430, "a").metal(),
            &near_marked
        )
        .expect("pad A alone"),
        "",
        "pad A alone clears line B (450 nm >= 430 nm)"
    );
    assert_eq!(
        pad_blocker(
            &marked_tech,
            &test_room,
            s("poly", -390, 810, 30, 1310, "b").metal(),
            &near_marked
        )
        .expect("pad B alone"),
        "",
        "pad B alone clears line A (450 nm >= 430 nm)"
    );

    // Together under mark_poly, grown pads stand 380 nm apart (< 430 nm marked
    // minimum) -> BOTH must be rejected as CONTESTED_PAD!
    let found_marked = end_pads(
        &marked_tech,
        &marked_tech,
        &test_room,
        &cuts,
        &obs_marked,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("marked end_pads");
    assert_eq!(found_marked.len(), 2);
    assert!(
        found_marked
            .iter()
            .all(|o| o.pad.is_none() && o.why == CONTESTED_PAD),
        "simultaneous poly pads violating marked 430 nm spacing must both be contested: {found_marked:?}"
    );

    // Control without marker: base poly space is 240 nm << 380 nm -> BOTH draw!
    let found_base = end_pads(
        &marked_tech,
        &marked_tech,
        &test_room,
        &cuts,
        &obs_unmarked,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("unmarked end_pads");
    assert!(
        found_base
            .iter()
            .all(|o| o.pad.is_some() && o.why.is_empty()),
        "without marker, both pads have plenty of room and must draw: {found_base:?}"
    );

    // 3. Mirror-group pairwise check under mark_poly (same vertical symmetry
    //    about y = 620: line A y=[0, 360], line B y=[880, 1240], bbox y=[-1000, 2240]):
    //    each clears the other's original landing, but together stand 380 < 430 nm -> SPACING!
    let mut mirror_room = test_room.clone();
    mirror_room.bbox = Rect::new(-2000, -1000, 2000, 2240);
    let mirror_images = HashMap::from([("a".into(), "b".into()), ("b".into(), "a".into())]);
    let found_mirror = end_pads(
        &marked_tech,
        &marked_tech,
        &mirror_room,
        &cuts,
        &obs_marked,
        &options(&mirror_images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("mirror marked end_pads");
    assert!(
        found_mirror
            .iter()
            .all(|o| o.pad.is_none() && o.why == SPACING),
        "mirrored poly pads violating marked 430 nm space must be blocked by SPACING: {found_mirror:?}"
    );

    // 4. Two pads under overlapping markers (pad A under mark_poly alone,
    //    pad B under mark_poly + mark_hi where mark_hi raises space to 500 nm):
    //    Line A y=[0, 360] (pad y1=430), Line B y=[950, 1310] (pad y0=880):
    //    each alone clears by 520 nm (>= 500 nm), together they stand 450 nm
    //    (< 500 nm from mark_hi, > 430 nm from mark_poly) -> CONTESTED_PAD!
    let cut_bh = s("contact", -290, 1020, -70, 1240, "b");
    let line_bh = s("poly", -1000, 950, 0, 1310, "b");
    let band_hi = s("mark_hi", -1500, 675, 1500, 2200, "");
    let cuts_h = [own(cut_a.clone()), own(cut_bh.clone())];
    let obs_h = ordered(vec![
        own(band.clone()),
        own(band_hi),
        own(line_a.clone()),
        own(line_bh.clone()),
        own(cut_a.clone()),
        own(cut_bh.clone()),
    ]);
    let found_overlap = end_pads(
        &marked_tech,
        &marked_tech,
        &test_room,
        &cuts_h,
        &obs_h,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("overlapping markers end_pads");
    assert!(
        found_overlap
            .iter()
            .all(|o| o.pad.is_none() && o.why == CONTESTED_PAD),
        "pads under different/overlapping markers must use larger view (500 nm): {found_overlap:?}"
    );

    // 5. Same-net poly pads under mark_poly (430 nm) whose grown pads leave a
    //    380 nm gap (above base 240 nm, below marked 430 nm) bridged by a
    //    same-net poly trace on the left -> Judge::notched detects the marked
    //    notch and closes it with a fill strip!
    let cut_a2 = s("contact", -290, 950, -70, 1170, "a");
    let line_a2 = s("poly", -1000, 880, 0, 1240, "a");
    let bridge = s("poly", -1420, 0, -1000, 1240, "a");
    let cuts_same = [own(cut_a.clone()), own(cut_a2.clone())];
    let obs_same = ordered(vec![
        own(s("mark_poly", -1800, -500, 1500, 2200, "")),
        own(line_a.clone()),
        own(line_a2.clone()),
        own(bridge.clone()),
        own(cut_a.clone()),
        own(cut_a2.clone()),
    ]);
    let found_same = end_pads(
        &marked_tech,
        &marked_tech,
        &test_room,
        &cuts_same,
        &obs_same,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("same-net marked end_pads");
    let horiz_same: Vec<&EndPad> = found_same
        .iter()
        .filter(|o| !vertical(&o.line.shape))
        .collect();
    assert_eq!(horiz_same.len(), 2);
    assert!(
        horiz_same
            .iter()
            .all(|o| o.pad.is_some() && !o.fills.is_empty()),
        "same-net poly pads 380 nm apart under mark_poly (430 nm) must detect & fill the marked notch: {found_same:?}"
    );
    // Control: without mark_poly, 380 nm >= base 240 nm is NOT a notch -> no fill!
    let obs_same_base = ordered(vec![
        own(line_a),
        own(line_a2),
        own(bridge),
        own(cut_a),
        own(cut_a2),
    ]);
    let found_same_base = end_pads(
        &marked_tech,
        &marked_tech,
        &test_room,
        &cuts_same,
        &obs_same_base,
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("same-net unmarked end_pads");
    assert!(
        found_same_base
            .iter()
            .all(|o| o.pad.is_some() && o.fills.is_empty()),
        "without marker, 380 nm gap is not a notch so no fill is added: {found_same_base:?}"
    );
}

#[test]
fn disjoint_bands_on_same_marker_block_g13_pad_approaching_neighboring_band() {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{GdsLayer, Layer, MarkerSpace, MosClassLayout, MosMarker};

    let gf_base = gf();
    let mut pdk = gf_base.pdk().clone();
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(Layer {
        name: "mark_out".into(),
        gds: MessageField::some(GdsLayer {
            layer: 212,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 500,
        min_space_nm: 500,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_out".into(),
        diffusion_enclosure_nm: 100,
        poly_enclosure_nm: 100,
        outside: ["diff", "poly", "nwell"]
            .into_iter()
            .map(|l| MarkerSpace {
                layer: l.into(),
                space_nm: 500,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".into(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".into(),
            markers: vec!["mark_out".into()],
            ..Default::default()
        },
    ];
    let tech = Tech::new(pdk).expect("valid mark_out tech");

    // Line A y=[0, 360] sits inside Band 1 y=[-500, 550]; its grown pad reaches
    // y1=430 (enclosed by 120 >= 100 in Band 1), while disjoint Band 2 starts at
    // y0=880 (450 nm away < 500 nm outside space) -> pad must be blocked.
    let cut_a = s("contact", -290, 70, -70, 290, "a");
    let line_a = s("poly", -1000, 0, 0, 360, "a");
    let band1 = s("mark_out", -1500, -500, 1500, 550, "");
    let band2_close = s("mark_out", -1500, 880, 1500, 2000, "");
    let band2_clear = s("mark_out", -1500, 930, 1500, 2000, "");
    let test_room = room(Rect::new(-2500, -1500, 2500, 2500));
    let images = HashMap::new();

    let blocked = end_pads(
        &tech,
        &tech,
        &test_room,
        &[own(cut_a.clone())],
        &ordered(vec![
            own(band1.clone()),
            own(band2_close),
            own(line_a.clone()),
            own(cut_a.clone()),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("blocked by disjoint band");
    assert!(
        blocked.iter().all(|o| o.pad.is_none()),
        "pad growing within outside_space of disjoint second band must be blocked: {blocked:?}"
    );

    let clear = end_pads(
        &tech,
        &tech,
        &test_room,
        &[own(cut_a.clone())],
        &ordered(vec![own(band1), own(band2_clear), own(line_a), own(cut_a)]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("clear of disjoint band");
    assert!(
        clear.iter().any(|o| o.pad.is_some()),
        "pad standing 500 nm from disjoint second band must be drawn: {clear:?}"
    );
}

#[test]
fn lowering_marker_keeps_larger_base_space_for_core_pairs_notches_and_poly_diff() {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{
        GdsLayer, Layer, MarkerLayer, MarkerSpace, MosClassLayout, MosMarker, Rule,
    };

    let gf_base = gf();
    let mut pdk = gf_base.pdk().clone();
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(Layer {
        name: "mark_low".into(),
        gds: MessageField::some(GdsLayer {
            layer: 213,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 400,
        min_space_nm: 400,
        ..Default::default()
    });
    // Synthetic marker lowering poly min_space (120 < base 240) and poly-to-diff
    // space (40 < base 100).
    layout.mos_markers.push(MosMarker {
        layer: "mark_low".into(),
        diffusion_enclosure_nm: 50,
        poly_enclosure_nm: 50,
        layers: vec![MarkerLayer {
            name: "poly".into(),
            min_space_nm: 120,
            ..Default::default()
        }],
        rules: vec![Rule {
            layer: "poly".into(),
            other: "diff".into(),
            space_nm: Some(40),
            ..Default::default()
        }],
        outside: ["diff", "poly", "nwell"]
            .into_iter()
            .map(|l| MarkerSpace {
                layer: l.into(),
                space_nm: 50,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    });
    layout.mos_classes = vec![
        MosClassLayout {
            device_class: "core".into(),
            markers: vec![],
            ..Default::default()
        },
        MosClassLayout {
            device_class: "thick_oxide".into(),
            markers: vec!["mark_low".into()],
            ..Default::default()
        },
    ];
    let tech = Tech::new(pdk).expect("valid mark_low tech");

    let mut test_room = room(Rect::new(-2500, -1500, 2500, 2500));
    test_room.allow_min_space = vec![statements::Relaxation {
        kind: statements::Relaxed::AllowMinSpace,
        nets: vec![],
        layers: vec!["poly".into()],
        at: vec![],
        why: "test".into(),
    }];
    let images = HashMap::new();

    // 1. Simultaneous pair check: core pad A (y1=430, base 240) vs mark_low pad B
    //    (y0=610, marked 120). Gap = 180 nm (120 < 180 < 240) -> larger base figure
    //    (240 nm) governs, so both are CONTESTED_PAD.
    let cut_a = s("contact", -290, 70, -70, 290, "a");
    let line_a = s("poly", -1000, 0, 0, 360, "a");
    let cut_b = s("contact", -290, 750, -70, 970, "b");
    let line_b = s("poly", -1000, 680, 0, 1040, "b");
    let band_b_only = s("mark_low", -1500, 550, 1500, 1500, "");
    let band_both = s("mark_low", -1500, -500, 1500, 1500, "");
    let cuts = [own(cut_a.clone()), own(cut_b.clone())];

    let mixed_pair = end_pads(
        &tech,
        &tech,
        &test_room,
        &cuts,
        &ordered(vec![
            own(band_b_only.clone()),
            own(line_a.clone()),
            own(line_b.clone()),
            own(cut_a.clone()),
            own(cut_b.clone()),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("mixed core + mark_low pair");
    assert!(
        mixed_pair
            .iter()
            .all(|o| o.pad.is_none() && o.why == CONTESTED_PAD),
        "core + mark_low pair at 180 nm must use larger base 240 nm: {mixed_pair:?}"
    );
    // Control: when both pads sit inside mark_low (max(120, 120) = 120 <= 180), both draw.
    let both_low = end_pads(
        &tech,
        &tech,
        &test_room,
        &cuts,
        &ordered(vec![
            own(band_both.clone()),
            own(line_a.clone()),
            own(line_b.clone()),
            own(cut_a.clone()),
            own(cut_b.clone()),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("both mark_low pair");
    assert!(
        both_low.iter().all(|o| o.pad.is_some()),
        "both pads under mark_low (120 <= 180) must both draw: {both_low:?}"
    );

    // 2. Same-net notch check: core pad A (y1=430) and mark_low pad A2 (y0=610)
    //    leave a 180 nm gap (< base 240, > mark_low 120) -> must be detected as a
    //    notch (never drawn silently unfilled), whereas both inside mark_low draw unfilled.
    let cut_a2 = s("contact", -290, 750, -70, 970, "a");
    let line_a2 = s("poly", -1000, 680, 0, 1040, "a");
    let bridge = s("poly", -1400, 0, -1000, 1040, "a");
    let band_a2_pad = s("mark_low", -450, 550, 500, 1500, "");
    let cuts_same = [own(cut_a.clone()), own(cut_a2.clone())];

    let mixed_notch = end_pads(
        &tech,
        &tech,
        &test_room,
        &cuts_same,
        &ordered(vec![
            own(band_a2_pad),
            own(line_a.clone()),
            own(line_a2.clone()),
            own(bridge.clone()),
            own(cut_a.clone()),
            own(cut_a2.clone()),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("mixed same-net notch");
    let horiz_mixed: Vec<&EndPad> = mixed_notch
        .iter()
        .filter(|o| !vertical(&o.line.shape))
        .collect();
    assert!(
        horiz_mixed
            .iter()
            .all(|o| o.pad.is_none() && o.why.starts_with(NOTCH)),
        "core + mark_low same-net pads 180 nm apart must catch base 240 nm notch: {mixed_notch:?}"
    );
    let both_low_notch = end_pads(
        &tech,
        &tech,
        &test_room,
        &cuts_same,
        &ordered(vec![
            own(s("mark_low", -1800, -500, 1500, 1500, "")),
            own(line_a),
            own(line_a2),
            own(bridge),
            own(cut_a),
            own(cut_a2),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("both mark_low same-net");
    assert!(
        both_low_notch
            .iter()
            .filter(|o| !vertical(&o.line.shape))
            .all(|o| o.pad.is_some() && o.fills.is_empty()),
        "both same-net pads under mark_low (120 <= 180) must draw without notch fill: {both_low_notch:?}"
    );

    // 3. Poly-to-diff search radius: pad B inside mark_low (poly-diff 40 < base drawn)
    //    must still see an unmarked diff obstacle 70 nm below its grown pad (y0=610
    //    vs diff y1=540) and be blocked by POLY_TO_COMP; at base drawn space it draws.
    let base_poly_diff = tech
        .drawn_space("poly", Some("diff"), test_room.least)
        .expect("base poly-diff drawn space");
    assert!(base_poly_diff > 70);
    let diff_close = s("diff", -500, 300, 100, 540, "d");
    let diff_clear = s("diff", -500, 300, 100, 610 - base_poly_diff, "d");
    let blocked_diff = end_pads(
        &tech,
        &tech,
        &test_room,
        &[own(cut_b.clone())],
        &ordered(vec![
            own(band_b_only.clone()),
            own(line_b.clone()),
            own(cut_b.clone()),
            own(diff_close),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("blocked by unmarked diff");
    assert_eq!(blocked_diff.len(), 1);
    assert!(
        blocked_diff[0].pad.is_none() && blocked_diff[0].why == relaxed_fill::POLY_TO_COMP,
        "mark_low poly pad must still see unmarked diff within base 100 nm: {blocked_diff:?}"
    );
    let clear_diff = end_pads(
        &tech,
        &tech,
        &test_room,
        &[own(cut_b.clone())],
        &ordered(vec![
            own(band_b_only),
            own(line_b),
            own(cut_b),
            own(diff_clear),
        ]),
        &options(&images, &[]),
        &mut Read(Reading::EndPads),
    )
    .expect("clear of unmarked diff");
    assert_eq!(clear_diff.len(), 1);
    assert!(
        clear_diff[0].pad.is_some(),
        "mark_low poly pad 100 nm from unmarked diff must draw: {clear_diff:?}"
    );
}

struct GivenCut(Vec<(Rect, Kept, Kept)>);

impl Candidates<Infallible> for GivenCut {
    fn read(
        &mut self,
        _tech: &Tech,
        _cut: usize,
        at: &Scoped,
        _shapes: &NetShapes,
    ) -> Result<Vec<(Scoped, Scoped)>, Stop<Infallible>> {
        Ok((self.0.iter())
            .filter(|(cut, _, _)| *cut == at.shape.rect)
            .map(|(_, line, pad)| (own(line.clone()), own(pad.clone())))
            .collect())
    }
}

#[test]
fn wide_plate_corner_pad_keeps_wide_metal_space_and_leaves_no_enclosure_finding() {
    // Reproduces the 34.5 um gf180mcuD MIM capacitor corner-pad case:
    // top's wide m5 plate sits 625 nm from bot's widened m5 strip. The left
    // corner capm_via's relaxed enclosure pad protrudes 30 nm left to 595 nm
    // (< 600 nm MT.2b) and is withheld with WIDE_STUB_SPACE, while the right
    // corner pad has room and draws; `enclosure_findings` sees no room for
    // the withheld corner and reports zero findings.
    let gf = gf();
    let plate = s("m5", -16_910, 31_490, 16_910, 65_210, "top");
    let bot = s("m5", -18_000, 31_000, -17_535, 65_700, "bot");
    let left_cut = s("capm_via", -16_850, 31_500, -16_590, 31_760, "top");
    let right_cut = s("capm_via", 16_590, 31_500, 16_850, 31_760, "top");
    let left_pad = s("m5", -16_940, 31_435, -16_500, 31_880, "top");
    let right_pad = s("m5", 16_500, 31_435, 16_940, 31_880, "top");
    let shapes = [
        plate.clone(),
        bot.clone(),
        left_cut.clone(),
        right_cut.clone(),
    ];
    let mut test_room = room(r(-25_000, 25_000, 25_000, 75_000));
    test_room.wide_metal = vec![plate.clone(), bot.clone()].into();
    let obstacles: Vec<Scoped> = shapes.iter().cloned().map(own).collect();
    let cuts: Vec<Scoped> = [left_cut.clone(), right_cut.clone()]
        .into_iter()
        .map(own)
        .collect();
    let mut given = GivenCut(vec![
        (left_cut.rect, plate.clone(), left_pad.clone()),
        (right_cut.rect, plate.clone(), right_pad.clone()),
    ]);
    let images = HashMap::new();
    let found = end_pads(
        &gf,
        &gf,
        &test_room,
        &cuts,
        &obstacles,
        &options(&images, &[]),
        &mut given,
    )
    .expect("end_pads");
    assert_eq!(found.len(), 2);
    assert!(found[0].pad.is_none());
    assert_eq!(found[0].why, relaxed_room::WIDE_STUB_SPACE);
    assert_eq!(
        found[1].pad.as_ref().map(|p| p.shape.rect),
        Some(right_pad.rect)
    );

    // Finished geometry has no unexplained or false `enclosure_findings`.
    let mut finished = obstacles.clone();
    finished.push(Scoped::made(right_pad));
    let mut finished_room = test_room.clone();
    finished_room.wide_metal = finished
        .iter()
        .filter(|s| s.shape.layer == "m5")
        .map(|s| s.shape.clone())
        .collect::<Vec<_>>()
        .into();
    let outcomes: Vec<(Kept, String, String)> = found
        .iter()
        .map(|o| {
            (
                cuts[o.cut].shape.clone(),
                o.line.shape.layer.clone(),
                o.why.clone(),
            )
        })
        .collect();
    let findings = enclosure_findings(
        &gf,
        &gf,
        &finished_room,
        &cuts,
        &finished,
        &outcomes,
        &[],
        &mut GivenCut(vec![(left_cut.rect, plate, left_pad)]),
    )
    .expect("enclosure_findings");
    assert!(findings.is_empty(), "{findings:?}");
}

#[test]
fn contested_and_mirrored_pads_keep_wide_metal_space_together() {
    // Two pads proposed in the same round: `top`'s pad attaches to `top`'s wide
    // m5 plate and protrudes 30 nm left; `bot`'s pad protrudes 30 nm right.
    // Each keeps >= 600 nm alone (610 nm), together 580 nm < 600 nm -> both go
    // without as CONTESTED_PAD.
    let gf = gf();
    let plate = s("m5", 0, 0, 12_000, 12_000, "top");
    let bot_line = s("m5", -1_080, 5_000, -640, 6_000, "bot");
    let top_cut = s("capm_via", 60, 5_370, 320, 5_630, "top");
    let bot_cut = s("via4", -990, 5_370, -730, 5_630, "bot");
    let top_pad = s("m5", -30, 5_280, 410, 5_720, "top");
    let bot_pad = s("m5", -1_080, 5_280, -610, 5_720, "bot");
    let shapes = [
        plate.clone(),
        bot_line.clone(),
        top_cut.clone(),
        bot_cut.clone(),
    ];
    let mut test_room = room(r(-5_000, -5_000, 15_000, 15_000));
    test_room.wide_metal = vec![plate.clone(), bot_line.clone()].into();
    let obstacles: Vec<Scoped> = shapes.iter().cloned().map(own).collect();
    let images = HashMap::new();
    let mk_given = || {
        GivenCut(vec![
            (top_cut.rect, plate.clone(), top_pad.clone()),
            (bot_cut.rect, bot_line.clone(), bot_pad.clone()),
        ])
    };
    // Each alone draws (610 nm >= 600 nm).
    for cut in [&top_cut, &bot_cut] {
        let one = end_pads(
            &gf,
            &gf,
            &test_room,
            &[own(cut.clone())],
            &obstacles,
            &options(&images, &[]),
            &mut mk_given(),
        )
        .expect("single");
        assert!(one[0].pad.is_some(), "alone should draw: {one:?}");
    }
    // Together they stand 580 nm apart (< 600 nm) -> contested.
    let both = end_pads(
        &gf,
        &gf,
        &test_room,
        &[own(top_cut.clone()), own(bot_cut.clone())],
        &obstacles,
        &options(&images, &[]),
        &mut mk_given(),
    )
    .expect("both");
    assert_eq!(
        both.iter()
            .map(|o| (o.pad.is_some(), o.why.as_str()))
            .collect::<Vec<_>>(),
        [(false, CONTESTED_PAD), (false, CONTESTED_PAD)]
    );

    // Mirrored pair of pads on one net (self-mirrored about x = -320): one
    // touches a wide m5 plate on the right, its mirror sits on a disconnected
    // piece of the same net on the left. Each alone keeps 610 nm; together as
    // one mirror group they stand 580 nm apart -> withdrawn together by
    // `withdrawn_notches` (`wide_stub_breaks`) naming `WIDE_STUB_SPACE`.
    let m_plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let m_left = s("m5", -1_080, 5_000, -640, 6_000, "p");
    let c_right = s("capm_via", 60, 5_370, 320, 5_630, "p");
    let c_left = s("capm_via", -960, 5_370, -700, 5_630, "p");
    let p_right = s("m5", -30, 5_280, 410, 5_720, "p");
    let p_left = s("m5", -1_050, 5_280, -610, 5_720, "p");
    let m_shapes = [
        m_plate.clone(),
        m_left.clone(),
        c_right.clone(),
        c_left.clone(),
    ];
    // Mirror center x = -320 -> bbox x0 + x1 = -640.
    let mut m_room = room(r(-13_000, -5_000, 12_360, 15_000));
    m_room.wide_metal = vec![m_plate.clone(), m_left.clone()].into();
    let m_obstacles: Vec<Scoped> = m_shapes.iter().cloned().map(own).collect();
    let m_images: HashMap<String, String> = [("p".to_string(), "p".to_string())].into();
    let mut m_given = GivenCut(vec![
        (c_right.rect, m_plate, p_right),
        (c_left.rect, m_left, p_left),
    ]);
    let mirrored = end_pads(
        &gf,
        &gf,
        &m_room,
        &[own(c_right), own(c_left)],
        &m_obstacles,
        &options(&m_images, &[]),
        &mut m_given,
    )
    .expect("mirrored");
    assert_eq!(
        mirrored
            .iter()
            .map(|o| (o.pad.is_some(), o.why.as_str()))
            .collect::<Vec<_>>(),
        [
            (false, relaxed_room::WIDE_STUB_SPACE),
            (false, relaxed_room::WIDE_STUB_SPACE),
        ]
    );
}

#[test]
fn contested_pads_preserve_earlier_round_bridge_connectivity_under_reflection() {
    // Two wide m5 pieces on the same net stand 640 nm apart. In round 1, an
    // earlier pad bridges them; round 2 discovers two pads on the opposing
    // edges that protrude 30 nm toward each other (580 nm apart: >= 440 nm
    // normal space, < 600 nm wide-metal space). Because the round-1 bridge
    // already joined the two wide pieces, `contested_pads` accepts both in
    // both original and reflected orientations; without the bridge, both are
    // withheld as `CONTESTED_PAD` in both orientations.
    let gf = gf();
    let keep = |layer: &str, rect: Rect, net: &str| Kept {
        layer: layer.into(),
        rect,
        net: net.into(),
        relaxed_strip: false,
    };
    for reflect in [false, true] {
        let tx = |rect: Rect| {
            if reflect {
                r(-rect.x1, rect.y0, -rect.x0, rect.y1)
            } else {
                rect
            }
        };
        let p1 = keep("m5", tx(r(0, 0, 12_000, 12_000)), "p");
        let p2 = keep("m5", tx(r(12_640, 0, 24_640, 12_000)), "p");
        let bridge_cut = keep("capm_via", tx(r(11_680, 570, 11_940, 830)), "p");
        let bridge_pad = keep("m5", tx(r(11_800, 200, 12_840, 1_200)), "p");
        let cut1 = keep("capm_via", tx(r(11_680, 5_370, 11_940, 5_630)), "p");
        let cut2 = keep("capm_via", tx(r(12_700, 5_370, 12_960, 5_630)), "p");
        let pad1 = keep("m5", tx(r(11_590, 5_280, 12_030, 5_720)), "p");
        let pad2 = keep("m5", tx(r(12_610, 5_280, 13_050, 5_720)), "p");
        let mut test_room = room(r(-30_000, -5_000, 30_000, 20_000));
        test_room.wide_metal = vec![p1.clone(), p2.clone()].into();
        let images = HashMap::new();

        // Bridged in round 1: round-2 pair draws cleanly in both orientations.
        let obstacles: Vec<Scoped> = [
            p1.clone(),
            p2.clone(),
            bridge_cut.clone(),
            cut1.clone(),
            cut2.clone(),
        ]
        .into_iter()
        .map(own)
        .collect();
        let mut cuts = vec![own(bridge_cut.clone())];
        let mut given = GivenCut(vec![
            (bridge_cut.rect, p1.clone(), bridge_pad.clone()),
            (cut1.rect, p1.clone(), pad1.clone()),
            (cut2.rect, p2.clone(), pad2.clone()),
        ]);
        let mut discovered = false;
        let mut discover = |added: &Kept| -> Vec<Scoped> {
            if !discovered && added.rect == bridge_pad.rect {
                discovered = true;
                vec![own(cut1.clone()), own(cut2.clone())]
            } else {
                Vec::new()
            }
        };
        let bridged = end_pads_discovering(
            &gf,
            &gf,
            &test_room,
            &mut cuts,
            &obstacles,
            &options(&images, &[]),
            &mut given,
            &mut discover,
        )
        .expect("bridged");
        assert_eq!(bridged.len(), 3, "reflect={reflect}: {bridged:?}");
        assert!(
            bridged.iter().all(|o| o.pad.is_some() && o.why.is_empty()),
            "bridged pair must draw (reflect={reflect}): {bridged:?}"
        );

        // Unbridged: the same pair is withheld as `CONTESTED_PAD` in both orientations.
        let unbridged_obstacles: Vec<Scoped> = [p1.clone(), p2.clone(), cut1.clone(), cut2.clone()]
            .into_iter()
            .map(own)
            .collect();
        let mut unbridged_given = GivenCut(vec![(cut1.rect, p1, pad1), (cut2.rect, p2, pad2)]);
        let unbridged = end_pads(
            &gf,
            &gf,
            &test_room,
            &[own(cut1), own(cut2)],
            &unbridged_obstacles,
            &options(&images, &[]),
            &mut unbridged_given,
        )
        .expect("unbridged");
        assert_eq!(
            unbridged
                .iter()
                .map(|o| (o.pad.is_some(), o.why.as_str()))
                .collect::<Vec<_>>(),
            [(false, CONTESTED_PAD), (false, CONTESTED_PAD)],
            "unbridged reflect={reflect}"
        );
    }
}

fn sky() -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var("SKY130A").expect("the descriptor's rlocation path");
    let file = runfiles
        .rlocation(&path)
        .unwrap_or_else(|| panic!("{path} is not in the runfiles"));
    let pdk = Pdk::decode_from_slice(&std::fs::read(file).expect("the descriptor's bytes"))
        .expect("the descriptor decodes");
    Tech::new(pdk).expect("it has layout rules")
}

#[test]
fn nonrectangular_checked_site_blocks_overhanging_pads_and_notch_fills_both_pdks() {
    for (name, tech) in [("gf180mcuD", gf()), ("sky130A", sky())] {
        let grid = tech.grid();
        let snap = |v: i64| ((v + grid - 1) / grid) * grid;
        let cut_spec = tech
            .pdk()
            .layout
            .cuts
            .iter()
            .find(|c| c.name == "via2")
            .expect("via2");
        let size = cut_spec.size_nm;
        let enc = tech.enclosure("m2", "via2").expect("m2 via2 enclosure");
        let width = tech.width("m2").expect("m2 width");
        let arm = snap((size + 2 * enc.sides).max(width));

        // L-shaped checked site on m2:
        //   horizontal bottom arm: [0, 2000] × [0, arm + 200]
        //   vertical left arm:     [0, arm + 200] × [0, 2000]
        // Empty corner inside bounding box: (arm + 200, 2000] × (arm + 200, 2000].
        // Drawn wire `line` occupies [0, 2000] × [0, arm], leaving 200 nm of
        // uncovered site metal above it inside the horizontal arm.
        let site_arm = snap(arm + 200);
        let l_region = physical_interface::Region::from_rects([
            r(0, 0, 2000, site_arm),
            r(0, 0, site_arm, 2000),
        ])
        .expect("valid L-shape");
        let l_room = Room {
            checked_sites: vec![relaxed_room::CheckedSite {
                layer: "m2".into(),
                net: "a".into(),
                region: l_region.clone(),
            }],
            ..room(r(-4000, -4000, 6000, 6000))
        };

        // 1. Cut in the horizontal arm whose candidate pad extends upward past
        //    `site_arm` into the empty corner MUST be blocked by `CHECKED_SITE`,
        //    and `enclosure_findings` must report zero unexplained findings.
        let cx = snap(site_arm + 400);
        let cy = snap((arm - size) / 2);
        let cut = s("via2", cx, cy, cx + size, cy + size, "a");
        let line = s("m2", 0, 0, 2000, arm, "a");
        let overhanging_pad = s(
            "m2",
            cx - enc.sides,
            cy - enc.sides,
            cx + size + enc.sides,
            site_arm + 60,
            "a",
        );
        assert!(l_region.contains_rect(&cut.rect));
        assert!(
            !l_region.contains_rect(&overhanging_pad.rect),
            "{name}: overhanging pad must exit L-shape"
        );
        let obstacles = vec![
            own(line.clone()),
            own(s("m2", 0, 0, arm, 2000, "a")),
            own(cut.clone()),
        ];
        let mut given = GivenCut(vec![(cut.rect, line.clone(), overhanging_pad.clone())]);
        let images = HashMap::new();
        let outcomes = end_pads(
            &tech,
            &tech,
            &l_room,
            &[own(cut.clone())],
            &obstacles,
            &options(&images, &[]),
            &mut given,
        )
        .expect("blocked by checked site");
        assert_eq!(outcomes.len(), 1, "{name}: {outcomes:?}");
        assert!(outcomes[0].pad.is_none(), "{name}: pad must be withheld");
        assert_eq!(outcomes[0].why, CHECKED_SITE, "{name}");

        // `enclosure_findings` independently skips the pad because it exits the
        // exact checked site region.
        let mut findings_given = GivenCut(vec![(cut.rect, line.clone(), overhanging_pad)]);
        let findings = enclosure_findings(
            &tech,
            &tech,
            &l_room,
            &[own(cut.clone())],
            &obstacles,
            &[(cut.clone(), "m2".into(), CHECKED_SITE.into())],
            &[],
            &mut findings_given,
        )
        .expect("enclosure findings");
        assert!(
            findings.is_empty(),
            "{name}: blocked overhanging pad must not emit unexplained finding: {findings:?}"
        );

        // 2. Candidate pad extending upward within `[0, site_arm]` stays strictly
        //    inside the exact L-shape (and extends beyond `line` so it isn't
        //    already covered) and IS drawn.
        let in_arm_pad = s(
            "m2",
            cx - enc.sides,
            0,
            cx + size + enc.sides,
            arm + 80,
            "a",
        );
        assert!(l_region.contains_rect(&in_arm_pad.rect));
        let mut ok_given = GivenCut(vec![(cut.rect, line.clone(), in_arm_pad.clone())]);
        let ok_outcomes = end_pads(
            &tech,
            &tech,
            &l_room,
            &[own(cut.clone())],
            &obstacles,
            &options(&images, &[]),
            &mut ok_given,
        )
        .expect("in-arm pad");
        assert_eq!(ok_outcomes.len(), 1, "{name}");
        assert_eq!(
            ok_outcomes[0].pad.as_ref().map(|p| p.shape.rect),
            Some(in_arm_pad.rect),
            "{name}: pad inside exact L-shape must be drawn"
        );

        // 3. `checked_site_blocks` directly blocks any notch fill overhanging the
        //    empty corner of the L-shape while allowing fills strictly inside it.
        let bad_fill = s(
            "m2",
            site_arm,
            site_arm,
            site_arm + 200,
            site_arm + 200,
            "a",
        );
        let good_fill = s("m2", 0, 0, site_arm, site_arm, "a");
        assert!(checked_site_blocks(&l_room, &cut, &bad_fill), "{name}");
        assert!(!checked_site_blocks(&l_room, &cut, &good_fill), "{name}");
    }
}
