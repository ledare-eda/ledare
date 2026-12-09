// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The end caps' outcomes and the findings on gf180mcuD's rules, each the
//! old relaxed_rules.py's on the same shapes before its port, as
//! the old relaxed_rules_test.py's `EndCapTest` and `SpaceTest` hold them;
//! The old relaxed_rules_test.py tested them through `_core`.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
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

const BOX: Rect = Rect {
    x0: -3000,
    y0: -3000,
    x1: 3000,
    y1: 3000,
};

fn room(least_spaces: Vec<Relaxation>) -> Room {
    Room {
        bbox: BOX,
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        least_spaces,
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: Default::default(),
    }
}

/// The old relaxed_rules_test.py's `_gate`: a gate of `net` at x across a channel
/// from y = 0 to 1000, its poly the least end cap, 220 nm, past it at each
/// end, and a head of its net on its top end, which leaves its bottom end
/// free.
fn gate(net: &str, x: i64) -> Vec<Kept> {
    vec![
        s("poly", x - 140, -220, x + 140, 1220, net),
        s("diff", x - 140, 0, x + 140, 1000, ""),
        s("diff", x - 580, 0, x - 140, 1000, "s"),
        s("diff", x + 140, 0, x + 580, 1000, "d"),
        s("nplus", x - 800, -400, x + 800, 1400, ""),
        s("poly", x - 180, 1220, x + 180, 1600, net),
    ]
}

/// The caps of `shapes`' gates, the old relaxed_rules_test.py's `_caps`: each its
/// gate's net, its end, its strip and why.
fn caps(
    shapes: &[Kept],
    images: &[(&str, &str)],
    matched: &[Vec<Rect>],
) -> Vec<(String, &'static str, Option<Rect>, String)> {
    let gf = gf();
    let gates: Vec<Kept> = shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.rect.spans().1 > 1000)
        .cloned()
        .collect();
    let images: HashMap<String, String> = images
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    end_caps(
        &gf,
        &gf,
        &room(vec![]),
        &gates,
        shapes,
        &images,
        matched,
        &[],
    )
    .expect("an answer")
    .into_iter()
    .map(|cap| {
        (
            gates[cap.gate].net.clone(),
            cap.end,
            cap.strip.map(|strip| strip.rect),
            cap.why,
        )
    })
    .collect()
}

fn with(shapes: &[Kept], more: &[Kept]) -> Vec<Kept> {
    shapes.iter().chain(more).cloned().collect()
}

#[test]
fn a_poly_crosses_its_channel_by_the_channel() {
    // A gate along y over one channel, and one along x.
    assert_eq!(
        crossing(&r(-140, -220, 140, 1220), &[r(-140, 0, 140, 1000)]),
        Some((true, 0, 1000))
    );
    assert_eq!(
        crossing(&r(-220, -140, 1220, 140), &[r(0, -140, 1000, 140)]),
        Some((false, 0, 1000))
    );
    // Two spans of diffusion, apart, cross it twice; none, not at all.
    assert_eq!(
        crossing(
            &r(-140, -220, 140, 2220),
            &[r(-140, 0, 140, 1000), r(-140, 1200, 140, 2000)]
        ),
        None
    );
    assert_eq!(crossing(&r(-140, -220, 140, 1220), &[]), None);
}

/// PL.4's 220 nm, 10 % more rounded up to the grid, is 245 nm: the bottom
/// end takes 25 nm of poly; the top end, which the head meets, takes none
/// (`EndCapTest.test_a_free_end_is_lengthened_and_the_head_end_is_not`).
#[test]
fn a_free_end_is_lengthened_and_the_head_end_is_not() {
    assert_eq!(gf().relaxed_end_cap(), Ok(Some(245)));
    assert_eq!(
        caps(&gate("a", 0), &[], &[]),
        [(
            "a".into(),
            "low",
            Some(r(-140, -245, 140, -220)),
            String::new()
        )]
    );
}

/// Other poly 240 nm below the end leaves no room for 25 nm more; 265 nm
/// below, it does; the other implant over the strip leaves none
/// (`EndCapTest.test_a_cap_keeps_other_nets_poly_and_the_other_implant`).
#[test]
fn a_cap_keeps_other_nets_poly_and_the_other_implant() {
    let near = s("poly", -140, -740, 140, -460, "z");
    let found = caps(&with(&gate("a", 0), &[near]), &[], &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].2, found[0].3.as_str()),
        (None, "poly or cut spacing, or abutment")
    );
    let apart = s("poly", -140, -765, 140, -485, "z");
    let found = caps(&with(&gate("a", 0), &[apart]), &[], &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].2.is_some());
    let other = s("pplus", -800, -1000, 800, -235, "");
    let found = caps(&with(&gate("a", 0), &[other]), &[], &[]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(
        (found[0].2, found[0].3.as_str()),
        (
            None,
            "the other implant, which may not touch a gate's poly near it"
        )
    );
}

/// Gates of p and q, mirror images: both lengthened, mirrored; poly
/// crowding q's end alone keeps both at the least
/// (`EndCapTest.test_mirrored_gates_alike_or_not_at_all_in_a_mirrored_cell`).
#[test]
fn mirrored_gates_alike_or_not_at_all() {
    let images = [("p", "q"), ("q", "p")];
    let shapes = with(&gate("p", -1500), &gate("q", 1500));
    assert_eq!(
        caps(&shapes, &images, &[]),
        [
            (
                "p".into(),
                "low",
                Some(r(-1640, -245, -1360, -220)),
                String::new()
            ),
            (
                "q".into(),
                "low",
                Some(r(1360, -245, 1640, -220)),
                String::new()
            ),
        ]
    );
    let crowd = s("poly", 1360, -740, 1640, -460, "z");
    let whys: Vec<String> = caps(&with(&shapes, &[crowd]), &images, &[])
        .into_iter()
        .map(|(.., why)| why)
        .collect();
    assert_eq!(
        whys,
        [
            "its mirror image's end cap has no room",
            "poly or cut spacing, or abutment"
        ]
    );
}

