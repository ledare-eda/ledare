// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The end caps' outcomes and the findings on gf180mcuD's rules, each the
//! old relaxed_rules.py's on the same shapes before its port, as
//! relaxed_rules_test.py's `EndCapTest` and `SpaceTest` hold them;
//! relaxed_rules_test.py tests them through `_core`.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;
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
        deck_plates: vec![],
        plate_metal: vec![],
    }
}

/// relaxed_rules_test.py's `_gate`: a gate of `net` at x across a channel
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

/// The caps of `shapes`' gates, relaxed_rules_test.py's `_caps`: each its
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
/// (`test_a_free_end_is_lengthened_and_the_head_end_is_not`).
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
/// (`test_a_cap_keeps_other_nets_poly_and_the_other_implant`).
#[test]
fn a_cap_keeps_other_nets_poly_and_the_other_implant() {
    let near = s("poly", -140, -740, 140, -460, "z");
    let found = caps(&with(&gate("a", 0), &[near]), &[], &[]);
    assert_eq!((found[0].2, found[0].3.as_str()), (None, SPACING));
    let apart = s("poly", -140, -765, 140, -485, "z");
    assert!(
        caps(&with(&gate("a", 0), &[apart]), &[], &[])[0]
            .2
            .is_some()
    );
    let other = s("pplus", -800, -1000, 800, -235, "");
    let found = caps(&with(&gate("a", 0), &[other]), &[], &[]);
    assert_eq!((found[0].2, found[0].3.as_str()), (None, OTHER_IMPLANT));
}

/// Gates of p and q, mirror images: both lengthened, mirrored; poly
/// crowding q's end alone keeps both at the least
/// (`test_mirrored_gates_alike_or_not_at_all_in_a_mirrored_cell`).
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
    assert_eq!(whys, [IMAGE_CAP_BLOCKED, SPACING]);
}

/// Gates of a matched group's two members: both lengthened, or, where poly
/// crowds one, neither (`test_a_matched_groups_caps_all_or_none`).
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
            ("a".into(), MATCHED_CAP.into()),
            ("b".into(), SPACING.into())
        ]
    );
}

/// The caps of a matched group of 200 members, a gate each, 3 um apart:
/// the sweep finds each cap's gate's own channel, in a few steps a box,
/// where every reading of the groups scanned the group's channels for
/// every cap, 200² (!1203's re-check); and every cap is lengthened, as the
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
/// in all (!1210's review).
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
/// chain's 1,999 rounds (!1210's review).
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
/// such edge, as Python's `Rect` did (!1210's review): a cap 25 nm past a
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
/// (`SpaceTest`).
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
    assert_eq!(
        (stated[0].statement, stated[0].why.as_str()),
        (STATED_SPACES, "pinned")
    );
    assert_eq!(found(280, vec![pinned(&["c"])])[0].statement, "");
}

/// The parent's check finds a pair of two children's shapes, and one of its
/// own against a child's, but not two of one child's; and a shape placed
/// twice, one object, is one shape (`test_two_children_s_pairs_are_the_
/// parent_s`; Python's `id`).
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
/// given (!1203's review, for the end caps).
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
/// the index of squares before the sweep read them (!1211's re-check): a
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
/// holding a group's ID for each pair held 1,000,000 (!1211's re-check).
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
