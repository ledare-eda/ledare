// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The fill's and the pads' readings on gf180mcuD's rules, each the old
//! relaxed_rules.py's on the same shapes before its port (and main's
//! layout.py `_drawn_landings`'s for `landings`), with the old
//! relaxed_rules_test.py's cases of them, which tested them through `_core`.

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
    x0: -5000,
    y0: -5000,
    x1: 5000,
    y1: 5000,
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

fn near(shapes: &[Kept]) -> Near {
    let mut near = Near::new();
    for shape in shapes {
        near.add(shape.clone());
    }
    near
}

/// The pieces of `shapes`' conductors, as the old relaxed_rules.py's `_Joined`
/// adds them.
fn joined(tech: &Tech, shapes: &[Kept]) -> Joined {
    let mut joined = Joined::default();
    for shape in shapes {
        joined.add(joined_shape(shape), tech.is_conductor(&shape.layer));
    }
    joined
}

/// An m3 line of net a, 280 nm wide, a line beside it 280 nm away, a bar
/// that joins them below, and a pad on the line that comes within 220 nm
/// of the line beside it, the m3 space being 280.
fn line() -> Kept {
    s("m3", -140, -2000, 140, 2000, "a")
}

fn beside() -> Kept {
    s("m3", 420, -2000, 700, 2000, "a")
}

fn bar() -> Kept {
    s("m3", -140, -2300, 700, -2000, "a")
}

fn pad() -> Kept {
    s("m3", -200, -200, 200, 200, "a")
}

fn fill_of(room: &Room, new: &[Kept], shapes: &[Kept]) -> (Vec<Kept>, String) {
    let gf = gf();
    let mut pieces = joined(&gf, shapes);
    notch_fill(&gf, room, new, &near(shapes), &mut pieces).expect("an answer")
}

fn strip(layer: &str, rect: Rect, net: &str) -> Kept {
    Kept {
        layer: layer.into(),
        rect,
        net: net.into(),
        relaxed_strip: true,
    }
}