/// Gates of a matched group's two members: both lengthened, or, where poly
/// crowds one, neither (`EndCapTest.test_a_matched_groups_caps_all_or_none`).
#[test]
fn a_matched_groups_caps_all_or_none() {
    let shapes = with(&gate("a", -1500), &gate("b", 1500));
    let group = vec![vec![r(-1640, 0, -1360, 1000), r(1360, 0, 1640, 1000)]];
    let whys = |shapes: &[Kept]| -> Vec<(String, String)> {
        caps(shapes, &[], &group)
            .into_iter()
            .map(|(net, _, _, why)| (net, why))
            .collect()
    };
    assert_eq!(
        whys(&shapes),
        [("a".into(), String::new()), ("b".into(), String::new())]
    );
    let crowd = s("poly", 1360, -740, 1640, -460, "z");
    assert_eq!(
        whys(&with(&shapes, &[crowd])),
        [
            (
                "a".into(),
                "its matched group's end caps aren't lengthened alike".into()
            ),
            ("b".into(), "poly or cut spacing, or abutment".into())
        ]
    );
}

/// The caps of a matched group of 200 members, a gate each, 3 um apart:
/// the sweep finds each cap's gate's own channel, in a few steps a box,
/// where every reading of the groups scanned the group's channels for
/// every cap, 200² (commit 3005a3253); and every cap is lengthened, as the
/// group's are all drawn.
#[test]
fn a_matched_groups_channels_are_read_once_a_cap() {
    let gf = gf();
    let n: i64 = 200;
    let x = |i: i64| 3000 * i;
    let shapes: Vec<Kept> = (0..n).flat_map(|i| gate(&format!("m{i}"), x(i))).collect();
    let gates: Vec<Kept> = shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.rect.spans().1 > 1000)
        .cloned()
        .collect();
    let group = vec![
        (0..n)
            .map(|i| r(x(i) - 140, 0, x(i) + 140, 1000))
            .collect::<Vec<_>>(),
    ];
    let room = Room {
        bbox: r(-3000, -3000, x(n) + 3000, 3000),
        ..room(vec![])
    };
    OVERLAPS.with(|overlaps| overlaps.set(0));
    let found = end_caps(
        &gf,
        &gf,
        &room,
        &gates,
        &shapes,
        &HashMap::new(),
        &group,
        &[],
    )
    .expect("an answer");
    let steps = OVERLAPS.with(std::cell::Cell::get);
    assert!(
        n as usize <= steps && steps <= 64 * n as usize,
        "{steps} steps"
    );
    assert_eq!(found.len(), n as usize);
    assert!(found.iter().all(|cap| cap.strip.is_some()));
}

/// 10,000 gates and as many channels in one square of 2 um, a gate and its
/// channel overlapping in each 20 nm of a grid of 100 by 100, each apart
/// from the others: each matched group takes its own gate's cap, and the
/// sweep finds the 10,000 pairs in a few dozen steps a box, where an index
/// of 2 um squares gave each gate every channel of the square, 100,000,000
/// in all (commit 05a9f3efe).
#[test]
fn ten_thousand_pairs_in_one_square_are_found_in_a_few_steps_each() {
    let side: i64 = 100;
    let at = |i: i64| (20 * (i % side), 20 * (i / side));
    let n = side * side;
    let gates: Vec<Kept> = (0..n)
        .map(|i| {
            let (x, y) = at(i);
            s("poly", x, y, x + 10, y + 10, &format!("g{i}"))
        })
        .collect();
    let found: Vec<Candidate> = (0..n as usize)
        .map(|g| (g, "top", gates[g].clone()))
        .collect();
    let matched: Vec<Vec<Rect>> = (0..n)
        .map(|i| {
            let (x, y) = at(i);
            vec![r(x + 5, y + 5, x + 15, y + 15)]
        })
        .collect();
    OVERLAPS.with(|overlaps| overlaps.set(0));
    let caps = matched_caps(&gates, &found, &matched);
    let steps = OVERLAPS.with(std::cell::Cell::get);
    for (g, group) in caps.iter().enumerate() {
        assert_eq!(group, &vec![(&gates[g], "top")]);
    }
    assert!(
        n as usize <= steps && steps <= 64 * n as usize,
        "{steps} steps"
    );
}

/// A chain of 1,999 matched groups, each of two neighbouring gates of
/// 2,000, and poly crowding the first gate's end: the first goes without
/// for its spacing, and the withholding runs down the chain, each gate's
/// cap withheld for its group. Each group is read once as it is linked and
/// once as it withholds, where the rounds read every group at each of the
/// chain's 1,999 rounds (commit 05a9f3efe).
#[test]
fn a_chain_of_matched_groups_is_read_once_a_group() {
    let gf = gf();
    let n: i64 = 2000;
    let x = |i: i64| 3000 * i;
    let mut shapes: Vec<Kept> = (0..n).flat_map(|i| gate(&format!("m{i}"), x(i))).collect();
    let gates: Vec<Kept> = shapes
        .iter()
        .filter(|s| s.layer == "poly" && s.rect.spans().1 > 1000)
        .cloned()
        .collect();
    shapes.push(s("poly", -140, -740, 140, -460, "z"));
    let channel = |i: i64| r(x(i) - 140, 0, x(i) + 140, 1000);
    let groups: Vec<Vec<Rect>> = (0..n - 1)
        .map(|i| vec![channel(i), channel(i + 1)])
        .collect();
    let room = Room {
        bbox: r(-3000, -3000, x(n) + 3000, 3000),
        ..room(vec![])
    };
    GROUP_VISITS.with(|visits| visits.set(0));
    let found = end_caps(
        &gf,
        &gf,
        &room,
        &gates,
        &shapes,
        &HashMap::new(),
        &groups,
        &[],
    )
    .expect("an answer");
    assert_eq!(
        GROUP_VISITS.with(std::cell::Cell::get),
        2 * (n as usize - 1)
    );
    let whys: Vec<&str> = found.iter().map(|cap| cap.why.as_str()).collect();
    assert_eq!(whys[0], SPACING);
    assert!(whys[1..].iter().all(|why| *why == MATCHED_CAP));
    assert_eq!(whys.len(), n as usize);
}

/// A strip or a mirror image with an edge past 64 bits names the first
/// such edge, as Python's `Rect` did (commit 05a9f3efe): a cap 25 nm past a
/// gate that ends at the most, and a rectangle from the least mirrored
/// about x = 0.
#[test]
fn an_edge_past_64_bits_is_named() {
    let gate = r(-140, i64::MAX - 1440, 140, i64::MAX);
    assert_eq!(
        strip(&gate, Side::Top, 25),
        Err(Failure::Edge(i128::from(i64::MAX) + 25))
    );
    assert_eq!(
        mirror(&r(i64::MIN, 0, 0, 10), relaxed_widths::Axis::X, 0),
        Err(Failure::Edge(1 << 63))
    );
}

