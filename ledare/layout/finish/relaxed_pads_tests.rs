// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The rounds' outcomes, their finishing and the enclosures' findings on
//! gf180mcuD's rules, each the old relaxed_rules.py's on the same shapes
//! before its port; relaxed_rules_test.py tests the rounds through `_core`.
//! The finishing's cases are relaxed_rules_test.py's tests of
//! `_withdrawn_notches`, whose helper is the crate's alone now.

use std::convert::Infallible;

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
use relaxed_fill::{Drawn, Reading};
use relaxed_room::Bases;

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
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        least_spaces: vec![],
        deck_plates: vec![],
        plate_metal: vec![],
    }
}

/// The crate `relaxed_fill`'s reading of the landings at a cut, with no
/// drawings, as relaxed_rules.py's own readings (`Landings`).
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

/// relaxed_rules_test.py's `test_a_pad_that_a_withdrawn_pad_covered_goes_
/// without_too`: two via1 cuts of a's along an m1 line, the lower beside
/// a's relaxed enclosure of the contact below, and y's metal down to its
/// right. The first reading pads both; the second reads the lower cut on
/// the wider line, whose pad y's metal leaves no room for, and the upper,
/// whose wider pad faces the enclosure across a gap that nothing fills
/// without the lower's: both go without, as the old Python said. Without
/// y's metal, both are drawn.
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
            (0, None, "metal or cut spacing, or abutment"),
            (1, None, UNCOVERED_NOTCH)
        ]
    );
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

/// relaxed_rules_test.py's `_padded`: a via1 cut at (x, y) on the end of an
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
/// (!1203's review).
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
/// against an N-net member quadratic (!1203's review); and the pairs of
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
/// lookups, where every pad visited looked them all up again, N² (!1203's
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
                (
                    Scoped {
                        shape: kept(line),
                        scope,
                        source: 0,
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
/// net's 1,500 at each (!1203's re-check), and at least its own; and the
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
/// other, 2,000,000 (!1211's review); the enclosures build none.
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
/// it with every coincident one, 250,501 in all (!1211's re-check); and the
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
/// asked a pad (!1211's re-check).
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
/// each (!1207), in the rounds, their finishing and the enclosures' check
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
/// (relaxed_rules.py's `_mirror_groups`).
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
/// another drawing drew (relaxed_rules.py's `covers`).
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

/// relaxed_rules_test.py's `test_a_cut_without_room_records_why`'s check: a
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
    let finding = |statement: &'static str, why: &str| Finding {
        line: target.clone(),
        target: 70,
        drawn: 1870,
        statement,
        why: why.into(),
    };
    assert_eq!(
        found(&[], &stated),
        [finding(STATED_ENCLOSURES, "measured coupling")]
    );
    let outcome = (cut.clone(), "m2".to_string(), "a reason".to_string());
    assert_eq!(found(&[outcome], &[]), [finding(OUTCOME, "a reason")]);
    assert_eq!(found(&[], &[]), [finding("", "")]);
}

// relaxed_rules_test.py's `GrownPlateTest`'s cases of the end pads, ported
// (E-1a): pads at cuts beside a gf180mcuD MIM unit, 5 um square, its bottom
// plate of net bot enclosing its top plate by 0.6 um, which must keep
// MIMTM.1's 1.2 um from the plate as its decks grow it, by the crate's
// `end_pads`, each cut's landing the case's own, as its `read` gave it.

/// The case's landings, by their cut's rectangle: each a line and its pad
/// (relaxed_rules_test.py's `pads`, which its `read` gave of a via4).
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
/// their decks grow, as relaxed_rules.py's `capacitor_spacing` and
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
    let plate_metal = (shapes.iter())
        .filter(|k| {
            reaches
                .iter()
                .any(|(l, w)| k.layer == *l && k.rect.overlaps(w))
        })
        .cloned()
        .collect();
    let mut room = room(bbox);
    room.capacitor_bases = bases;
    room.deck_plates = plates;
    room.plate_metal = plate_metal;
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