/// A scene of the fill: its name, its room, the pads drawn, the shapes
/// near, and the old Python's fill and why none.
type FillCase = (
    &'static str,
    Room,
    Vec<Kept>,
    Vec<Kept>,
    (Vec<Kept>, &'static str),
);

/// Each scene's fill, or why none, as the old Python gave it.
#[test]
fn the_fill_closes_each_notch_or_says_why_not_as_the_old_python_did() {
    let plain = room(BOX);
    let filled = vec![strip("m3", r(200, -200, 420, 200), "a")];
    let cases: Vec<FillCase> = vec![
        (
            "a notch beside a joined line",
            plain.clone(),
            vec![pad()],
            vec![line(), beside(), bar()],
            (filled.clone(), ""),
        ),
        (
            "a notch beside a line that the layer doesn't join",
            plain.clone(),
            vec![pad()],
            vec![line(), beside()],
            (vec![], FILL_APART),
        ),
        (
            "a notch at a corner",
            plain.clone(),
            vec![pad()],
            vec![
                line(),
                s("m3", 300, 300, 580, 2000, "a"),
                s("m3", -140, 2000, 580, 2300, "a"),
            ],
            (vec![], ", at a corner, which no fill of the gap closes"),
        ),
        (
            "a notch over a short run",
            plain.clone(),
            vec![pad()],
            vec![
                line(),
                s("m3", 420, 100, 700, 2000, "a"),
                s("m3", -140, 2000, 700, 2300, "a"),
            ],
            (vec![], NARROW_NOTCH),
        ),
        (
            "another net beside the fill",
            plain.clone(),
            vec![pad()],
            vec![line(), beside(), bar(), s("m3", 240, 300, 380, 2000, "b")],
            (vec![], FILL_ROOM),
        ),
        (
            "no notch",
            plain.clone(),
            vec![pad()],
            vec![line()],
            (vec![], ""),
        ),
        (
            "a fill that joins a capacitor's bottom plate",
            Room {
                capacitor_bases: Bases::new(vec![(("m3".into(), beside().rect), 600)]),
                ..plain.clone()
            },
            vec![pad()],
            vec![line(), beside(), bar()],
            (vec![], FILL_PLATE),
        ),
    ];
    for (name, room, new, shapes, (fills, why)) in cases {
        assert_eq!(
            fill_of(&room, &new, &shapes),
            (fills, why.to_string()),
            "{name}"
        );
    }
}

/// Two nets' pads: each net's fill, by layer and net, each kept clear of
/// the other's.
#[test]
fn two_nets_are_filled_each_alone_then_kept_apart() {
    let moved = |k: Kept, net: &str| Kept {
        rect: r(k.rect.x0 + 3000, k.rect.y0, k.rect.x1 + 3000, k.rect.y1),
        net: net.into(),
        ..k
    };
    let shapes = vec![
        line(),
        beside(),
        bar(),
        moved(line(), "b"),
        moved(beside(), "b"),
        moved(bar(), "b"),
    ];
    let new = vec![pad(), moved(pad(), "b")];
    assert_eq!(
        fill_of(&room(BOX), &new, &shapes),
        (
            vec![
                strip("m3", r(200, -200, 420, 200), "a"),
                strip("m3", r(3200, -200, 3420, 200), "b"),
            ],
            String::new()
        )
    );
}

/// gf180mcuD's MIM unit, its bottom plate on m4, a leg of it and a pad
/// that leaves a notch beside the leg: the fill stands over a gate, or,
/// with no gate there, within the plate's space, each judged last.
#[test]
fn a_gate_and_the_plates_space_stop_the_fill_last() {
    let plate_room = Room {
        deck_plates: vec![relaxed_room::Plate {
            layer: "m4".into(),
            space: 1200,
            parts: vec![(r(-600, -1600, 5600, 4600), r(-1060, -2060, 6060, 5060))],
        }]
        .into(),
        ..room(r(-5000, -5000, 12000, 10000))
    };
    let shapes = vec![
        s("capm", 0, -1000, 5000, 4000, "top"),
        s("m4", -600, -1600, 5600, 4600, "a"),
        s("m4", -140, -3300, 140, -2110, "a"),
        s("m4", 380, -3300, 660, -2110, "a"),
        s("m4", -140, -3300, 660, -3000, "a"),
    ];
    let gate = [
        s("poly", 260, -2450, 320, -2150, "g"),
        s("diff", 220, -2360, 360, -2240, ""),
    ];
    let new = [s("m4", -200, -2490, 200, -2110, "a")];
    let with_gate: Vec<Kept> = shapes.iter().chain(&gate).cloned().collect();
    assert_eq!(
        fill_of(&plate_room, &new, &with_gate),
        (vec![], FILL_GATE.to_string())
    );
    assert_eq!(
        fill_of(&plate_room, &new, &shapes),
        (vec![], FILL_PLATE_SPACE.to_string())
    );
}

/// What stops each pad, in the old Python's words.
#[test]
fn a_pad_is_stopped_as_the_old_python_said() {
    let gf = gf();
    let poly = s("poly", -210, -180, 210, 180, "a");
    let poly_line = s("poly", -140, -1000, 140, 170, "a");
    let cases: Vec<(&str, Kept, Vec<Kept>, &str)> = vec![
        (
            "covered",
            s("m3", -100, -100, 100, 100, "a"),
            vec![line()],
            COVERED,
        ),
        (
            "past the box",
            s("m3", 4900, -200, 5300, 200, "a"),
            vec![line()],
            "cell boundary",
        ),
        (
            "a narrow corner",
            s("m3", 100, 1900, 500, 2300, "a"),
            vec![line(), s("m3", 450, 2250, 900, 2600, "a")],
            "same-net corner neck",
        ),
        (
            "another net",
            pad(),
            vec![line(), s("m3", 300, -1000, 580, 1000, "b")],
            "metal or cut spacing, or abutment",
        ),
        ("clear", pad(), vec![line()], ""),
        (
            "a poly pad, diff at 320",
            poly.clone(),
            vec![poly_line.clone(), s("diff", 320, -200, 600, 200, "")],
            "",
        ),
        (
            "a poly pad, diff at 310",
            poly.clone(),
            vec![poly_line.clone(), s("diff", 310, -200, 600, 200, "")],
            POLY_TO_COMP,
        ),
        (
            "a poly pad over diff",
            poly.clone(),
            vec![poly_line.clone(), s("diff", 200, -200, 600, 200, "")],
            POLY_TO_COMP,
        ),
    ];
    for (name, pad, shapes, why) in cases {
        let found = pad_blocker(&gf, &room(BOX), pad.metal(), &near(&shapes));
        assert_eq!(found, Ok(why.to_string()), "{name}");
    }
}

#[test]
fn a_pin_of_the_net_on_the_layer_holds_a_shape() {
    let pinned = Room {
        pins: vec![s("m3", -50, -50, 50, 50, "a")],
        ..room(BOX)
    };
    assert!(on_pin(&pinned, &[pad().metal()]));
    assert!(!on_pin(&room(BOX), &[pad().metal()]));
    let other = s("m3", -200, -200, 200, 200, "b");
    assert!(!on_pin(&pinned, &[other.metal()]));
}

/// A pad 220 nm from more of its net leaves a notch, which its fill's
/// metal covers; one that touches its line leaves none.
#[test]
fn a_notch_is_apart_nearer_than_the_space_and_uncovered() {
    let gf = gf();
    let metal: Vec<Rect> = [line(), beside(), bar(), pad()]
        .iter()
        .map(|k| k.rect)
        .collect();
    let room = room(BOX);
    let notched_by = |a: &Kept, b: &Kept, metal: &[Rect]| {
        notched(&gf, &room, a.metal(), b.metal(), metal).expect("an answer")
    };
    assert!(notched_by(&pad(), &beside(), &metal));
    let mut filled = metal.clone();
    filled.push(r(200, -200, 420, 200));
    assert!(!notched_by(&pad(), &beside(), &filled));
    assert!(!notched_by(&pad(), &line(), &metal));
}

/// The end-pad guideline's landing at a via1 at a narrow m1 line's end,
/// and the relaxed enclosure of a via2 in a 280 nm m2 line.
#[test]
fn the_landings_at_a_cut_are_the_old_pythons() {
    let gf = gf();
    let cut = s("via1", -130, -130, 130, 130, "a");
    let narrow = s("m1", -140, -1000, 140, 190, "a");
    assert_eq!(
        end_pad_candidates(&gf, cut.metal(), &[narrow.metal()]),
        Ok(vec![(
            "m1".to_string(),
            r(-140, -630, 140, 130),
            r(-200, -190, 200, 190)
        )])
    );
    let via2 = s("via2", -130, -130, 130, 130, "a");
    let m2 = s("m2", -140, -2000, 140, 2000, "a");
    assert_eq!(
        enclosure_candidates(&gf, via2.metal(), &[m2.metal()]),
        Ok(vec![(
            "m2".to_string(),
            r(-140, -2000, 140, 2000),
            r(-145, -200, 145, 200)
        )])
    );
}

/// At a cell's via1, X1's m1 along y and the cell's own along x: the line
/// that another drawing's metal draws carries the first of their paths,
/// at its far station where `directed`, else where its metal meets the
/// cut, as main's layout.py `_drawn_landings` gave them.
#[test]
fn a_landing_carries_the_drawing_that_draws_it() {
    let gf = gf();
    let cut = s("via1", -130, -130, 130, 130, "p");
    let theirs = s("m1", -140, -1000, 140, 190, "p");
    let ours = s("m1", -130, -140, 1000, 140, "p");
    let shapes = [cut.metal(), theirs.metal(), ours.metal()];
    let drawn = |pieces: Vec<(&str, &str, Rect)>| -> Drawn {
        let mut found = Drawn::new();
        for (layer, path, rect) in pieces {
            found.push(layer, "p", path.to_string(), rect);
        }
        found
    };
    let scopes = |drawn: &Drawn, directed: bool| -> Vec<String> {
        landings(&gf, Reading::EndPads, drawn, directed, cut.metal(), &shapes)
            .expect("an answer")
            .into_iter()
            .map(|(layer, line, pad, scope)| {
                assert_eq!(layer, "m1");
                let (y_line, x_line) = (r(-140, -630, 140, 130), r(-130, -140, 630, 140));
                let (y_pad, x_pad) = (r(-200, -190, 200, 190), r(-190, -200, 190, 200));
                assert!(
                    (line, pad) == (y_line, y_pad) || (line, pad) == (x_line, x_pad),
                    "{line:?} {pad:?}"
                );
                scope
            })
            .collect()
    };
    let both = drawn(vec![("m1", "X1", theirs.rect), ("m1", "", ours.rect)]);
    assert_eq!(scopes(&both, true), ["X1", ""]);
    assert_eq!(scopes(&both, false), ["X1", "X1"]);
    let three = drawn(vec![
        ("m1", "X2", theirs.rect),
        ("m1", "X1", theirs.rect),
        ("m1", "", ours.rect),
    ]);
    assert_eq!(scopes(&three, true), ["X1", ""]);
    let elsewhere = drawn(vec![("m2", "", ours.rect)]);
    assert_eq!(scopes(&elsewhere, true), ["", ""]);
    assert_eq!(scopes(&Drawn::new(), true), ["", ""]);
}

/// 10,000 landings, each at a cut of its own, among as many pieces of
/// other drawings of their layer and net, one under each cut, 4 um apart,
/// each within a square of the index: each landing's scope, at its line's
/// far station and where its metal meets the cut, is its own piece's
/// drawing, found among the pieces filed about it, one each, 20,000 in
/// all, where scanning the layer and net's pieces read all 10,000 for each,
/// 200,000,000 (commit 6ccc798ba). (Pieces and queries that straddle the
/// squares' edges on both axes read four squares each, 80,000 in all, as
/// the first count of this test did, commit 6ccc798ba.)
#[test]
fn a_landings_scope_reads_the_pieces_about_it() {
    let n: i64 = 10_000;
    let x = |i: i64| 4000 * i + 1000;
    let mut drawn = Drawn::new();
    for i in 0..n {
        drawn.push(
            "m1",
            "p",
            format!("X{i}"),
            r(x(i) - 140, 100, x(i) + 140, 1290),
        );
    }
    SCOPES.with(|scopes| scopes.set(0));
    for i in 0..n {
        let cut = r(x(i) - 130, 970, x(i) + 130, 1230);
        let line = r(x(i) - 140, 470, x(i) + 140, 1230);
        for directed in [true, false] {
            assert_eq!(
                drawn.scope("m1", "p", &line, &cut, directed),
                format!("X{i}")
            );
        }
    }
    let inspected = SCOPES.with(std::cell::Cell::get);
    assert_eq!(inspected, 2 * n as usize);
}

/// A placed piece 40 cm square under a cut: filed apart from the squares,
/// found by the landing, where filing it in its squares filled 40 billion
/// (commit 6ccc798ba).
#[test]
fn a_vast_piece_is_found_without_its_squares() {
    let mut drawn = Drawn::new();
    drawn.push(
        "m1",
        "p",
        "X1".into(),
        r(-200_000_000, -200_000_000, 200_000_000, 200_000_000),
    );
    let cut = r(-130, -130, 130, 130);
    assert_eq!(drawn.scope("m1", "p", &cut, &cut, false), "X1");
}

/// A piece inverted across the cut, from x = 2,001 back to 1,999, meets
/// the cut as the overlap reads it: its span files it, so that the landing
/// finds it, as the scan of every piece did.
#[test]
fn an_inverted_piece_is_found_by_its_span() {
    let mut drawn = Drawn::new();
    drawn.push("m1", "p", "X1".into(), r(2001, -500, 1999, 500));
    let cut = r(1870, -130, 2130, 130);
    let line = r(1860, -140, 2140, 1000);
    assert_eq!(drawn.scope("m1", "p", &line, &cut, false), "X1");
}

/// Of a drawn shape and a relaxed strip on one rectangle, which
/// `_shape_key` ties, the drawn one comes first, and of two equal shapes,
/// one stands: the old Python's set gave the tie in its hash's order.
#[test]
fn of_shapes_that_tie_a_drawn_one_comes_before_a_strip() {
    let gf = gf();
    let shapes = [
        strip("m3", beside().rect, "a"),
        line(),
        beside(),
        beside(),
        s("m3", 300, 0, 400, 100, "b"),
    ];
    let index = near(&shapes);
    let found = same_near(&gf, &room(BOX), &[pad().metal()], &index).expect("an answer");
    assert_eq!(found, [1, 2, 0]);
}

/// The notch checks find a capacitor's bottom plate by one lookup a shape,
/// however many plates the cell holds, where scans of them made 1,000
/// checks among 30,000 distant plates 50 times slower (commit 2646b2931):
/// each check of a pad against its net's line beside it looks two up, the
/// two shapes' (`same_space`), and the pad's fill looks up as few, whatever
/// the plates.
#[test]
fn the_notch_checks_look_each_shape_up_once_among_any_plates() {
    let gf = gf();
    let far = (0..30_000).map(|i| {
        let x = 100_000 + 10 * i;
        // A space under m3's, so that the plates widen no reach.
        (("m3".to_string(), r(x, 100_000, x + 5, 100_005)), 1)
    });
    let crowded = Room {
        capacitor_bases: Bases::new(far),
        ..room(BOX)
    };
    let metal: Vec<Rect> = [line(), beside(), bar(), pad()]
        .iter()
        .map(|k| k.rect)
        .collect();
    let before = relaxed_room::base_lookups();
    for _ in 0..1000 {
        let found = notched(&gf, &crowded, pad().metal(), beside().metal(), &metal);
        assert_eq!(found, Ok(true));
    }
    assert_eq!(relaxed_room::base_lookups() - before, 2000);
    let shapes = [line(), beside(), bar()];
    let fill = |room: &Room| {
        let before = relaxed_room::base_lookups();
        let found = fill_of(room, &[pad()], &shapes);
        (found, relaxed_room::base_lookups() - before)
    };
    let (alone, lookups) = fill(&room(BOX));
    assert_eq!(fill(&crowded), (alone, lookups));
}

#[test]
fn a_fills_plate_reason_comes_after_its_gate() {
    // The old relaxed_rules_test.py's
    // GrownPlateTest.test_a_fills_plate_reason_comes_after_its_gate, ported
    // (E-1a): a notch fill of the plate's net between a pad and more
    // of its net below a gf180mcuD MIM unit's plate, within the space of
    // the plate as its decks grow it, and over a transistor's gate: it goes
    // without for the gate, which the G13 decision orders before the
    // plate's space; with no gate there, for the plate.
    let gf = gf();
    let top = s("capm", 0, -1000, 5000, 4000, "top");
    let plate = s("m4", -600, -1600, 5600, 4600, "a");
    let line = s("m4", -140, -3300, 140, -2110, "a");
    let beside = s("m4", 380, -3300, 660, -2110, "a");
    let bar = s("m4", -140, -3300, 660, -3000, "a");
    let pad = s("m4", -200, -2490, 200, -2110, "a");
    let poly = s("poly", 260, -2450, 320, -2150, "g");
    let diff = s("diff", 220, -2360, 360, -2240, "");
    for (gate, why) in [
        (
            vec![poly, diff],
            ", whose fill would stand over a transistor's gate",
        ),
        (
            vec![],
            ", whose fill would stand within the MIM plate's space",
        ),
    ] {
        let mut shapes = vec![
            top.clone(),
            plate.clone(),
            line.clone(),
            beside.clone(),
            bar.clone(),
        ];
        shapes.extend(gate);
        let viewed: Vec<spacing::Shape> = (shapes.iter())
            .map(|k| spacing::Shape {
                layer: &k.layer,
                rect: k.rect,
                net: &k.net,
            })
            .collect();
        let mut room = room(r(-5000, -5000, 12000, 10000));
        room.deck_plates = spacing::deck_plates(&gf, &viewed)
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
            .collect::<Vec<_>>()
            .into();
        assert_eq!(
            fill_of(&room, std::slice::from_ref(&pad), &shapes),
            (vec![], why.to_string()),
            "{why}"
        );
    }
}

#[test]
fn a_room_reads_least_rows_when_it_is_made() {
    // LeastRowsTest.test_a_room_reads_least_rows_when_it_is_made: a poly
    // pad 100 nm from diffusion stands nearer than the 110 nm at which the
    // layout draws poly from it (`Tech.drawn_space`), but not than the
    // least, where a block keeps the rows' poly at the least
    // (`least_rows`). A room holds the least rows that it is made with
    // (`Room.least`, which the drawing program gives each room from the
    // layout's option), so a change after reaches no room made before it,
    // and a room made after reads it (commit 2646b2931).
    let gf = gf();
    let pad = s("poly", -210, -180, 210, 180, "a");
    let near = near(&[
        s("poly", -140, -1000, 140, 170, "a"),
        s("diff", 310, -200, 600, 200, ""),
    ]);
    let bbox = r(-2000, -2000, 2000, 2000);
    let before = room(bbox);
    assert_eq!(poly_blocked(&gf, &before, pad.metal(), &near), Ok(true));
    let least = tech::LeastRows::of(["poly"]);
    assert_eq!(poly_blocked(&gf, &before, pad.metal(), &near), Ok(true));
    let after = Room {
        least,
        ..room(bbox)
    };
    assert_eq!(poly_blocked(&gf, &after, pad.metal(), &near), Ok(false));
}

#[test]
fn a_fill_that_would_stand_too_near_diffusion_isnt_drawn() {
    // A pad on a's poly line, 220 nm from more of a's poly that the line
    // joins below, under poly's 240: the gap is a notch, which a fill would
    // close; but diffusion 100 nm above the fill, nearer than the 110 nm at
    // which the layout draws poly from it, keeps the fill out, and the
    // words say so (the old relaxed_rules_test.py's `WordsTest` held `FILL_COMP`'s
    // text; commit 4083ff6ed).
    let poly = |x0, y0, x1, y1| s("poly", x0, y0, x1, y1, "a");
    let shapes = [
        poly(-140, -2000, 140, 2000),
        poly(420, -2000, 700, 2000),
        poly(-140, -2300, 700, -2000),
        poly(-200, -200, 200, 200),
    ];
    let pad = shapes[3].clone();
    let (fills, why) = fill_of(&room(BOX), std::slice::from_ref(&pad), &shapes);
    assert!(why.is_empty(), "{why}");
    assert!(!fills.is_empty());
    let diff = s("diff", 250, 300, 400, 500, "");
    let near_diff = [shapes.to_vec(), vec![diff]].concat();
    let (fills, why) = fill_of(&room(BOX), std::slice::from_ref(&pad), &near_diff);
    assert_eq!(
        (fills, why.as_str()),
        (vec![], ", whose fill would stand too near diffusion")
    );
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

/// The old relaxed_rules_test.py's `LandingReadsTest`'s array: a MIM
/// capacitor's cuts, 100 by 100, between its plates, the m5 plate enclosing
/// the corner cut by m5's least end enclosure of capm_via, 60 nm, on the
/// left and below; the corner cut first.
fn capacitor_array() -> Vec<Kept> {
    let (pitch, far) = (760, 100 * 760);
    let mut shapes: Vec<Kept> = (0..far)
        .step_by(pitch as usize)
        .flat_map(|x| {
            (0..far)
                .step_by(pitch as usize)
                .map(move |y| s("capm_via", x, y, x + 260, y + 260, "top"))
        })
        .collect();
    shapes.push(s("capm", -1000, -1000, far, far, "top"));
    shapes.push(s("m5", -60, -60, far, far, "top"));
    shapes
}

#[test]
fn a_capacitors_corner_cut_takes_an_enclosures_pad_and_no_end_pad() {
    // The answers of the old relaxed_rules_test.py's
    // `LandingReadsTest.test_the_end_pads_at_a_capacitors_cut_read_no_shape`
    // and `test_the_enclosures_at_a_capacitors_cut_read_each_shape_once`,
    // whose counts of the shapes read were the bindings', which went with
    // them (E-3; relaxed_pads_tests.rs's
    // `a_capacitors_cuts_read_its_plates_alone` holds the crates' reads):
    // gf180mcuD's end-pad guideline names no conductor at capm_via, so the
    // end pads' reading at the corner cut finds none; the enclosures'
    // reads the cut's net on its conductors, the plates, and the m5 plate
    // encloses the cut by m5's least end enclosure, short of the relaxed
    // figure, so that it takes a pad, as the old Python drew.
    let gf = gf();
    assert!(gf.end_pad_layers("capm_via").expect("an answer").is_empty());
    let shapes = capacitor_array();
    assert_eq!(shapes.len(), 10_002);
    let metal: Vec<Metal<'_>> = shapes.iter().map(Kept::metal).collect();
    let cut = shapes[0].metal();
    assert_eq!(end_pad_candidates(&gf, cut, &metal).expect("an answer"), []);
    assert_eq!(
        enclosure_candidates(&gf, cut, &metal).expect("an answer"),
        [(
            "m5".to_string(),
            r(-60, -60, 76000, 76000),
            r(-90, -85, 350, 355)
        )]
    );
}

#[test]
fn sky130a_reads_no_relaxed_enclosure() {
    // The answer of the old relaxed_rules_test.py's
    // `LandingReadsTest.test_no_relaxed_enclosure_reads_no_shape`, whose
    // count of the shapes read was the bindings' (E-3): sky130A gives no
    // relaxed enclosure, so its enclosures' reading at a via1 cut finds
    // none, though m1 lands on the cut.
    let sky = sky();
    assert!(
        sky.relaxed_enclosure("m1", "via1")
            .expect("an answer")
            .is_none()
    );
    let cut = s("via1", -75, -75, 75, 75, "a");
    let line = s("m1", -200, -1000, 200, 1000, "a");
    let found = enclosure_candidates(&sky, cut.metal(), &[line.metal(), cut.metal()]);
    assert_eq!(found.expect("an answer"), []);
}

/// A pad's notch fill that would stand within a wide piece's wide-metal space
/// is refused with `FILL_WIDE_STUB_SPACE`, after every other blocker.
#[test]
fn wide_metal_stub_space_stops_a_pads_notch_fill() {
    let plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let upper = s("m5", -1_000, 6_000, 0, 6_500, "p");
    let lower = s("m5", -1_000, 4_400, 0, 5_000, "p");
    let q_ok = s("m5", -2_180, 5_500, -1_580, 5_900, "q");
    let q_tight = s("m5", -2_170, 5_650, -1_570, 5_950, "q");
    let pad = s("m5", -980, 5_000, 0, 5_600, "p");
    // `pad` (-980, 5000)-(0, 5600) touches `plate` and leaves a 400 nm notch up
    // to `upper` (y = 6000) across x = -980..0. Its fill (-980, 5600)-(0, 6000)
    // attaches to `p`'s wide plate and stands 590 nm from `q_tight` (-1570),
    // under m5's 600 nm MT.2b wide-metal space (though above 506 nm relaxed
    // m5 space), and 600 nm from `q_ok` (-1580).
    let tight = vec![plate.clone(), upper.clone(), lower.clone(), q_tight];
    let wide_tight = Room {
        wide_metal: tight.clone().into(),
        ..room(r(-5_000, -5_000, 15_000, 15_000))
    };
    assert_eq!(
        fill_of(&wide_tight, std::slice::from_ref(&pad), &tight),
        (vec![], FILL_WIDE_STUB_SPACE.to_string())
    );
    let ok = vec![plate, upper, lower, q_ok];
    let wide_ok = Room {
        wide_metal: ok.clone().into(),
        ..room(r(-5_000, -5_000, 15_000, 15_000))
    };
    let (fills, why) = fill_of(&wide_ok, &[pad], &ok);
    assert_eq!(why, "");
    assert_eq!(fills, vec![strip("m5", r(-980, 5_600, 0, 6_000), "p")]);

    // In a multi-net fill proposal, `FILL_WIDE_STUB_SPACE` on an earlier-sorting
    // net ("a") does not mask an ordinary `FILL_ROOM` blocker on a later net ("b").
    let plate_a = s("m5", 0, 0, 12_000, 12_000, "a");
    let upper_a = s("m5", -1_000, 6_000, 0, 6_500, "a");
    let lower_a = s("m5", -1_000, 4_400, 0, 5_000, "a");
    let q_tight_a = s("m5", -2_170, 5_650, -1_570, 5_950, "q");
    let pad_a = s("m5", -980, 5_000, 0, 5_600, "a");
    // Net "b" sits far away with a notch whose fill overlaps net "c" (FILL_ROOM).
    let upper_b = s("m5", 20_000, 6_000, 21_000, 6_500, "b");
    let lower_b = s("m5", 20_000, 4_400, 21_000, 5_000, "b");
    let spine_b = s("m5", 20_500, 4_400, 21_000, 6_500, "b");
    let blocker_c = s("m5", 19_800, 5_650, 20_200, 5_950, "c");
    let pad_b = s("m5", 20_000, 5_000, 20_500, 5_600, "b");
    let multi = vec![
        plate_a, upper_a, lower_a, q_tight_a, upper_b, lower_b, spine_b, blocker_c,
    ];
    let multi_room = Room {
        wide_metal: multi.clone().into(),
        ..room(r(-5_000, -5_000, 25_000, 15_000))
    };
    assert_eq!(
        fill_of(&multi_room, &[pad_a, pad_b], &multi),
        (vec![], FILL_ROOM.to_string())
    );

    // Even when net "a"'s fill is the ONLY fill that collides with another
    // net's proposed pad, retaining deferred fills through cross-net checks
    // reports `FILL_ROOM` rather than letting `FILL_WIDE_STUB_SPACE` hide it.
    let cross_plate = s("m5", 0, 0, 12_000, 12_000, "a");
    let cross_upper = s("m5", -1_000, 6_000, 0, 6_500, "a");
    let cross_lower = s("m5", -1_000, 4_400, 0, 5_000, "a");
    let cross_q = s("m5", -2_170, 5_650, -1_570, 5_950, "q");
    let cross_pad_a = s("m5", -980, 5_000, 0, 5_600, "a");
    // Net "b"'s proposed pad sits inside the normal spacing of net "a"'s
    // notch fill (-980, 5600)..(0, 6000), causing a cross-net `FILL_ROOM`.
    let cross_pad_b = s("m5", -1_100, 5_650, -1_020, 5_950, "b");
    let cross_shapes = vec![cross_plate, cross_upper, cross_lower, cross_q];
    let cross_room = Room {
        wide_metal: cross_shapes.clone().into(),
        ..room(r(-5_000, -5_000, 15_000, 15_000))
    };
    assert_eq!(
        fill_of(&cross_room, &[cross_pad_a, cross_pad_b], &cross_shapes),
        (vec![], FILL_ROOM.to_string())
    );
}