/// Each placed shape, its own object but where `shared` names another's.
fn placed(shapes: &[(&str, Kept)], shared: &[(usize, usize)]) -> Vec<Placed> {
    shapes
        .iter()
        .enumerate()
        .map(|(i, (path, shape))| Placed {
            path: path.to_string(),
            shape: shape.clone(),
            source: 0,
            object: shared
                .iter()
                .find(|(at, _)| *at == i)
                .map_or(i, |(_, of)| *of),
        })
        .collect()
}

/// Two nets' m3 nearer than the relaxed space, 310 nm, though no nearer
/// than the least, 280, is a finding, its space the one it stands at; at
/// 310 it isn't; a statement that covers either net explains it
/// (`SpaceTest.test_a_pair_nearer_than_the_relaxed_space_is_found` and
/// `SpaceTest.test_a_statement_explains_it`).
#[test]
fn a_pair_nearer_than_the_relaxed_space_is_found() {
    let gf = gf();
    let found = |gap: i64, statements: Vec<Relaxation>| {
        let a = s("m3", 0, 0, 280, 3000, "a");
        let b = s("m3", 280 + gap, 0, 560 + gap, 3000, "b");
        space_findings(&gf, &room(statements), &placed(&[("", a), ("", b)], &[]))
            .expect("an answer")
    };
    for gap in [280, 305] {
        let finding = Finding {
            shape: 0,
            target: 310,
            drawn: gap.into(),
            statement: "",
            why: String::new(),
        };
        assert_eq!(found(gap, vec![]), [finding], "{gap}");
    }
    assert_eq!(found(310, vec![]), []);
    let pinned = |nets: &[&str]| Relaxation {
        kind: statements::Relaxed::LeastSpaces,
        nets: nets.iter().map(|n| n.to_string()).collect(),
        layers: vec![],
        why: "pinned".into(),
        at: vec![],
    };
    let stated = found(280, vec![pinned(&["b"])]);
    assert_eq!(stated.len(), 1, "{stated:?}");
    assert_eq!(
        (stated[0].statement, stated[0].why.as_str()),
        ("least_spaces", "pinned")
    );
    let other = found(280, vec![pinned(&["c"])]);
    assert_eq!(other.len(), 1, "{other:?}");
    assert_eq!(other[0].statement, "");
}

/// The parent's check finds a pair of two children's shapes, and one of its
/// own against a child's, but not two of one child's; and a shape placed
/// twice, one object, is one shape (Python's `id`)
/// (`SpaceTest.test_two_children_s_pairs_are_the_parent_s`).
#[test]
fn two_childrens_pairs_are_the_parents() {
    let gf = gf();
    let a = s("m3", 0, 0, 280, 3000, "a");
    let b = s("m3", 570, 0, 850, 3000, "b");
    let count = |shapes: &[(&str, Kept)], shared: &[(usize, usize)]| {
        space_findings(&gf, &room(vec![]), &placed(shapes, shared))
            .expect("an answer")
            .len()
    };
    assert_eq!(count(&[("x", a.clone()), ("y", b.clone())], &[]), 1);
    assert_eq!(count(&[("", a.clone()), ("y", b.clone())], &[]), 1);
    assert_eq!(count(&[("x", a.clone()), ("x", b.clone())], &[]), 0);
    // b placed twice, one object: one finding; two objects: two.
    let twice = [("", a.clone()), ("y", b.clone()), ("y", b.clone())];
    assert_eq!(count(&twice, &[(2, 1)]), 1);
    assert_eq!(count(&twice, &[]), 2);
}

/// Two gates of one rectangle but for `relaxed_strip`, which `_shape_key`
/// ties, come in the order in which their caps were first decided, as
/// Python's dict kept them, however often the rounds run, in either order
/// given (commit 3005a3253, for the end caps).
#[test]
fn gates_that_tie_come_in_the_order_decided() {
    let gf = gf();
    let mut shapes = gate("a", 0);
    // The gates apart from what is drawn, so that neither meets the other's
    // poly at its free end.
    let finger = shapes.remove(0);
    let strip = Kept {
        relaxed_strip: true,
        ..finger.clone()
    };
    for gates in [
        vec![finger.clone(), strip.clone()],
        vec![strip.clone(), finger.clone()],
    ] {
        for _ in 0..30 {
            let found = end_caps(
                &gf,
                &gf,
                &room(vec![]),
                &gates,
                &shapes,
                &HashMap::new(),
                &[],
                &[],
            )
            .expect("an answer");
            let order: Vec<usize> = found.iter().map(|cap| cap.gate).collect();
            assert_eq!(order, [0, 1]);
        }
    }
}

/// Inverted gates and channels, as only a native caller can give, meet as
/// the index of squares before the sweep read them (commit 6ccc798ba): a
/// channel inverted across squares, from x = 2,001 back to 1,999, is in no
/// square, and so meets no gate, nor does a gate inverted across squares;
/// a channel inverted within one square, from x = 2,101 back to 2,099, is
/// in that one, and meets a gate there whose overlap takes it.
#[test]
fn inverted_gates_and_channels_meet_as_the_squares_read_them() {
    let caps = |gate: &Kept, channel: Rect| {
        let found: Vec<Candidate> = vec![(0, "top", gate.clone())];
        matched_caps(std::slice::from_ref(gate), &found, &[vec![channel]])
            .into_iter()
            .map(|group| group.len())
            .collect::<Vec<_>>()
    };
    let gate = s("poly", 1900, 0, 2100, 900, "g");
    assert_eq!(caps(&gate, Rect::new(2001, 100, 1999, 300)), [0]);
    let inverted_gate = Kept {
        rect: Rect::new(2100, 0, 1900, 900),
        ..gate.clone()
    };
    assert_eq!(caps(&inverted_gate, r(1950, 100, 2050, 300)), [0]);
    assert_eq!(caps(&gate, r(1950, 100, 2050, 300)), [1]);
    let wide = s("poly", 1900, 0, 2300, 900, "g");
    assert_eq!(caps(&wide, Rect::new(2101, 100, 2099, 300)), [1]);
}

/// 1,000 candidates over 1,000 channels of one group, each over every
/// channel: each candidate holds the group once, 1,000 in all, where
/// holding a group's ID for each pair held 1,000,000 (commit 6ccc798ba).
#[test]
fn a_candidate_holds_each_group_once() {
    let gates: Vec<Kept> = (0..1000)
        .map(|i| s("poly", 0, 0, 1000, 1000, &format!("g{i}")))
        .collect();
    let found: Vec<Candidate> = (0..1000).map(|g| (g, "top", gates[g].clone())).collect();
    let matched = vec![vec![r(100, 100, 900, 900); 1000]];
    GROUPS_HELD.with(|count| count.set(0));
    let caps = matched_caps(&gates, &found, &matched);
    assert_eq!(caps[0].len(), 1000);
    assert_eq!(GROUPS_HELD.with(std::cell::Cell::get), 1000);
}

// The old relaxed_rules_test.py's `EndCapTest`, ported (E-1b): G13's longer end
// caps, as DMF.6 asks: a gate's free end at the least end cap past the
// diffusion lengthened by the relaxed figure, where room allows, mirrored
// and matched gates alike, a decline honoured, and the check of the
// finished cell.

/// The old relaxed_rules_test.py's `_gate` without its head (`head=False`), which
/// leaves both its ends free.
fn headless_gate(net: &str, x: i64) -> Vec<Kept> {
    let mut shapes = gate(net, x);
    shapes.pop();
    shapes
}

/// The old relaxed_rules_test.py's `_mirrored`: `shapes` mirrored about the box's
/// vertical centre line, x = 0.
fn mirrored(shapes: &[Kept]) -> Vec<Kept> {
    (shapes.iter())
        .map(|k| Kept {
            rect: r(-k.rect.x1, k.rect.y0, -k.rect.x0, k.rect.y1),
            ..k.clone()
        })
        .collect()
}

/// The old relaxed_rules_test.py's `_flipped`: `shapes` mirrored about y = 0, then
/// moved up by `dy`.
fn flipped(shapes: &[Kept], dy: i64) -> Vec<Kept> {
    (shapes.iter())
        .map(|k| Kept {
            rect: r(k.rect.x0, dy - k.rect.y1, k.rect.x1, dy - k.rect.y0),
            ..k.clone()
        })
        .collect()
}

/// The old relaxed_rules_test.py's `_moved`: `shapes` moved up by `dy`.
fn moved(shapes: &[Kept], dy: i64) -> Vec<Kept> {
    (shapes.iter())
        .map(|k| Kept {
            rect: r(k.rect.x0, k.rect.y0 + dy, k.rect.x1, k.rect.y1 + dy),
            ..k.clone()
        })
        .collect()
}

/// The old relaxed_rules_test.py's `_long_gate`: a gate of `net` at the origin, its
/// channel `length` along x and `width` along y, from y = 0, its poly the
/// least end cap past it at each end, with a head on its top end: a long
/// channel's poly, as wide as its length, is wider than tall.
fn long_gate(net: &str, length: i64, width: i64) -> Vec<Kept> {
    let half = length / 2;
    vec![
        s("poly", -half, -220, half, width + 220, net),
        s("diff", -half, 0, half, width, ""),
        s("diff", -half - 440, 0, -half, width, "s"),
        s("diff", half, 0, half + 440, width, "d"),
        s("nplus", -half - 660, -400, half + 660, width + 400, ""),
        s("poly", -half, width + 220, half, width + 600, net),
    ]
}

/// The old relaxed_rules_test.py's `_ITSELF`: a net that is its own mirror image,
/// as a block that states its symmetry gives the finishing it
/// (`Layout._relax`), which pairs no pads or caps as mirror images where it
/// states none.
const ITSELF: [(&str, &str); 1] = [("a", "a")];

/// A `least_end_caps` statement of `nets`, every layer, for `why`.
fn least_end_caps(nets: &[&str], why: &str) -> Relaxation {
    Relaxation {
        kind: statements::Relaxed::LeastEndCaps,
        nets: nets.iter().map(|n| n.to_string()).collect(),
        layers: vec![],
        why: why.into(),
        at: vec![],
    }
}

/// The caps of `gates` among `obstacles` in `room`, as the old relaxed_rules.py's
/// `end_caps` gave them.
fn caps_in(
    room: &Room,
    gates: &[Kept],
    obstacles: &[Kept],
    images: &[(&str, &str)],
    matched: &[Vec<Rect>],
    stated: &[Relaxation],
) -> Vec<EndCap> {
    let gf = gf();
    let images: HashMap<String, String> = (images.iter())
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
    end_caps(&gf, &gf, room, gates, obstacles, &images, matched, stated).expect("an answer")
}

/// The old relaxed_rules_test.py's `_caps`'s gates: `shapes`' poly taller than the
/// channel.
fn gates_of(shapes: &[Kept]) -> Vec<Kept> {
    (shapes.iter())
        .filter(|s| s.layer == "poly" && s.rect.spans().1 > 1000)
        .cloned()
        .collect()
}

/// G13's check of the finished cell `finished` (the old relaxed_rules.py's
/// `end_cap_findings`, which took it in `_in_order`'s order), with each of
/// `caps`, of `gates`, an outcome: each finding's gate, what explains it and
/// why.
fn cap_findings(
    room: &Room,
    gates: &[Kept],
    finished: &[Kept],
    caps: &[EndCap],
    stated: &[Relaxation],
) -> Vec<(Kept, &'static str, String)> {
    let gf = gf();
    let mut finished = finished.to_vec();
    finished.sort_by(|a, b| {
        let key = |k: &Kept| {
            let q = k.rect;
            (
                k.layer.clone(),
                q.x0,
                q.y0,
                q.x1,
                q.y1,
                k.net.clone(),
                k.relaxed_strip,
            )
        };
        key(a).cmp(&key(b))
    });
    let outcomes: Vec<(Kept, String, String)> = (caps.iter())
        .map(|cap| {
            (
                gates[cap.gate].clone(),
                cap.end.to_string(),
                cap.why.clone(),
            )
        })
        .collect();
    (end_cap_findings(&gf, &gf, room, gates, &finished, &outcomes, stated)
        .expect("an answer")
        .into_iter())
    .map(|f| (gates[f.shape].clone(), f.statement, f.why))
    .collect()
}

#[test]
fn a_cap_past_64_bits_names_its_edge() {
    // EndCapTest.test_a_cap_past_64_bits_names_its_edge: a free end at the
    // most that a Rect holds: its cap's strip passes 64 bits, the failure
    // that names its edge, top + 25. The bindings and the drawing program
    // (draw/finishing_relaxed.rs's `room_stop`) give it as the Python's
    // OverflowError, "{edge}: an edge past the 64 bits that a Rect holds",
    // which draw/finishing_tests.rs's
    // `an_end_caps_strip_past_64_bits_is_pythons_overflow_error` checks.
    let top = i64::MAX;
    let gate = s("poly", -140, top - 1440, 140, top, "a");
    let diff = s("diff", -140, top - 1220, 140, top - 220, "");
    assert_eq!(
        end_cap_candidates(&gf(), std::slice::from_ref(&gate), &[gate.clone(), diff]),
        Err(Failure::Edge(i128::from(top) + 25))
    );
}

#[test]
fn a_cap_that_two_mirror_is_withheld_in_either_mirror() {
    // EndCapTest.test_a_cap_that_two_mirror_is_withheld_in_either_mirror:
    // three gates of one net at three corners of a rectangle, the lower
    // right one the lower left's mirror image about x = 0 and the upper
    // left one its mirror image about y = 0, other poly crowding the upper
    // left cap: the three aren't closed under the two mirrors, as the
    // fourth corner is empty, so all three go without, in the cell and in
    // its mirror image, rather than the pair that the order would choose,
    // which drew one cap as drawn and two mirrored. The net is its own
    // image, as a block that states its symmetry gives it.
    let lower = moved(&gate("a", -1500), -2000);
    let mut corners = lower.clone();
    corners.extend(mirrored(&lower));
    corners.extend(flipped(&lower, 0));
    corners.push(s("poly", -1640, 2460, -1360, 2740, "z"));
    for shapes in [corners.clone(), mirrored(&corners)] {
        let gates = gates_of(&shapes);
        let caps = caps_in(&room(vec![]), &gates, &shapes, &ITSELF, &[], &[]);
        let whys: Vec<&str> = caps.iter().map(|c| c.why.as_str()).collect();
        assert_eq!(
            whys,
            ["its mirror images aren't closed under the cell's mirrors"; 3]
        );
        assert!(caps.iter().all(|c| c.strip.is_none()));
        // Each has room for its cap alone, a finding that the pass's
        // outcome explains.
        let findings = cap_findings(&room(vec![]), &gates, &shapes, &caps, &[]);
        assert_eq!(findings.len(), 2);
        assert!(
            findings
                .iter()
                .all(|f| f.2 == "its mirror images aren't closed under the cell's mirrors")
        );
    }
}

/// A view of the cell: its shapes as drawn, or mirrored.
type View = fn(&[Kept]) -> Vec<Kept>;

#[test]
fn four_mirrored_caps_all_or_none_in_every_mirror() {
    // EndCapTest.test_four_mirrored_caps_all_or_none_in_every_mirror: four
    // gates of one net at the corners of a rectangle, each the others'
    // images under the two mirrors, as a mirror bank's: all four caps are
    // drawn, each the image of the others; with other poly crowding one,
    // none is, the crowded one for its blocker and the rest for it; the
    // cell as drawn and mirrored about either axis gives the same. The net
    // is its own image, as a block that states its symmetry gives it; where
    // none is stated, the crowded one alone goes without.
    let lower = moved(&gate("a", -1500), -2000);
    let upper = flipped(&lower, 0);
    let corners: Vec<Kept> = [
        lower.clone(),
        mirrored(&lower),
        upper.clone(),
        mirrored(&upper),
    ]
    .concat();
    let crowd = s("poly", -1640, 2460, -1360, 2740, "z");
    let crowded = with(&corners, &[crowd]);
    let views: [(&str, View); 3] = [
        ("drawn", |shapes| shapes.to_vec()),
        ("mirrored about x = 0", mirrored),
        ("mirrored about y = 0", |shapes| flipped(shapes, 0)),
    ];
    let caps = |shapes: &[Kept], images: &[(&str, &str)]| {
        caps_in(&room(vec![]), &gates_of(shapes), shapes, images, &[], &[])
    };
    let sorted_whys = |caps: &[EndCap]| {
        let mut whys: Vec<String> = caps.iter().map(|c| c.why.clone()).collect();
        whys.sort();
        whys
    };
    for (name, view) in views {
        let found = caps(&view(&corners), &ITSELF);
        let whys: Vec<&str> = found.iter().map(|c| c.why.as_str()).collect();
        assert_eq!(whys, [""; 4], "{name}");
        let strips: BTreeSet<(i64, i64, i64, i64)> = (found.iter())
            .filter_map(|c| {
                c.strip
                    .as_ref()
                    .map(|k| (k.rect.x0, k.rect.y0, k.rect.x1, k.rect.y1))
            })
            .collect();
        assert_eq!(
            strips,
            BTreeSet::from([
                (-1640, -2245, -1360, -2220),
                (1360, -2245, 1640, -2220),
                (-1640, 2220, -1360, 2245),
                (1360, 2220, 1640, 2245),
            ]),
            "{name}"
        );
        let found = caps(&view(&crowded), &ITSELF);
        assert!(found.iter().all(|c| c.strip.is_none()), "{name}");
        let mut expected = vec!["its mirror image's end cap has no room".to_string(); 3];
        expected.push("poly or cut spacing, or abutment".to_string());
        expected.sort();
        assert_eq!(sorted_whys(&found), expected, "{name}");
        assert_eq!(
            sorted_whys(&caps(&view(&crowded), &[])),
            ["", "", "", "poly or cut spacing, or abutment"],
            "{name}"
        );
    }
}

#[test]
fn a_long_channels_cap_is_read_along_the_channel() {
    // EndCapTest.test_a_long_channels_cap_is_read_along_the_channel: a
    // channel 2 um long and 0.44 um wide, its poly 2 um wide and 0.88 um
    // tall, and a square poly's, 0.88 um each way: each gate's free bottom
    // end takes the 25 nm that its channel asks for, across the poly's
    // whole length; other poly crowding it leaves a finding that the
    // pass's outcome explains, none that nothing does.
    for length in [2000, 880] {
        let shapes = long_gate("a", length, 440);
        let gate = shapes[0].clone();
        let half = length / 2;
        let found = caps_in(
            &room(vec![]),
            std::slice::from_ref(&gate),
            &shapes,
            &[],
            &[],
            &[],
        );
        assert_eq!(found.len(), 1, "{length}");
        let strip = found[0].strip.as_ref().map(|k| k.rect);
        assert_eq!(strip, Some(r(-half, -245, half, -220)), "{length}");
        let crowd = s("poly", -half, -740, half, -460, "z");
        let found = caps_in(
            &room(vec![]),
            std::slice::from_ref(&gate),
            &with(&shapes, &[crowd]),
            &[],
            &[],
            &[],
        );
        let strips: Vec<Option<&Kept>> = found.iter().map(|c| c.strip.as_ref()).collect();
        assert_eq!(strips, [None], "{length}");
        // Another net's poly that leaves the cap room, 265 nm below, and a
        // matched partner crowded instead: the cap is left out for its
        // group, which the check names.
        let apart = s("poly", -half, -765, half, -485, "z");
        let partner = moved(&long_gate("b", length, 440), 3000);
        let mut crowded = with(&shapes, &[apart]);
        crowded.extend(partner.iter().cloned());
        crowded.push(s("poly", -half, 2260, half, 2540, "z"));
        let gates = vec![gate.clone(), partner[0].clone()];
        let group = vec![vec![shapes[1].rect, partner[1].rect]];
        // A box that holds both.
        let room = Room {
            bbox: r(-6000, -6000, 6000, 6000),
            ..room(vec![])
        };
        let caps = caps_in(&room, &gates, &crowded, &[], &group, &[]);
        assert_eq!(
            cap_findings(&room, &gates, &crowded, &caps, &[]),
            [(
                gate.clone(),
                "outcome",
                "its matched group's end caps aren't lengthened alike".to_string()
            )],
            "{length}"
        );
    }
}

#[test]
fn a_decline_and_the_check_of_the_finished_cell() {
    // EndCapTest.test_a_decline_and_the_check_of_the_finished_cell: a
    // `least_end_caps` statement keeps the cap at the least, which the
    // check finds with the statement's reason; a cap left out for its
    // neighbour's is the check's finding with the pass's outcome; one that
    // the pass never judged is unexplained. (The Python's findings' kind,
    // "end_cap", is the check's: `end_cap_findings` finds only end caps.)
    let stated = vec![least_end_caps(&["a"], "measured gate load")];
    let shapes = gate("a", 0);
    let gates = vec![shapes[0].clone()];
    assert_eq!(gates, gates_of(&shapes));
    let caps = caps_in(&room(vec![]), &gates, &shapes, &[], &[], &stated);
    let whys: Vec<&str> = caps.iter().map(|c| c.why.as_str()).collect();
    assert_eq!(whys, ["least_end_caps"]);
    let found = cap_findings(&room(vec![]), &gates, &shapes, &caps, &stated);
    let explained: Vec<(&str, &str)> = found.iter().map(|f| (f.1, f.2.as_str())).collect();
    assert_eq!(explained, [("least_end_caps", "measured gate load")]);
    let found = cap_findings(&room(vec![]), &gates, &shapes, &[], &[]);
    let explained: Vec<(&str, &str)> = found.iter().map(|f| (f.1, f.2.as_str())).collect();
    assert_eq!(explained, [("", "")]);
    // Two gates' free ends facing each other 280 nm apart: each cap alone
    // keeps PL.3a's 240 nm, but not both.
    let facing = with(
        &headless_gate("a", 0),
        &[
            s("poly", -140, -1745, 140, -500, "b"),
            s("diff", -140, -1525, 140, -720, ""),
        ],
    );
    let gates = gates_of(&facing);
    let caps = caps_in(&room(vec![]), &gates, &facing, &[], &[], &[]);
    assert!(
        caps.iter()
            .any(|c| c.why == "a neighbouring end cap wants the same room, and neither takes it")
    );
    let finished = with(
        &facing,
        &caps
            .iter()
            .filter_map(|c| c.strip.clone())
            .collect::<Vec<_>>(),
    );
    let checked = vec![facing[0].clone(), facing[facing.len() - 2].clone()];
    assert_eq!(checked, gates);
    let findings = cap_findings(&room(vec![]), &checked, &finished, &caps, &[]);
    assert!(!findings.is_empty());
    assert!(findings.iter().all(|f| f.1 == "outcome"));
}

#[test]
fn a_mirrored_nets_gate_without_its_image_is_capped_alike_or_not_at_all() {
    // A gate of p, whose net's mirror image is q, with no gate of q: its
    // cap goes without, as no gate of q is capped alike, and the words say
    // so (the old relaxed_rules_test.py's `WordsTest` held `NO_IMAGE_CAP`'s text;
    // Commit 4083ff6ed).
    assert_eq!(
        caps(&gate("p", 0), &[("p", "q"), ("q", "p")], &[]),
        [(
            "p".into(),
            "low",
            None,
            "its net's mirror image has no gate end capped alike".into()
        )]
    );
}

#[test]
fn a_cap_that_would_leave_a_notch_in_its_nets_poly_goes_without() {
    // More of a's poly 155 nm below where the cap would end, apart from it,
    // under poly's 240: the cap would leave a notch in a's poly, so it goes
    // without, and the words say so (the old relaxed_rules_test.py's `WordsTest`
    // held `CAP_NOTCH`'s text; commit 4083ff6ed).
    let near = s("poly", -140, -500, 140, -400, "a");
    let found = caps(&with(&gate("a", 0), &[near]), &[], &[]);
    let got: Vec<(Option<Rect>, &str)> = found.iter().map(|c| (c.2, c.3.as_str())).collect();
    assert_eq!(got, [(None, "a notch in its net's poly")]);
}

#[test]
fn the_fills_and_the_caps_words_are_spelled_out() {
    // Six words that the old relaxed_rules_test.py's `WordsTest` alone held to
    // their text, each against it, so that none is left unchecked once the
    // Python goes (commit 4083ff6ed). The scenes above and in
    // relaxed_fill_tests.rs reach four of them through their passes too;
    // `FILL_NOTCH` and `FILL_NECK` no scene reaches.
    for (constant, text) in [
        (
            relaxed_fill::CORNER_NOTCH,
            ", at a corner, which no fill of the gap closes",
        ),
        (
            relaxed_fill::FILL_NOTCH,
            ", whose fill would leave notches of its own",
        ),
        (
            relaxed_fill::FILL_NECK,
            ", whose fill would make a narrow corner",
        ),
        (
            relaxed_fill::FILL_COMP,
            ", whose fill would stand too near diffusion",
        ),
        (
            NO_IMAGE_CAP,
            "its net's mirror image has no gate end capped alike",
        ),
        (CAP_NOTCH, "a notch in its net's poly"),
    ] {
        assert_eq!(constant, text);
    }
}

#[test]
fn every_word_of_the_relaxed_passes_is_the_old_pythons() {
    // The old relaxed_rules_test.py's `WordsTest.test_each_crates_words_are_the_modules`,
    // which held the 48 words that the crates `relaxed_room`,
    // `relaxed_widths`, `relaxed_fill`, `relaxed_pads` and `relaxed_caps`
    // give to the old relaxed_rules.py's constants of the same names while both
    // languages held them, through `_core.relaxed_words`; each, by its
    // name, now against the text that the old relaxed_rules.py's constant held
    // when it went (E-3), so that a change to a word fails here apart from
    // the passes' tests.
    let words = [
        (
            "PLATE_SPACE",
            relaxed_room::PLATE_SPACE,
            "the MIM plate's space",
        ),
        ("STATED", relaxed_widths::STATED, "least_widths"),
        (
            "UNIT_STATED",
            relaxed_widths::UNIT_STATED,
            "least_widths keeps a line of its mirror pair or matched group",
        ),
        (
            "NO_IMAGE",
            relaxed_widths::NO_IMAGE,
            "its net's mirror image has no drawn line to widen alike",
        ),
        (
            "NO_PARTNER",
            relaxed_widths::NO_PARTNER,
            "its matched net has no drawn partner line to widen alike",
        ),
        (
            "IMAGE_BLOCKED",
            relaxed_widths::IMAGE_BLOCKED,
            "its mirror image has no room for the same addition",
        ),
        (
            "GROUP_BLOCKED",
            relaxed_widths::GROUP_BLOCKED,
            "its matched group has no room for the same addition",
        ),
        (
            "GROUP_SPLIT",
            relaxed_widths::GROUP_SPLIT,
            "no room to split, as its matched group widens alike",
        ),
        (
            "AMBIGUOUS",
            relaxed_widths::AMBIGUOUS,
            "it stands on the cell's mirror axis with room on one side or the other but not both, which has no mirror-symmetric choice",
        ),
        (
            "CONTESTED",
            relaxed_widths::CONTESTED,
            "a facing line wants the same room, and neither takes it",
        ),
        (
            "STEP",
            relaxed_widths::STEP,
            "only a smaller grid step had room beside a line at the least space",
        ),
        (
            "PARTIAL",
            relaxed_widths::PARTIAL,
            "only a stretch between wider metal had room",
        ),
        ("COVERED", relaxed_fill::COVERED, "already covered"),
        (
            "POLY_TO_COMP",
            relaxed_fill::POLY_TO_COMP,
            "poly-to-diffusion spacing",
        ),
        (
            "CORNER_NOTCH",
            relaxed_fill::CORNER_NOTCH,
            ", at a corner, which no fill of the gap closes",
        ),
        (
            "NARROW_NOTCH",
            relaxed_fill::NARROW_NOTCH,
            ", over a run narrower than a line, too short to fill",
        ),
        (
            "FILL_NOTCH",
            relaxed_fill::FILL_NOTCH,
            ", whose fill would leave notches of its own",
        ),
        (
            "FILL_NECK",
            relaxed_fill::FILL_NECK,
            ", whose fill would make a narrow corner",
        ),
        (
            "FILL_ROOM",
            relaxed_fill::FILL_ROOM,
            ", whose fill has no room beside other nets",
        ),
        (
            "FILL_COMP",
            relaxed_fill::FILL_COMP,
            ", whose fill would stand too near diffusion",
        ),
        (
            "FILL_PLATE",
            relaxed_fill::FILL_PLATE,
            ", beside a capacitor's bottom plate, which a fill would join",
        ),
        (
            "FILL_PLATE_SPACE",
            relaxed_fill::FILL_PLATE_SPACE,
            ", whose fill would stand within the MIM plate's space",
        ),
        (
            "FILL_GATE",
            relaxed_fill::FILL_GATE,
            ", whose fill would stand over a transistor's gate",
        ),
        (
            "FILL_APART",
            relaxed_fill::FILL_APART,
            ", beside more of its net that its layer doesn't join it to, which a fill would join there",
        ),
        (
            "ON_PIN",
            relaxed_pads::ON_PIN,
            "its net's pin, the metal that a parent lands on",
        ),
        (
            "IMAGE_PAD_BLOCKED",
            relaxed_pads::IMAGE_PAD_BLOCKED,
            "its mirror image's pad has no room",
        ),
        (
            "CONTESTED_PAD",
            relaxed_pads::CONTESTED_PAD,
            "a neighbouring cut's pad wants the same room, and neither takes it",
        ),
        (
            "NO_IMAGE_PAD",
            relaxed_pads::NO_IMAGE_PAD,
            "its net's mirror image has no cut padded alike",
        ),
        (
            "AMBIGUOUS_IMAGE",
            relaxed_pads::AMBIGUOUS_IMAGE,
            "its mirror images aren't closed under the cell's mirrors",
        ),
        (
            "IMAGE_STATED",
            relaxed_pads::IMAGE_STATED,
            "its mirror image keeps no pad by a statement",
        ),
        (
            "PARTNER_FILL_STATED",
            relaxed_pads::PARTNER_FILL_STATED,
            "the pad that its fill joins keeps no fill by a statement",
        ),
        ("NOTCH", relaxed_pads::NOTCH, "same-net notch spacing"),
        (
            "WITH_PAD",
            relaxed_pads::WITH_PAD,
            " with a neighbouring pad",
        ),
        (
            "UNCOVERED_NOTCH",
            relaxed_pads::UNCOVERED_NOTCH,
            "same-net notch spacing, where a pad that a later reading withdrew covered the gap when this one or a pad tied to it was judged",
        ),
        ("STATED_FILL", relaxed_pads::STATED_FILL, "no_notch_fill"),
        (
            "IMAGE_FILL",
            relaxed_pads::IMAGE_FILL,
            "its mirror image's pad isn't filled alike",
        ),
        (
            "MATCHED_FILL",
            relaxed_pads::MATCHED_FILL,
            "its matched group's pads aren't filled alike",
        ),
        (
            "MATCHED_PAD",
            relaxed_pads::MATCHED_PAD,
            "its matched group's pads aren't drawn alike",
        ),
        (
            "STATED_ENCLOSURES",
            relaxed_pads::STATED_ENCLOSURES,
            "least_enclosures",
        ),
        ("OUTCOME", relaxed_pads::OUTCOME, "outcome"),
        (
            "IMAGE_CAP_BLOCKED",
            IMAGE_CAP_BLOCKED,
            "its mirror image's end cap has no room",
        ),
        (
            "NO_IMAGE_CAP",
            NO_IMAGE_CAP,
            "its net's mirror image has no gate end capped alike",
        ),
        (
            "CONTESTED_CAP",
            CONTESTED_CAP,
            "a neighbouring end cap wants the same room, and neither takes it",
        ),
        (
            "MATCHED_CAP",
            MATCHED_CAP,
            "its matched group's end caps aren't lengthened alike",
        ),
        ("CAP_NOTCH", CAP_NOTCH, "a notch in its net's poly"),
        (
            "OTHER_IMPLANT",
            OTHER_IMPLANT,
            "the other implant, which may not touch a gate's poly near it",
        ),
        ("STATED_CAPS", STATED_CAPS, "least_end_caps"),
        ("STATED_SPACES", STATED_SPACES, "least_spaces"),
    ];
    assert_eq!(words.len(), 48);
    for (name, word, text) in words {
        assert_eq!(word, text, "{name}");
    }
}

#[test]
fn marked_end_cap_lowering_poly_diff_space_sees_unmarked_diff_within_base_space() {
    use buffa::MessageField;
    use pdk_rust_proto::ledare::{GdsLayer, Layer, MarkerSpace, MosClassLayout, MosMarker, Rule};

    let gf_base = gf();
    let mut pdk = gf_base.pdk().clone();
    let layout = pdk.layout.get_or_insert_default();
    layout.layers.push(Layer {
        name: "mark_low".into(),
        gds: MessageField::some(GdsLayer {
            layer: 214,
            datatype: 0,
            ..Default::default()
        }),
        min_width_nm: 400,
        min_space_nm: 400,
        ..Default::default()
    });
    layout.mos_markers.push(MosMarker {
        layer: "mark_low".into(),
        diffusion_enclosure_nm: 20,
        poly_enclosure_nm: 20,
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
                space_nm: 20,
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

    // Gate's free bottom end cap grows down to y0=-245 inside mark_low (y0=-270).
    // An unmarked diff obstacle at y1=-315 stands 70 nm away (40 < 70 < base drawn)
    // and must block the cap with POLY_TO_COMP; at base drawn space the cap draws.
    let test_room = room(vec![]);
    let base_poly_diff = tech
        .drawn_space("poly", Some("diff"), test_room.least)
        .expect("base poly-diff drawn space");
    assert!(base_poly_diff > 70);
    let base_gate = gate("a", 0);
    let g_shape = base_gate[0].clone();
    let band = s("mark_low", -1000, -270, 1000, 2000, "");
    let diff_close = s("diff", -200, -600, 200, -315, "other");
    let diff_clear = s("diff", -200, -600, 200, -245 - base_poly_diff, "other");
    let images = HashMap::new();

    let obs_close = with(&base_gate, &[band.clone(), diff_close]);
    let found_close = end_caps(
        &tech,
        &tech,
        &test_room,
        std::slice::from_ref(&g_shape),
        &obs_close,
        &images,
        &[],
        &[],
    )
    .expect("close end_caps");
    assert_eq!(found_close.len(), 1);
    assert!(
        found_close[0].strip.is_none() && found_close[0].why == POLY_TO_COMP,
        "marked end cap lowering poly-diff to 40 must still see unmarked diff at 70 nm (< base 100): {found_close:?}"
    );

    let obs_clear = with(&base_gate, &[band, diff_clear]);
    let found_clear = end_caps(
        &tech,
        &tech,
        &test_room,
        std::slice::from_ref(&g_shape),
        &obs_clear,
        &images,
        &[],
        &[],
    )
    .expect("clear end_caps");
    assert_eq!(found_clear.len(), 1);
    assert!(
        found_clear[0].strip.is_some(),
        "marked end cap 100 nm from unmarked diff must draw: {found_clear:?}"
    );
}

/// Core gates of p and q, mirror images, in a frame whose thick-oxide run's
/// Dualgate band stands below q's free end (proposals/done/mosfet_classes.md,
/// "Step 6 design"): clear of the band, both caps are lengthened, mirrored;
/// with the band within its space to poly of q's lengthened cap alone, the
/// mirror group is declined whole, p's cap for its image's, and neither is
/// drawn.
#[test]
fn a_mirrored_pair_of_caps_is_declined_where_one_meets_a_bands_space() {
    let images = [("p", "q"), ("q", "p")];
    let shapes = with(&gate("p", -1500), &gate("q", 1500));
    let lengthened: Vec<Option<Rect>> = caps(&shapes, &images, &[])
        .into_iter()
        .map(|(.., strip, _)| strip)
        .collect();
    assert_eq!(
        lengthened,
        [
            Some(r(-1640, -245, -1360, -220)),
            Some(r(1360, -245, 1640, -220))
        ]
    );
    let space = gf()
        .marker_space("dualgate", "poly")
        .expect("Dualgate's space to poly");
    // The band's top edge nearer q's lengthened cap than its space, and as
    // far from the cap at its least as that space: only the growth meets it.
    let band = s("dualgate", 800, -2000, 2200, -220 - space, "");
    assert!(
        -245 - (-220 - space) < space,
        "the band within its space of the lengthened cap"
    );
    let found = caps(&with(&shapes, &[band]), &images, &[]);
    let strips: Vec<Option<Rect>> = found.iter().map(|(.., strip, _)| *strip).collect();
    assert_eq!(strips, [None, None], "{found:?}");
    assert_eq!(
        found[0].3, "its mirror image's end cap has no room",
        "{found:?}"
    );
    assert!(!found[1].3.is_empty(), "{found:?}");
}
