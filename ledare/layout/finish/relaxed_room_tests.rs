// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The room's answers on gf180mcuD's and sky130A's rules, each the old
//! relaxed_rules.py's on the same shapes before its port (scratch's
//! generator ran it on these cases); the old relaxed_rules_test.py tested the passes
//! that read the room through `_core`.

use buffa::Message;
use pdk_rust_proto::ledare::Pdk;

use super::*;

fn tech(name: &str) -> Tech {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = std::env::var(name).expect("the descriptor's rlocation path");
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

fn near(shapes: Vec<Kept>) -> Near {
    let mut near = Near::new();
    for shape in shapes {
        near.add(shape);
    }
    near
}

/// Each stop that `blocker` names, one a case, on a line of gf180mcuD's m2
/// (or sky130A's m1) widened by its relaxed figure: (PDK, room, shapes
/// near, line, strips, clearance, same_net, the old Python's words).
#[test]
fn an_addition_is_stopped_by_the_first_stop_in_the_old_words() {
    let gf = tech("GF180MCUD");
    let sky = tech("SKY130A");
    let cases = vec![
        // no addition
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![],
            310,
            true,
            "no addition",
        ),
        // a gate kept off
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![KeepOff {
                    rect: r(5300, 5000, 5400, 5100),
                    nets: vec![],
                }],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "a matched gate that this metal keeps off",
        ),
        // a gate kept off but for the line's net
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![KeepOff {
                    rect: r(5300, 5000, 5400, 5100),
                    nets: vec!["a".into(), "z".into()],
                }],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "",
        ),
        // the cell's box
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 19720, 2000, 20000, 12000, "a"),
            vec![r(20000, 2000, 20030, 12000)],
            310,
            true,
            "the cell's box",
        ),
        // the margin at an abutting edge
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![Side::Right],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 19640, 2000, 19920, 12000, "a"),
            vec![r(19920, 2000, 19950, 12000)],
            310,
            true,
            "the margin at an abutting edge",
        ),
        // the margin at an abutting edge that a shape lets reach
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![Side::Right],
                allowed: vec![(Side::Right, vec![s("m2", 18000, 1000, 20000, 13000, "a")])],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 19640, 2000, 19920, 12000, "a"),
            vec![r(19920, 2000, 19950, 12000)],
            310,
            true,
            "",
        ),
        // pins of other nets, the first by net
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![
                    s("m2", 5300, 3000, 5400, 3100, "z"),
                    s("m2", 5300, 4000, 5400, 4100, "e"),
                    s("m2", 5300, 6000, 5400, 6100, "a"),
                    s("m1", 5300, 7000, 5400, 7100, "f"),
                ],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "e's pin",
        ),
        // another net's metal nearer than the clearance
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5590, 2000, 5870, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "b's m2",
        ),
        // another net's cut under the strip
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("via1", 5300, 5000, 5560, 5260, "c")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "c's via1",
        ),
        // of several, the first by net, then layer
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![
                s("via1", 5300, 5000, 5560, 5260, "c"),
                s("m2", 5590, 2000, 5870, 12000, "b"),
            ],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "b's m2",
        ),
        // a narrow corner with more of its net
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5280, 11900, 5910, 12600, "a")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "a narrow corner with more of a",
        ),
        // a notch in its net
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5410, 4000, 5690, 9000, "a")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "a notch in a",
        ),
        // a notch in its net, same nets aside
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5410, 4000, 5690, 9000, "a")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            false,
            "",
        ),
        // the spacing stated between two nets
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![(("a".into(), "b".into(), "m2".into()), 840)],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5630, 2000, 5910, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "the spacing stated between a and b",
        ),
        // the relaxed space between two nets
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5605, 2000, 5885, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            280,
            true,
            "b's m2",
        ),
        // the least space where an allow_min_space covers the pair
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![Relaxation {
                    kind: statements::Relaxed::AllowMinSpace,
                    nets: vec!["b".into()],
                    layers: vec![],
                    why: "why".into(),
                    at: vec![],
                }],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5605, 2000, 5885, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            280,
            true,
            "",
        ),
        // a capacitor's bottom plate's space
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::new(vec![(
                    ("m2".into(), r(5630, 2000, 5910, 12000)),
                    1200,
                )]),
                allow_min_space: vec![],
                deck_plates: DeckPlates::default(),
                plate_metal: PlateMetal::default(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m2", 5630, 2000, 5910, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            310,
            true,
            "b's m2",
        ),
        // the MIM plate's space, last
        (
            "GF180MCUD",
            Room {
                bbox: r(-5000, -5000, 12000, 10000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                checked_abutment: None,
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                allow_min_space: vec![],
                deck_plates: vec![Plate {
                    layer: "m4".into(),
                    space: 1200,
                    parts: vec![
                        (r(-600, -600, 5600, 5600), r(-1060, -1060, 6060, 6060)),
                        (r(5600, 2400, 6060, 2680), r(-1060, -1060, 6060, 6060)),
                    ],
                }]
                .into(),
                plate_metal: vec![
                    s("m4", -600, -600, 5600, 5600, "bot"),
                    s("m4", 5600, 2400, 6060, 2680, "bot"),
                ]
                .into(),
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![
                s("capm", 0, 0, 5000, 5000, "top"),
                s("m4", -600, -600, 5600, 5600, "bot"),
                s("m4", 5600, 2400, 6060, 2680, "bot"),
                s("m4", 7255, 2800, 7655, 4800, "o"),
            ],
            s("m4", 5600, 2400, 6060, 2680, "bot"),
            vec![r(5600, 2680, 6060, 2695)],
            280,
            true,
            "the MIM plate's space",
        ),
        // sky130A: another net's metal and cut
        (
            "SKY130A",
            Room {
                bbox: r(0, 0, 10000, 10000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![
                s("m1", 3300, 1000, 3440, 9000, "b"),
                s("mcon", 3200, 4000, 3370, 4170, "c"),
            ],
            s("m1", 3000, 1000, 3140, 9000, "a"),
            vec![r(3140, 1000, 3200, 9000)],
            200,
            true,
            "b's m1",
        ),
        // sky130A: wide metal of another net, 200 nm off, within its 280 nm
        (
            "SKY130A",
            Room {
                bbox: r(0, 0, 10000, 10000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m1", 1400, 0, 4400, 3000, "b")],
            s("m1", 1000, 1000, 1140, 9000, "a"),
            vec![r(1140, 1000, 1200, 9000)],
            140,
            true,
            "b's m1",
        ),
        // sky130A: narrow metal of another net, 200 nm off, beyond its 140 nm
        (
            "SKY130A",
            Room {
                bbox: r(0, 0, 10000, 10000),
                least: LeastRows::default(),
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
                wide_metal: WideMetal::default(),
                checked_sites: Vec::new(),
            },
            vec![s("m1", 1400, 0, 4390, 3000, "b")],
            s("m1", 1000, 1000, 1140, 9000, "a"),
            vec![r(1140, 1000, 1200, 9000)],
            140,
            true,
            "",
        ),
    ];
    for (pdk, room, shapes, line, strips, clearance, same_net, expected) in cases {
        let rules = if pdk == "GF180MCUD" { &gf } else { &sky };
        let found = blocker(
            rules,
            &room,
            line.metal(),
            &strips,
            &near(shapes),
            clearance,
            same_net,
        )
        .expect("an answer");
        assert_eq!(found, expected, "{pdk}: {line:?} {strips:?}");
    }
}

/// A room with a statement's separation of nets a and b on m2, a
/// capacitor's bottom plate's space on m4, and an `allow_min_space` of net b
/// on m2.
fn stated_room() -> Room {
    Room {
        bbox: r(0, 0, 20000, 20000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![(("a".into(), "b".into(), "m2".into()), 5000)],
        keep_off: vec![],
        capacitor_bases: Bases::new(vec![(("m4".into(), r(0, 0, 20000, 20000)), 1200)]),
        allow_min_space: vec![Relaxation {
            kind: statements::Relaxed::AllowMinSpace,
            nets: vec!["b".into()],
            layers: vec!["m2".into()],
            why: "why".into(),
            at: vec![],
        }],
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    }
}

#[test]
fn the_reach_is_the_most_that_stops_and_the_drawn_space_the_relaxed() {
    let room = stated_room();
    // (PDK, layer, the reach at clearances 0 and 7000, the drawn space
    // between a and b, a and c, a and itself, and no net and c), as the
    // old Python gave them.
    let expected = [
        ("GF180MCUD", "m1", [5000, 7000], [255, 255, 230, 230]),
        ("GF180MCUD", "m2", [5000, 7000], [280, 310, 280, 280]),
        ("GF180MCUD", "m3", [5000, 7000], [310, 310, 280, 280]),
        ("SKY130A", "m1", [5000, 7000], [140, 140, 140, 140]),
        ("SKY130A", "m2", [5000, 7000], [140, 140, 140, 140]),
        ("SKY130A", "m3", [5000, 7000], [300, 300, 300, 300]),
    ];
    for (pdk, layer, reaches, spaces) in expected {
        let rules = tech(pdk);
        for (clearance, nm) in [0, 7000].into_iter().zip(reaches) {
            assert_eq!(
                reach(&rules, &room, layer, clearance),
                Ok(nm),
                "{pdk} {layer}"
            );
        }
        for ((a, b), nm) in [("a", "b"), ("a", "c"), ("a", "a"), ("", "c")]
            .into_iter()
            .zip(spaces)
        {
            assert_eq!(
                drawn_space(&rules, &room, layer, a, b),
                Ok(nm),
                "{pdk} {layer} {a} {b}"
            );
        }
    }
}

/// gf180mcuD's MIM unit 5 um square, its bottom plate of net bot enclosing
/// the top plate by 0.6 um, with a leg right of it within the reach, as
/// the old relaxed_rules_test.py's GrownPlateTest draws it: the plate as its decks
/// grow it, and the metal on and near it, as the old `grown_plates` read
/// them; and the shapes drawn, with another net's m4 up and right of the
/// leg.
fn plate() -> (Room, Near) {
    let room = Room {
        bbox: r(-5000, -5000, 12000, 10000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: vec![Plate {
            layer: "m4".into(),
            space: 1200,
            parts: vec![
                (r(-600, -600, 5600, 5600), r(-1060, -1060, 6060, 6060)),
                (r(5600, 2400, 6060, 2680), r(-1060, -1060, 6060, 6060)),
            ],
        }]
        .into(),
        plate_metal: vec![
            s("m4", -600, -600, 5600, 5600, "bot"),
            s("m4", 5600, 2400, 6060, 2680, "bot"),
        ]
        .into(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    };
    let drawn = near(vec![
        s("capm", 0, 0, 5000, 5000, "top"),
        s("m4", -600, -600, 5600, 5600, "bot"),
        s("m4", 5600, 2400, 6060, 2680, "bot"),
        s("m4", 7255, 2800, 7655, 4800, "o"),
    ]);
    (room, drawn)
}

#[test]
fn metal_that_grows_the_plate_within_another_nets_space_is_near_it() {
    let gf = tech("GF180MCUD");
    let (room, drawn) = plate();
    // The leg widened 15 nm up stands 1199.6 nm from the other net's m4,
    // corner to corner; 10 nm up, 1200.2 nm; the rest stand far from it.
    for (rects, expected) in [
        (vec![r(5600, 2680, 6060, 2695)], true),
        (vec![r(5600, 2680, 6060, 2690)], false),
        (vec![r(8000, 0, 8300, 3000)], false),
        (vec![r(-3000, 1000, -2000, 1100)], false),
    ] {
        assert_eq!(
            near_plate(&gf, &room, "m4", &rects, &drawn),
            Ok(expected),
            "{rects:?}"
        );
    }
}

#[test]
fn additions_that_break_the_plates_space_go_with_their_alikes() {
    let gf = tech("GF180MCUD");
    let (room, _) = plate();
    let m = |layer: &'static str, rect: Rect, net: &'static str| Metal { layer, rect, net };
    let up = r(5600, 2680, 6060, 2695);
    let toward = r(7200, 2800, 7255, 4800);
    // Each pair that breaks it owes both; an addition of the same layer and
    // rectangle as one goes with it; one of another layer, or far, doesn't.
    for (added, expected) in [
        (vec![m("m4", up, "bot"), m("m4", toward, "o")], vec![0, 1]),
        (
            vec![
                m("m4", toward, "o"),
                m("m4", up, "bot"),
                m("m4", up, "bot"),
                m("m3", up, "x"),
            ],
            vec![0, 1, 2],
        ),
        (vec![m("m4", r(9000, 0, 9300, 300), "q")], vec![]),
    ] {
        assert_eq!(plate_breaks(&gf, &room, &added), Ok(expected), "{added:?}");
    }
}

#[test]
fn near_reads_the_squares_that_pythons_floor_division_gives() {
    let index = near(vec![
        s("m1", -4100, -10, -3900, 10, "a"),
        s("m1", 100, 100, 200, 200, "b"),
        s("m2", -50, -50, 50, 50, "c"),
        s("m1", 3999, 0, 4001, 1, "d"),
        s("m1", -2001, 0, -2000, 1, "e"),
    ]);
    assert_eq!(index.indices(&["m1"], &r(0, 0, 1, 1), 0), vec![1]);
    assert_eq!(
        index.indices(&["m1"], &r(0, 0, 1, 1), 2001),
        vec![0, 1, 3, 4]
    );
    assert_eq!(
        index.indices(&["m2", "m1"], &r(0, 0, 1, 1), 2001),
        vec![0, 1, 2, 3, 4]
    );
    // x = -2001 is in the square from -4000, as -2001 // 2000 is -2, where
    // a division that truncated would give -1 and leave it out.
    assert_eq!(
        index.indices(&["m1"], &r(-4100, 0, -4000, 1), 0),
        vec![0, 4]
    );
    assert_eq!(
        index.indices(&["m3"], &r(0, 0, 1, 1), 5000),
        Vec::<usize>::new()
    );
    let names: Vec<&str> = index
        .near(&["m1"], &r(-4100, 0, -4000, 1), 0)
        .into_iter()
        .map(|s| s.net.as_str())
        .collect();
    assert_eq!(names, ["a", "e"]);
}

/// A reach past 64 bits, as a space and an addition's sum may be, reads
/// every shape of the layers, as Python's loop over its squares would have,
/// in the squares that hold shapes alone, where Python's read each of the
/// reach's; a reach below 0 reads none of a rectangle's own square's
/// neighbours. Distances past 64 bits compare exactly, as Python's ints do.
#[test]
fn a_reach_and_a_distance_past_64_bits_are_pythons_ints() {
    let index = near(vec![
        s("m1", -1_000_000, 0, -999_990, 10, "a"),
        s("m1", 999_990, 0, 1_000_000, 10, "b"),
        s("m2", 0, 0, 10, 10, "c"),
    ]);
    let past = i128::from(i64::MAX) + 1000;
    assert_eq!(index.indices(&["m1"], &r(0, 0, 1, 1), past), vec![0, 1]);
    assert_eq!(
        index.indices(&["m1"], &r(0, 0, 1, 1), i128::MAX),
        vec![0, 1]
    );
    assert_eq!(
        index.indices(&["m2"], &r(4000, 0, 4001, 1), -1),
        Vec::<usize>::new()
    );
    assert!(
        Near::new()
            .indices(&["m1"], &r(0, 0, 1, 1), past)
            .is_empty()
    );
    let most = u128::from(u64::MAX);
    assert!(!nearer(most, 0, i128::from(u64::MAX)));
    assert!(nearer(most - 1, 0, i128::from(u64::MAX)));
    assert!(!nearer(most, most, i128::from(u64::MAX) * 1414 / 1000));
    assert!(nearer(most, most, i128::from(u64::MAX) * 1415 / 1000));
    assert!(closer(
        &r(0, 0, 1, 1),
        &r(i64::MAX - 1, 0, i64::MAX, 1),
        past
    ));
    assert_eq!(squared(most, most), (1, u128::MAX - (1 << 66) + 3));
}

/// A query reads no more squares than its layers have shapes in, where it
/// covers more: two small shapes a kilometre apart, a reach past them all,
/// read two squares, not the half a million between them, and give what
/// reading every square would (commit 1f33ff9c9's check of 4a's `Near`).
#[test]
fn a_wide_query_over_far_apart_shapes_reads_only_their_squares() {
    let index = near(vec![
        s("m1", -500_000_000, 0, -499_999_990, 10, "a"),
        s("m1", 499_999_000, 0, 499_999_010, 10, "b"),
        s("m2", 0, 0, 10, 10, "c"),
    ]);
    let reach = i128::from(i64::MAX) + 1000;
    VISITS.with(|visits| visits.set(0));
    assert_eq!(index.indices(&["m1"], &r(0, 0, 1, 1), reach), vec![0, 1]);
    // Their one row, and its two occupied squares.
    assert_eq!(VISITS.with(std::cell::Cell::get), 3);
    // A narrow query covers fewer squares than hold shapes, and reads them.
    VISITS.with(|visits| visits.set(0));
    assert_eq!(
        index.indices(&["m1"], &r(499_999_000, 0, 499_999_010, 10), 0),
        vec![1]
    );
    assert_eq!(VISITS.with(std::cell::Cell::get), 1);
}

/// A comb of 10,000 occupied squares, two rows of shapes 2 um apart, 18 um
/// from each other: 10,000 queries across the whole comb, each over three
/// of the rows between, which hold none, read no square. Each covers
/// 15,000 squares, more than are occupied, where the old index read every
/// one of the layer's occupied squares, 100 million in all (commit 05a9f3efe's
/// review; its re-check). One on a row of teeth reads that row and its
/// 5,000 squares, and gives their shapes.
#[test]
fn a_wide_query_over_empty_rows_reads_no_square() {
    let teeth = 5000;
    let mut shapes = Vec::new();
    for row in [0, 18_000] {
        for i in 0..teeth {
            shapes.push(s("m1", 2000 * i, row, 2000 * i + 10, row + 10, "a"));
        }
    }
    let index = near(shapes);
    let across = |y0: i64, y1: i64| r(0, y0, 2000 * teeth, y1);
    VISITS.with(|visits| visits.set(0));
    for query in 0..10_000 {
        // Rows k to k + 2 of the empty rows 1 to 8.
        let y = 2000 * (1 + query % 6) + 5;
        assert_eq!(
            index.indices(&["m1"], &across(y, y + 4000), 0),
            Vec::<usize>::new()
        );
    }
    assert_eq!(VISITS.with(std::cell::Cell::get), 0);
    VISITS.with(|visits| visits.set(0));
    let found = index.indices(&["m1"], &across(0, 10), 0);
    assert_eq!(found, (0..teeth as usize).collect::<Vec<_>>());
    // The row, and each of its occupied squares.
    assert_eq!(VISITS.with(std::cell::Cell::get), 1 + teeth as usize);
}

/// A placed piece 40 cm square beside a small one: the vast one is kept
/// apart, filling no square, and found by a query whose squares meet its
/// own, as the squares that it would have filled gave it, where filing it
/// in them filled 40 billion (commit 6ccc798ba); a query far from it and
/// one inverted across squares, which reads none, find neither.
#[test]
fn a_vast_shape_fills_no_square() {
    let vast = s(
        "m1",
        -200_000_000,
        -200_000_000,
        200_000_000,
        200_000_000,
        "a",
    );
    let small = s("m1", 0, 0, 100, 100, "a");
    let index = near(vec![vast, small]);
    assert_eq!(index.bins.len(), 1);
    let (found, inspected) = index.inspected(&["m1"], &r(10, 10, 20, 20), 0);
    assert_eq!((found, inspected), (vec![0, 1], 2));
    let (found, _) = index.inspected(&["m1"], &r(300_000_000, 0, 300_000_100, 100), 0);
    assert!(found.is_empty());
    let (found, _) = index.inspected(&["m1"], &r(5000, 5000, 10, 10), 0);
    assert!(found.is_empty());
}

// The old relaxed_rules_test.py's `GrownPlateTest`'s cases of `_plate_breaks`,
// ported (E-1a): the additions that a MIM capacitor's space between its
// bottom plate, as its decks grow it, and the other metal of its layer owes
// itself to, by the crate's `plate_breaks`, on a gf180mcuD unit 5 um
// square, its bottom plate of net bot enclosing its top plate by 0.6 um.

/// The old relaxed_rules.py's `grown_plates`: the bottom plates of `shapes` as
/// their decks grow them (spacing.py's `deck_plates`, the crate
/// `spacing`'s), and the shapes on a plate's layer within its space of
/// one of its reaches, a room's `deck_plates` and `plate_metal`.
fn grown_plates(tech: &Tech, shapes: &[Kept]) -> (Vec<Plate>, Vec<Kept>) {
    let viewed: Vec<spacing::Shape> = (shapes.iter())
        .map(|s| spacing::Shape {
            layer: &s.layer,
            rect: s.rect,
            net: &s.net,
        })
        .collect();
    let plates: Vec<Plate> = spacing::deck_plates(tech, &viewed)
        .into_iter()
        .map(|p| Plate {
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
        for reach in plate.reaches() {
            let grown = r(
                reach.x0 - plate.space,
                reach.y0 - plate.space,
                reach.x1 + plate.space,
                reach.y1 + plate.space,
            );
            reaches.push((plate.layer.clone(), grown));
        }
    }
    let metal = (shapes.iter())
        .filter(|s| {
            reaches
                .iter()
                .any(|(l, w)| s.layer == *l && s.rect.overlaps(w))
        })
        .cloned()
        .collect();
    (plates, metal)
}

/// A room of the box that the old relaxed_rules_test.py's `BOX` is, and of the
/// plates that `shapes` grow.
fn room_of_plates(tech: &Tech, shapes: &[Kept]) -> Room {
    let (deck_plates, plate_metal) = grown_plates(tech, shapes);
    Room {
        bbox: r(-3000, -3000, 3000, 3000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: deck_plates.into(),
        plate_metal: plate_metal.into(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    }
}

/// The plate's top and bottom plates.
fn unit() -> [Kept; 2] {
    [
        s("capm", 0, 0, 5000, 5000, "top"),
        s("m4", -600, -600, 5600, 5600, "bot"),
    ]
}

fn metal(k: &Kept) -> Metal<'_> {
    Metal {
        layer: &k.layer,
        rect: k.rect,
        net: &k.net,
    }
}

/// The additions that `room` withholds of `added`, by their places.
fn breaks(tech: &Tech, room: &Room, added: &[&Kept]) -> Vec<usize> {
    let given: Vec<Metal<'_>> = added.iter().map(|k| metal(k)).collect();
    plate_breaks(tech, room, &given).expect("an answer")
}

/// Every order of `0..n`.
fn orders(n: usize) -> Vec<Vec<usize>> {
    if n == 0 {
        return vec![vec![]];
    }
    let mut found = Vec::new();
    for rest in orders(n - 1) {
        for at in 0..=rest.len() {
            let mut order = rest.clone();
            order.insert(at, n - 1);
            found.push(order);
        }
    }
    found
}

#[test]
fn the_plate_grows_through_one_addition_into_another() {
    // GrownPlateTest.test_the_plate_grows_through_one_addition_into_another:
    // three additions beside a unit's plate, within the reach: x touches
    // the plate, y touches x alone, and z, of another net, stands 1.18 um
    // from y and 1.38 um from x. x and y keep the space together, and so do
    // x and z; y without x is metal 0.2 um from the plate that nothing
    // joins to it. The three together break it.
    let gf = tech("GF180MCUD");
    let room = room_of_plates(&gf, &unit());
    let x = s("m4", 5600, 2400, 5800, 2680, "bot");
    let y = s("m4", 5800, 2400, 6000, 2680, "bot");
    let z = s("m4", 7180, 2400, 7460, 2680, "z");
    assert_eq!(breaks(&gf, &room, &[&x, &y]), Vec::<usize>::new());
    assert_eq!(breaks(&gf, &room, &[&x, &z]), Vec::<usize>::new());
    assert_eq!(breaks(&gf, &room, &[&y]), [0]);
    assert_eq!(breaks(&gf, &room, &[&x, &y, &z]), [0, 1, 2]);
}

#[test]
fn a_region_owes_the_fewest_additions_on_any_path() {
    // GrownPlateTest.test_a_region_owes_the_fewest_additions_on_any_path:
    // r, within the reach, reaches the plate through a and then b, or
    // through c alone, and another net's metal drawn before, z, stands
    // 1.18 um from it: r owes c and itself, the fewest, which go without,
    // whatever the order of the additions.
    let gf = tech("GF180MCUD");
    let z = s("m4", 7220, 2280, 7500, 2560, "z");
    let [top, plate] = unit();
    let room = room_of_plates(&gf, &[top, plate, z]);
    let named = [
        ("a", s("m4", 5600, 2000, 5800, 2280, "bot")),
        ("b", s("m4", 5800, 2000, 6000, 2280, "bot")),
        ("c", s("m4", 5600, 2280, 5800, 2560, "bot")),
        ("r", s("m4", 5800, 2280, 6040, 2560, "bot")),
    ];
    for order in orders(named.len()) {
        let added: Vec<&Kept> = order.iter().map(|&i| &named[i].1).collect();
        let mut withheld: Vec<&str> = (breaks(&gf, &room, &added).into_iter())
            .map(|i| named[order[i]].0)
            .collect();
        withheld.sort();
        assert_eq!(withheld, ["c", "r"], "{order:?}");
    }
}

#[test]
fn coincident_additions_go_without_together() {
    // GrownPlateTest.test_coincident_additions_go_without_together: two
    // additions of one rectangle, x and its twin, each a bridge from the
    // plate to y, drawn before, which z, drawn before too, stands 1.18 um
    // from, and another addition w on the plate's other side: both bridges
    // go without, and w keeps its room, whatever the order.
    let gf = tech("GF180MCUD");
    let [top, plate] = unit();
    let y = s("m4", 5800, 2400, 6000, 2680, "bot");
    let z = s("m4", 7180, 2400, 7460, 2680, "z");
    let room = room_of_plates(&gf, &[top, plate, y, z]);
    let named = [
        ("x", s("m4", 5600, 2400, 5800, 2680, "bot")),
        ("twin", s("m4", 5600, 2400, 5800, 2680, "bot")),
        ("w", s("m4", -800, 2400, -600, 2680, "bot")),
    ];
    for order in orders(named.len()) {
        let added: Vec<&Kept> = order.iter().map(|&i| &named[i].1).collect();
        let mut withheld: Vec<&str> = (breaks(&gf, &room, &added).into_iter())
            .map(|i| named[order[i]].0)
            .collect();
        withheld.sort();
        assert_eq!(withheld, ["twin", "x"], "{order:?}");
    }
}

#[test]
fn what_is_withheld_owes_nothing_to_the_additions_order() {
    // GrownPlateTest.test_what_is_withheld_owes_nothing_to_the_additions_order:
    // the three additions of `test_the_plate_grows_through_one_addition_into_another`,
    // in every order: all three are withheld each time.
    let gf = tech("GF180MCUD");
    let room = room_of_plates(&gf, &unit());
    let given = [
        s("m4", 5600, 2400, 5800, 2680, "bot"),
        s("m4", 5800, 2400, 6000, 2680, "bot"),
        s("m4", 7180, 2400, 7460, 2680, "z"),
    ];
    for order in orders(given.len()) {
        let added: Vec<&Kept> = order.iter().map(|&i| &given[i]).collect();
        assert_eq!(breaks(&gf, &room, &added), [0, 1, 2], "{order:?}");
    }
}

#[test]
fn an_addition_grows_the_plate_through_metal_drawn_before() {
    // GrownPlateTest.test_an_addition_grows_the_plate_through_metal_drawn_before:
    // y, drawn before, touches x alone, and z, drawn before too, as an
    // earlier pass's strip would be, stands 1.18 um from y: adding x, which
    // touches the plate, grows the plate through y, and z then stands
    // within its space. Where y touches the plate itself, the same z stood
    // within its space before G13, which is the deck's to find: an addition
    // elsewhere is withheld for none of it.
    let gf = tech("GF180MCUD");
    let [top, plate] = unit();
    let x = s("m4", 5600, 2400, 5800, 2680, "bot");
    let y = s("m4", 5800, 2400, 6000, 2680, "bot");
    let mut z = s("m4", 7180, 2400, 7460, 2680, "z");
    z.relaxed_strip = true;
    let room = room_of_plates(&gf, &[top.clone(), plate.clone(), y, z.clone()]);
    assert_eq!(breaks(&gf, &room, &[&x]), [0]);
    let touching = s("m4", 5600, 2400, 6000, 2680, "bot");
    let elsewhere = s("m4", -800, 2400, -600, 2680, "bot");
    let room = room_of_plates(&gf, &[top, plate, touching, z]);
    assert_eq!(breaks(&gf, &room, &[&elsewhere]), Vec::<usize>::new());
}

#[test]
fn a_plates_reaches_are_each_once_in_the_order_of_its_parts() {
    // `Plate::reaches`, which relaxed_widths_tests.rs's and
    // relaxed_pads_tests.rs's ports of GrownPlateTest copy, outside its
    // crate, as the Python's `dict.fromkeys` gave them (commit 4d7a17b7b):
    // a reach that two parts share comes once, where its first part has
    // it, and distinct reaches each in their part's order.
    let (a, b, c) = (
        Rect::new(0, 0, 10, 10),
        Rect::new(20, 0, 30, 10),
        Rect::new(40, 0, 50, 10),
    );
    // Each part's own rectangle is distinct from every reach and from the
    // other parts', so that reading the wrong one of the pair would fail.
    let plate = |reaches: &[Rect]| Plate {
        layer: "m5".into(),
        space: 1,
        parts: (reaches.iter().zip(0_i64..))
            .map(|(&reach, i)| (Rect::new(100 * i, 100, 100 * i + 5, 105), reach))
            .collect(),
    };
    assert_eq!(plate(&[b, a, b, c, a]).reaches(), [b, a, c]);
    assert_eq!(plate(&[c, b, a]).reaches(), [c, b, a]);
    assert_eq!(plate(&[]).reaches(), []);
}

/// [`near_plate`] as it read every plate, and every shape drawn near the
/// plates for each of their reaches: the reference that the plates' and
/// the metal's indices are held to, as it was but for reading the plates
/// as a slice.
fn near_plate_reading_every_plate(
    tech: &Tech,
    room: &Room,
    layer: &str,
    rects: &[Rect],
    near: &Near,
) -> Result<bool, Failure> {
    for plate in room.deck_plates.iter() {
        if plate.layer != layer {
            continue;
        }
        let space = plate.space;
        for reach in plate.reaches() {
            let regions: Vec<Rect> = plate
                .parts
                .iter()
                .filter(|(_, r)| *r == reach)
                .map(|(part, _)| *part)
                .collect();
            // The reach grown by the space where a shape of the layer asks
            // for it, as Python grew it for each such shape.
            let mut existing: Vec<Rect> = Vec::new();
            for s in room.plate_metal.iter().filter(|s| s.layer == layer) {
                if s.rect.overlaps(&grown(&reach, space)?) && !existing.contains(&s.rect) {
                    existing.push(s.rect);
                }
            }
            for s in near.near(&[layer], &reach, space) {
                if !existing.contains(&s.rect) {
                    existing.push(s.rect);
                }
            }
            let pool: Vec<(Rect, Option<usize>)> = rects
                .iter()
                .enumerate()
                .map(|(i, r)| (*r, Some(i)))
                .chain(existing.iter().map(|r| (*r, None)))
                .collect();
            let (grown_regions, grows) = grow(&reach, &regions, &pool, |i| (layer, rects[i]));
            if plate_pairs(
                &reach,
                space,
                tech.grid(),
                &pool,
                &grown_regions,
                &grows,
                |_| true,
            )? {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// A deterministic stream of numbers, for the plates, metal and additions
/// that a test generates.
struct Stream(u64);

impl Stream {
    /// The next number from 0 up to `n`, not `n`.
    fn below(&mut self, n: i64) -> i64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((self.0 >> 33) % u64::try_from(n).unwrap()).unwrap()
    }

    /// One of `items`.
    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[usize::try_from(self.below(i64::try_from(items.len()).unwrap())).unwrap()]
    }

    /// A rectangle about (`x`, `y`) of sides up to `most`, some of them of
    /// no width or height and some running backwards.
    fn rect(&mut self, x: i64, y: i64, most: i64) -> Rect {
        let side = |stream: &mut Stream| match stream.below(10) {
            0 => 0,
            1 => -1 - stream.below(300),
            _ => 1 + stream.below(most),
        };
        let (w, h) = (side(self), side(self));
        let (x0, y0) = (
            x + self.below(most) - most / 2,
            y + self.below(most) - most / 2,
        );
        Rect::new(x0, y0, x0 + w, y0 + h)
    }
}

/// A room of `plates` and `metal`, that and nothing else.
fn plates_room(plates: Vec<Plate>, metal: Vec<Kept>) -> Room {
    Room {
        bbox: r(-50_000, -50_000, 250_000, 250_000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        checked_abutment: None,
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: plates.into(),
        plate_metal: metal.into(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    }
}

#[test]
fn near_plate_finds_what_reading_every_plate_finds() {
    // Plates of m4 and m3, of a reach or two each, their parts mostly
    // within their reaches and some past them, some of no width and some
    // running backwards, at spaces of 1.2 and 0.6 um, 0 and below 0; the
    // metal drawn near them, of their parts and of others, on m4, m3 and
    // m2, and the shapes drawn, alike; and additions beside a part or
    // anywhere: each reading of each layer gives what reading every plate
    // gives, its refusal too.
    let gf = tech("GF180MCUD");
    let mut stream = Stream(7);
    let mut outcomes: BTreeMap<String, usize> = BTreeMap::new();
    for _ in 0..400 {
        let mut plates = Vec::new();
        let mut parts: Vec<Rect> = Vec::new();
        for _ in 0..stream.below(6) {
            let layer = stream.pick(&["m4", "m4", "m3"]);
            let space = stream.pick(&[1200, 1200, 1200, 600, 0, -1200]);
            let reaches: Vec<Rect> = (0..1 + stream.below(2))
                .map(|_| {
                    let (x, y) = (stream.below(16_000) - 8000, stream.below(16_000) - 8000);
                    stream.rect(x, y, 7000)
                })
                .collect();
            let mut held = Vec::new();
            for _ in 0..1 + stream.below(4) {
                let reach = stream.pick(&reaches);
                let part = if stream.below(5) > 0 && reach.x0 < reach.x1 && reach.y0 < reach.y1 {
                    let x0 = reach.x0 + stream.below(reach.x1 - reach.x0);
                    let y0 = reach.y0 + stream.below(reach.y1 - reach.y0);
                    let x1 = x0 + 1 + stream.below(reach.x1 - x0);
                    let y1 = y0 + 1 + stream.below(reach.y1 - y0);
                    Rect::new(x0, y0, x1, y1)
                } else {
                    stream.rect(reach.x0, reach.y0, 9000)
                };
                parts.push(part);
                held.push((part, reach));
            }
            plates.push(Plate {
                layer: layer.into(),
                space,
                parts: held,
            });
        }
        // About a part, where there is one, or anywhere.
        let about = |stream: &mut Stream, parts: &[Rect]| -> (i64, i64) {
            if parts.is_empty() || stream.below(3) == 0 {
                (stream.below(20_000) - 10_000, stream.below(20_000) - 10_000)
            } else {
                let p = stream.pick(parts);
                (stream.pick(&[p.x0, p.x1]), stream.pick(&[p.y0, p.y1]))
            }
        };
        let mut metal = Vec::new();
        for k in 0..stream.below(25) {
            let layer = stream.pick(&["m4", "m4", "m3", "m2"]);
            let rect = if !parts.is_empty() && stream.below(4) == 0 {
                stream.pick(&parts)
            } else {
                let (x, y) = about(&mut stream, &parts);
                stream.rect(x, y, 3000)
            };
            metal.push(Kept {
                layer: layer.into(),
                rect,
                net: format!("n{}", k % 3),
                relaxed_strip: false,
            });
        }
        let mut drawn = Near::new();
        for k in 0..stream.below(15) {
            let shape = if !metal.is_empty() && stream.below(2) == 0 {
                stream.pick(&(0..metal.len()).collect::<Vec<_>>())
            } else {
                usize::MAX
            };
            drawn.add(if shape == usize::MAX {
                let (x, y) = about(&mut stream, &parts);
                Kept {
                    layer: stream.pick(&["m4", "m3"]).into(),
                    rect: stream.rect(x, y, 3000),
                    net: format!("d{k}"),
                    relaxed_strip: false,
                }
            } else {
                metal[shape].clone()
            });
        }
        let rects: Vec<Rect> = (0..1 + stream.below(3))
            .map(|_| {
                let (x, y) = about(&mut stream, &parts);
                stream.rect(x, y, 2600)
            })
            .collect();
        let room = plates_room(plates, metal);
        for layer in ["m4", "m3", "m5"] {
            let found = near_plate(&gf, &room, layer, &rects, &drawn);
            let expected = near_plate_reading_every_plate(&gf, &room, layer, &rects, &drawn);
            assert_eq!(found, expected, "{layer} {rects:?} {room:?}");
            let outcome = match expected {
                Ok(near) => format!("{near}"),
                Err(failure) => format!("{failure:?}").chars().take(5).collect(),
            };
            *outcomes.entry(outcome).or_default() += 1;
        }
    }
    // Each answer, and each refusal, comes often.
    for outcome in ["true", "false", "Empty"] {
        assert!(
            outcomes.get(outcome).copied().unwrap_or(0) >= 20,
            "{outcomes:?}"
        );
    }
}

/// A plate of m4 at 1.2 um whose reach, 5 um square, holds one part, and
/// another part that runs past the reach to x = 7 um.
fn past_its_reach() -> (Room, Near) {
    let reach = r(0, 0, 5000, 5000);
    let parts = [r(1000, 1000, 4000, 4000), r(4000, 2000, 7000, 2500)];
    let room = plates_room(
        vec![Plate {
            layer: "m4".into(),
            space: 1200,
            parts: parts.iter().map(|&part| (part, reach)).collect(),
        }],
        parts
            .iter()
            .map(|p| s("m4", p.x0, p.y0, p.x1, p.y1, "bot"))
            .collect(),
    );
    let drawn = near(
        parts
            .iter()
            .map(|p| s("m4", p.x0, p.y0, p.x1, p.y1, "bot"))
            .collect(),
    );
    (room, drawn)
}

#[test]
fn near_plate_reads_the_bounds_of_a_reach_and_its_parts_at_the_space() {
    // An addition right of the part that runs past the reach stands
    // within the space of the plate 1 nm nearer than the space, and not at
    // the space, across and corner to corner, though it stands far from
    // the reach itself; one below the part's end likewise; one on the part
    // outside the reach faces the plate within it 1 um off; one within the
    // reach near the other part's corner stands within the space; and
    // none reads on another layer.
    let gf = tech("GF180MCUD");
    let (room, drawn) = past_its_reach();
    for (rect, expected) in [
        (r(8200, 2000, 8400, 2400), false),
        (r(8199, 2000, 8400, 2400), true),
        (r(7849, 3349, 8000, 3500), false),
        (r(7848, 3348, 8000, 3500), true),
        (r(7000, -1200, 7400, 800), false),
        (r(7000, -1200, 7400, 801), true),
        (r(6000, 2500, 7000, 3699), true),
        (r(4500, 4500, 4600, 4600), true),
    ] {
        let rects = [rect];
        let found = near_plate(&gf, &room, "m4", &rects, &drawn);
        assert_eq!(
            found,
            near_plate_reading_every_plate(&gf, &room, "m4", &rects, &drawn),
            "{rect:?}"
        );
        assert_eq!(found, Ok(expected), "{rect:?}");
        assert_eq!(near_plate(&gf, &room, "m3", &rects, &drawn), Ok(false));
    }
}

/// gf180mcuD's rules, a plate of `layer` whose reach runs backwards by
/// more than twice its space, so that the reach grown by its space is
/// empty, a part of it, at x = 20 um, and a plate of m4 that an addition
/// 1199 nm right of its part breaks.
fn backwards(layer: &str) -> (Plate, Plate, Rect) {
    let empty = Plate {
        layer: layer.into(),
        space: 1200,
        parts: vec![(r(20_000, 0, 20_500, 100), r(30_000, 0, 20_000, 5000))],
    };
    let broken = Plate {
        layer: "m4".into(),
        space: 1200,
        parts: vec![(r(1000, 1000, 4000, 4000), r(0, 0, 5000, 5000))],
    };
    (empty, broken, r(5199, 2000, 5300, 2400))
}

#[test]
fn a_reach_that_grows_empty_refuses_where_it_comes_where_its_layer_has_metal() {
    // The reach grown by the space is made where the layer has metal drawn
    // near the plates, read near the addition or not: before a plate that
    // the addition breaks it refuses, after it the plate answers; without
    // the layer's metal, or on another layer, it is never made, and a
    // reading near it reads on; and one past 64 bits refuses alike.
    let gf = tech("GF180MCUD");
    let (empty, broken, addition) = backwards("m4");
    let (other, _, _) = backwards("m3");
    let metal = || vec![s("m4", 1000, 1000, 4000, 4000, "bot")];
    let unmetalled = || vec![s("m3", 1000, 1000, 4000, 4000, "bot")];
    let far = r(-9000, 2000, -8800, 2400);
    let beside_it = r(20_600, 0, 20_800, 100);
    let past = Plate {
        layer: "m4".into(),
        space: 1200,
        parts: vec![(
            r(i64::MAX - 100, 0, i64::MAX - 50, 100),
            r(i64::MAX - 100, 0, i64::MAX - 10, 100),
        )],
    };
    let refused = Err(Failure::Empty(Empty(r(28_800, -1200, 21_200, 6200))));
    for (plates, metal, rect, expected) in [
        (
            vec![empty.clone(), broken.clone()],
            metal(),
            addition,
            refused.clone(),
        ),
        (
            vec![empty.clone(), broken.clone()],
            unmetalled(),
            addition,
            Ok(true),
        ),
        (
            vec![broken.clone(), empty.clone()],
            metal(),
            addition,
            Ok(true),
        ),
        (
            vec![broken.clone(), empty.clone()],
            metal(),
            far,
            refused.clone(),
        ),
        (
            vec![other.clone(), broken.clone()],
            metal(),
            addition,
            Ok(true),
        ),
        (vec![empty.clone()], unmetalled(), beside_it, Ok(true)),
        (vec![empty.clone()], metal(), beside_it, refused.clone()),
        (vec![empty.clone()], unmetalled(), far, Ok(false)),
        (
            vec![past.clone(), broken.clone()],
            metal(),
            addition,
            Err(Failure::Past64Bits),
        ),
        (
            vec![broken.clone(), past.clone()],
            metal(),
            addition,
            Ok(true),
        ),
    ] {
        let room = plates_room(plates, metal);
        let rects = [rect];
        let drawn = Near::new();
        let found = near_plate(&gf, &room, "m4", &rects, &drawn);
        assert_eq!(
            found,
            near_plate_reading_every_plate(&gf, &room, "m4", &rects, &drawn),
            "{rect:?} {room:?}"
        );
        assert_eq!(found, expected, "{rect:?} {room:?}");
    }
}

/// 400 units of gf180mcuD's MIM capacitor, 5 um square on a 10 um pitch,
/// each its bottom plate's part within its reach, 0.46 um past it, the
/// part the metal drawn near it.
fn array() -> (Room, Near) {
    let mut plates = Vec::new();
    let mut metal = Vec::new();
    for i in 0..20 {
        for j in 0..20 {
            let (x, y) = (10_000 * i, 10_000 * j);
            plates.push(Plate {
                layer: "m4".into(),
                space: 1200,
                parts: vec![(
                    r(x, y, x + 5000, y + 5000),
                    r(x - 460, y - 460, x + 5460, y + 5460),
                )],
            });
            metal.push(s("m4", x, y, x + 5000, y + 5000, &format!("bot{i}_{j}")));
        }
    }
    let drawn = near(metal.clone());
    (plates_room(plates, metal), drawn)
}

#[test]
fn near_plate_reads_only_the_plates_and_metal_about_its_additions() {
    // An addition 1199 nm right of a unit amid 400 reads the reaches of
    // its column, which the plates' index gives, up to its own unit's, the
    // eighth, which it breaks, and reads whole only that one; it reads the
    // metal of that column. One midway between
    // two columns reads the reaches of the column before it, which the
    // index gives as it may, and none whole, and two there read each of
    // those reaches once. The reading
    // of every plate read all 400 reaches whole each time, and every
    // shape for each.
    let gf = tech("GF180MCUD");
    let (room, drawn) = array();
    assert_eq!((room.deck_plates.len(), room.plate_metal.len()), (400, 400));
    let (x, y) = (70_000, 70_000);
    for (rects, expected, read, grown, metal) in [
        (
            vec![r(x + 6199, y + 2000, x + 6400, y + 2400)],
            true,
            8,
            1,
            20,
        ),
        (
            vec![r(x + 7400, y + 2000, x + 7600, y + 2400)],
            false,
            20,
            0,
            0,
        ),
        (
            vec![
                r(x + 7400, y + 2000, x + 7600, y + 2400),
                r(x + 7400, y + 3000, x + 7600, y + 3400),
            ],
            false,
            20,
            0,
            0,
        ),
    ] {
        let reference = near_plate_reading_every_plate(&gf, &room, "m4", &rects, &drawn);
        for counter in [&REACHES_READ, &REACHES_GROWN, &METAL_READ] {
            counter.with(|read| read.set(0));
        }
        let found = near_plate(&gf, &room, "m4", &rects, &drawn);
        let counted =
            [&REACHES_READ, &REACHES_GROWN, &METAL_READ].map(|c| c.with(std::cell::Cell::get));
        assert_eq!(
            (found, reference),
            (Ok(expected), Ok(expected)),
            "{rects:?}"
        );
        assert_eq!(counted, [read, grown, metal], "{rects:?}");
    }
    // A copy of the room reads alike.
    let copy = room.clone();
    let rects = [r(x + 6199, y + 2000, x + 6400, y + 2400)];
    assert_eq!(near_plate(&gf, &copy, "m4", &rects, &drawn), Ok(true));
}

#[test]
fn the_metals_index_gives_a_layers_shapes_over_a_window_in_their_order() {
    // Shapes of m4, m3 and m2, some of one rectangle, some of no width and
    // some running backwards, and windows about them: the index gives the
    // rectangles of a layer's shapes that overlap a window, each as often
    // as it is drawn, in the order drawn, as a filter of every shape does;
    // and at the edges, a window that ends where a shape starts and a nm
    // past it, and the whole of 64 bits.
    let mut stream = Stream(3);
    let every = |metal: &PlateMetal, layer: &str, window: &Rect| -> Vec<Rect> {
        (metal.iter())
            .filter(|s| s.layer == layer && s.rect.overlaps(window))
            .map(|s| s.rect)
            .collect()
    };
    for _ in 0..300 {
        let mut shapes: Vec<Kept> = Vec::new();
        for k in 0..stream.below(40) {
            let rect = if !shapes.is_empty() && stream.below(5) == 0 {
                shapes[usize::try_from(stream.below(i64::try_from(shapes.len()).unwrap())).unwrap()]
                    .rect
            } else {
                stream.rect(0, 0, 8000)
            };
            shapes.push(Kept {
                layer: stream.pick(&["m4", "m4", "m3", "m2"]).into(),
                rect,
                net: format!("n{k}"),
                relaxed_strip: false,
            });
        }
        let metal = PlateMetal::from(shapes);
        for _ in 0..20 {
            let window = stream.rect(0, 0, 9000);
            for layer in ["m4", "m3", "m5"] {
                assert_eq!(
                    metal.overlapping(layer, &window),
                    every(&metal, layer, &window),
                    "{layer} {window:?}"
                );
            }
        }
    }
    let metal = PlateMetal::from(vec![
        s("m4", 0, 0, 1000, 1000, "a"),
        s("m4", i64::MIN, -5, i64::MAX, 5, "b"),
        s("m4", 0, 0, 1000, 1000, "c"),
    ]);
    for window in [
        r(-1000, 0, 0, 1000),
        r(-1000, 0, 1, 1000),
        r(1000, 0, 2000, 1000),
        r(999, 0, 2000, 1000),
        r(i64::MIN, i64::MIN, i64::MAX, i64::MAX),
        r(i64::MAX - 1, 0, i64::MAX, 1),
    ] {
        assert_eq!(
            metal.overlapping("m4", &window),
            every(&metal, "m4", &window),
            "{window:?}"
        );
    }
}

/// A plate of m4 at `space` of one part within its reach.
fn one_plate(space: i64, part: Rect, reach: Rect) -> Room {
    plates_room(
        vec![Plate {
            layer: "m4".into(),
            space,
            parts: vec![(part, reach)],
        }],
        vec![],
    )
}

#[test]
fn near_plate_reads_the_reaches_at_the_edges_of_its_index() {
    // A space below 0 is its size to the index as to the distance; an
    // addition 1199 nm left of the bounds, which the index's span reaches
    // at its upper end; one 1199 nm right of bounds 2^12 - 1 nm wide, at
    // its lower end, where a class's bound is 2^12; each stands within the
    // space of the plate, as reading every plate finds.
    let gf = tech("GF180MCUD");
    let drawn = Near::new();
    for (room, rect) in [
        (
            one_plate(-1200, r(1000, 1000, 4000, 4000), r(0, 0, 5000, 5000)),
            r(-200, 2000, -100, 2400),
        ),
        (
            one_plate(1200, r(0, 1000, 4000, 4000), r(0, 0, 5000, 5000)),
            r(-1400, 2000, -1199, 2400),
        ),
        (
            one_plate(1200, r(0, 1000, 4095, 4000), r(0, 0, 4095, 5000)),
            r(5294, 2000, 5500, 2400),
        ),
    ] {
        let rects = [rect];
        let found = near_plate(&gf, &room, "m4", &rects, &drawn);
        assert_eq!(
            found,
            near_plate_reading_every_plate(&gf, &room, "m4", &rects, &drawn),
            "{rect:?}"
        );
        assert_eq!(found, Ok(true), "{rect:?}");
    }
}

#[test]
fn near_plate_of_no_addition_finds_nothing_but_a_reach_that_grows_empty() {
    // No addition is near no plate; but where a reach grows empty and its
    // layer has metal near the plates, the reading refuses, as reading
    // every plate grew each reach.
    let gf = tech("GF180MCUD");
    let (empty, broken, _) = backwards("m4");
    let metal = || vec![s("m4", 1000, 1000, 4000, 4000, "bot")];
    let unmetalled = || vec![s("m3", 1000, 1000, 4000, 4000, "bot")];
    let refused = Err(Failure::Empty(Empty(r(28_800, -1200, 21_200, 6200))));
    for (plates, metal, expected) in [
        (
            vec![empty.clone(), broken.clone()],
            metal(),
            refused.clone(),
        ),
        (
            vec![broken.clone(), empty.clone()],
            metal(),
            refused.clone(),
        ),
        (vec![empty.clone(), broken.clone()], unmetalled(), Ok(false)),
        (vec![broken.clone()], metal(), Ok(false)),
        (vec![broken.clone()], unmetalled(), Ok(false)),
        (vec![], metal(), Ok(false)),
    ] {
        let room = plates_room(plates, metal);
        let drawn = near(room.plate_metal.to_vec());
        let found = near_plate(&gf, &room, "m4", &[], &drawn);
        assert_eq!(
            found,
            near_plate_reading_every_plate(&gf, &room, "m4", &[], &drawn),
            "{room:?}"
        );
        assert_eq!(found, expected, "{room:?}");
    }
}

#[test]
fn the_plates_and_metal_are_kept_when_a_reading_first_asks() {
    // A room keeps neither the plates' reaches nor the metal by layer
    // until `near_plate` asks: a room that no reading asks of, as the end
    // caps' or one that only `plate_breaks` reads, keeps nothing; nor does
    // a copy, which keeps its own when asked.
    let gf = tech("GF180MCUD");
    let (room, drawn) = array();
    assert!(room.deck_plates.layers.get().is_none());
    assert!(room.plate_metal.layers.get().is_none());
    let added = [Metal {
        layer: "m4",
        rect: r(6199, 2000, 6400, 2400),
        net: "o",
    }];
    assert_eq!(plate_breaks(&gf, &room, &added), Ok(vec![0]));
    assert!(room.deck_plates.layers.get().is_none());
    assert!(room.plate_metal.layers.get().is_none());
    let rects = [r(6199, 2000, 6400, 2400)];
    assert_eq!(near_plate(&gf, &room, "m4", &rects, &drawn), Ok(true));
    assert!(room.deck_plates.layers.get().is_some());
    assert!(room.plate_metal.layers.get().is_some());
    let copy = room.clone();
    assert!(copy.deck_plates.layers.get().is_none());
    assert!(copy.plate_metal.layers.get().is_none());
    assert_eq!(near_plate(&gf, &copy, "m4", &rects, &drawn), Ok(true));
}

fn wide_room(bbox: Rect, wide_metal: Vec<Kept>) -> Room {
    Room {
        bbox,
        least: LeastRows::default(),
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
        wide_metal: wide_metal.into(),
        checked_sites: Vec::new(),
    }
}

#[test]
fn near_wide_stub_blocks_attached_other_same_net_and_earlier_round_additions() {
    let gf = tech("GF180MCUD");
    let plate = s("m5", -16_910, 31_490, 16_910, 65_210, "top");
    let stub = s("m5", 16_910, 48_000, 17_500, 49_000, "top");
    let bot_595 = s("m5", -17_560, 31_000, -17_535, 65_700, "bot");
    let same_595 = s("m5", -17_560, 31_000, -17_535, 32_000, "top");
    let room = wide_room(
        r(-30_000, 20_000, 30_000, 75_000),
        vec![plate.clone(), stub.clone(), bot_595.clone()],
    );
    let drawn = near(vec![plate.clone(), stub.clone(), bot_595.clone()]);

    // Check B: 30 nm proud corner pad on top's wide m5 plate comes 595 nm from bot (< 600 nm).
    let pad = s("m5", -16_940, 31_435, -16_500, 31_880, "top");
    assert_eq!(
        blocker(&gf, &room, pad.metal(), &[pad.rect], &drawn, 460, false),
        Ok(WIDE_STUB_SPACE.into())
    );
    // 5 nm narrower protrusion (600 nm gap) is allowed.
    let pad_ok = s("m5", -16_935, 31_435, -16_500, 31_880, "top");
    assert_eq!(
        blocker(
            &gf,
            &room,
            pad_ok.metal(),
            &[pad_ok.rect],
            &drawn,
            460,
            false
        ),
        Ok(String::new())
    );
    // Check B also catches a disconnected same-net piece 595 nm from the attached pad.
    let same_drawn = near(vec![plate.clone(), stub.clone(), same_595.clone()]);
    assert_eq!(
        near_wide_stub(&gf, &room, pad.metal(), &[pad.rect], &same_drawn),
        Ok(true)
    );

    // Check A: another net's addition (and a disconnected same-net addition) < 600 nm
    // from top's pre-existing stub on the right is blocked; at 600 nm it passes.
    let q_595 = s("m5", 18_095, 48_000, 18_600, 49_000, "q");
    let q_600 = s("m5", 18_100, 48_000, 18_600, 49_000, "q");
    assert_eq!(
        blocker(&gf, &room, q_595.metal(), &[q_595.rect], &drawn, 460, false),
        Ok(WIDE_STUB_SPACE.into())
    );
    assert_eq!(
        blocker(&gf, &room, q_600.metal(), &[q_600.rect], &drawn, 460, false),
        Ok(String::new())
    );
    let top_disc_595 = s("m5", 18_095, 48_000, 18_600, 49_000, "top");
    assert_eq!(
        near_wide_stub(
            &gf,
            &room,
            top_disc_595.metal(),
            &[top_disc_595.rect],
            &drawn
        ),
        Ok(true)
    );

    // Check C: an earlier-round addition attached to top's plate blocks a competing or
    // later-round addition on bot within 600 nm (even when `near` holds only the rival).
    let rival_top = s("m5", -16_940, 31_435, -16_500, 31_880, "top");
    let alone_top = near(vec![rival_top]);
    let bot_cand = s("m5", -17_960, 31_435, -17_535, 31_880, "bot");
    assert_eq!(
        near_wide_stub(&gf, &room, bot_cand.metal(), &[bot_cand.rect], &alone_top),
        Ok(true)
    );
    let bot_clear = s("m5", -17_960, 31_435, -17_540, 31_880, "bot");
    assert_eq!(
        near_wide_stub(&gf, &room, bot_clear.metal(), &[bot_clear.rect], &alone_top),
        Ok(false)
    );
}

#[test]
fn near_wide_stub_honors_sky130a_halo_and_lazy_indexing() {
    let sky = tech("SKY130A");
    let plate = s("m3", -4_000, -2_000, 0, 2_000, "p");
    let stub = s("m3", 0, -500, 450, 500, "p");
    let island = s("m3", 760, -250, 1_260, 250, "q");
    let room = wide_room(
        r(-10_000, -10_000, 10_000, 10_000),
        vec![plate.clone(), stub.clone(), island.clone()],
    );
    assert!(!room.wide_metal.indexed());
    // `wide_stub_breaks` leaves the `OnceCell` unindexed.
    assert_eq!(wide_stub_breaks(&sky, &room, &[]), Ok(vec![]));
    assert!(!room.wide_metal.indexed());

    let drawn = near(vec![plate, stub, island]);
    // Pad extending past the 400 nm halo stays 310 nm from island (above m3's 300 nm space):
    // tip is outside the halo and sides within the halo are > 400 nm from island.
    let past_tip = s("m3", 400, -250, 450, 250, "p");
    assert_eq!(
        near_wide_stub(&sky, &room, past_tip.metal(), &[past_tip.rect], &drawn),
        Ok(false)
    );
    assert!(room.wide_metal.indexed());
    // Clone drops the cached index until asked.
    let copy = room.clone();
    assert!(!copy.wide_metal.indexed());

    // Addition within 400 nm of stub's held side inside the halo (360, 100 -> 373.6 nm < 400 nm)
    // is blocked.
    let inside_halo_q = s("m3", 760, 600, 1_260, 1_100, "q");
    assert_eq!(
        near_wide_stub(
            &sky,
            &copy,
            inside_halo_q.metal(),
            &[inside_halo_q.rect],
            &drawn,
        ),
        Ok(true)
    );
    assert!(copy.wide_metal.indexed());
}

#[test]
fn wide_stub_breaks_attributes_direct_bridged_and_newly_wide_additions() {
    let gf = tech("GF180MCUD");
    let plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let far_pad = Metal {
        layer: "m5",
        rect: r(-30, 5_000, 400, 5_440),
        net: "p",
    };

    // 1. Transitive bridge: pre-existing stub + pre-existing other are clean alone;
    //    adding a bridge connects stub to plate -> ONLY the bridge is blamed, not `far_pad`.
    let disc_stub = s("m5", 12_500, 5_500, 13_000, 6_500, "p");
    let other = s("m5", 13_520, 5_250, 14_120, 6_750, "q");
    let bridge_room = wide_room(
        r(-5_000, -5_000, 20_000, 20_000),
        vec![plate.clone(), disc_stub.clone(), other.clone()],
    );
    let bridge = Metal {
        layer: "m5",
        rect: r(12_000, 5_500, 12_500, 6_500),
        net: "p",
    };
    assert_eq!(
        wide_stub_breaks(&gf, &bridge_room, &[far_pad, bridge]),
        Ok(vec![1])
    );

    // 2. Widening a 9.98 um plate to 10.01 um creates a wide region for the first time:
    //    only the widening strip is blamed.
    let narrow_plate = s("m5", 20, 0, 10_000, 10_500, "p");
    let attached_stub = s("m5", 10_000, 5_000, 10_500, 6_000, "p");
    let q_near = s("m5", 11_020, 5_000, 11_620, 6_000, "q");
    let narrow_room = wide_room(
        r(-5_000, -5_000, 20_000, 20_000),
        vec![narrow_plate, attached_stub, q_near],
    );
    let widen = Metal {
        layer: "m5",
        rect: r(-10, 0, 20, 10_500),
        net: "p",
    };
    let bystander = Metal {
        layer: "m5",
        rect: r(-5_000, -5_000, -4_500, -4_500),
        net: "r",
    };
    assert_eq!(
        wide_stub_breaks(&gf, &narrow_room, &[bystander, widen]),
        Ok(vec![1])
    );

    // 3. Pre-existing violation is never blamed on an unrelated addition.
    let pre_stub = s("m5", 12_000, 5_500, 13_000, 6_500, "p");
    let pre_room = wide_room(
        r(-5_000, -5_000, 20_000, 20_000),
        vec![plate, pre_stub, other],
    );
    assert_eq!(wide_stub_breaks(&gf, &pre_room, &[far_pad]), Ok(vec![]));
}

#[test]
fn near_wide_stub_allows_sky130a_pdk_halo_activation_and_same_net_bridges() {
    // 1. sky130A m3: widening an exact 3.000 um plate by 5 nm activates the
    //    strict opening's pdk_halo; `near_wide_stub` matches `wide_stubs` (false).
    let sky = tech("SKY130A");
    let exact_plate = s("m3", -4_000, -3_000, 0, 0, "p");
    let island = s("m3", 300, 300, 600, 850, "q");
    let sky_room = wide_room(
        r(-10_000, -10_000, 10_000, 10_000),
        vec![exact_plate.clone(), island.clone()],
    );
    let sky_near = near(vec![exact_plate, island]);
    let strip = s("m3", -4_000, 0, 125, 5, "p");
    assert_eq!(
        near_wide_stub(&sky, &sky_room, strip.metal(), &[strip.rect], &sky_near),
        Ok(false)
    );

    // 2. gf180mcuD m5: a bridge joining a wide plate to a two-rectangle
    //    same-net island (`r1` touches `r2`) touches `r1` and stands 520 nm
    //    from `r2`; all four become one connected component so `near_wide_stub`
    //    allows the bridge.
    let gf = tech("GF180MCUD");
    let plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let r1 = s("m5", 12_500, 5_000, 13_000, 6_000, "p");
    let r2 = s("m5", 12_500, 6_000, 13_000, 7_000, "p");
    let bridge = s("m5", 12_000, 5_000, 12_500, 5_480, "p");
    let gf_room = wide_room(
        r(-5_000, -5_000, 20_000, 20_000),
        vec![plate.clone(), r1.clone(), r2.clone()],
    );
    let gf_near = near(vec![plate, r1, r2]);
    assert_eq!(
        near_wide_stub(&gf, &gf_room, bridge.metal(), &[bridge.rect], &gf_near),
        Ok(false)
    );
}

#[test]
fn wide_stub_breaks_is_order_independent_mirror_invariant_and_scales() {
    let gf = tech("GF180MCUD");
    let plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let other = s("m5", 13_520, 5_250, 14_120, 6_750, "q");
    let room = wide_room(
        r(-5_000, -5_000, 20_000, 20_000),
        vec![plate.clone(), other.clone()],
    );

    // 1. Order independence when two overlapping additions share a violating tip:
    //    `a` extends the plate to x = 13000 and `b` lies inside `a` sharing x = 13000.
    //    Both orders `[a, b]` and `[b, a]` blame both additions.
    let a = Metal {
        layer: "m5",
        rect: r(12_000, 5_500, 13_000, 6_500),
        net: "p",
    };
    let b = Metal {
        layer: "m5",
        rect: r(12_200, 5_600, 13_000, 6_400),
        net: "p",
    };
    assert_eq!(wide_stub_breaks(&gf, &room, &[a, b]), Ok(vec![0, 1]));
    assert_eq!(wide_stub_breaks(&gf, &room, &[b, a]), Ok(vec![0, 1]));

    // 2. Mirror invariance when two symmetric paths reach a violating stub
    //    through a shared connector: both paths and the connector are blamed
    //    in both the original and horizontally reflected geometries.
    let flip_x = |rect: Rect| r(-rect.x1, rect.y0, -rect.x0, rect.y1);
    let sym_plate = r(-6_000, 0, 6_000, 12_000);
    let sym_stub = r(-500, 13_000, 500, 13_500);
    let sym_other = r(-500, 14_020, 500, 14_600);
    let left_leg = r(-1_500, 12_000, -1_000, 12_500);
    let right_leg = r(1_000, 12_000, 1_500, 12_500);
    let connector = r(-1_500, 12_500, 1_500, 13_000);
    for reflect in [false, true] {
        let tx = |rect: Rect| if reflect { flip_x(rect) } else { rect };
        let sym_room = wide_room(
            r(-10_000, -5_000, 10_000, 20_000),
            vec![
                Kept {
                    layer: "m5".into(),
                    rect: tx(sym_plate),
                    net: "p".into(),
                    relaxed_strip: false,
                },
                Kept {
                    layer: "m5".into(),
                    rect: tx(sym_stub),
                    net: "p".into(),
                    relaxed_strip: false,
                },
                Kept {
                    layer: "m5".into(),
                    rect: tx(sym_other),
                    net: "q".into(),
                    relaxed_strip: false,
                },
            ],
        );
        let added = [
            Metal {
                layer: "m5",
                rect: tx(left_leg),
                net: "p",
            },
            Metal {
                layer: "m5",
                rect: tx(right_leg),
                net: "p",
            },
            Metal {
                layer: "m5",
                rect: tx(connector),
                net: "p",
            },
        ];
        assert_eq!(
            wide_stub_breaks(&gf, &sym_room, &added),
            Ok(vec![0, 1, 2]),
            "reflect={reflect}"
        );
    }

    // 3. Scaling regression: a piece with 1,000 violating stubs activated by
    //    one widening strip blames only that strip without quadratic per-finding
    //    recomputation.
    let mut many_base: Vec<Kept> = Vec::with_capacity(2_001);
    // 9.98 um wide plate (just under 10.005 um) spanning y = 0..2,000,000 nm.
    many_base.push(s("m5", 20, 0, 10_000, 2_000_000, "p"));
    for k in 0..1_000 {
        let y = k * 2_000;
        many_base.push(s("m5", 10_000, y, 10_500, y + 600, "p"));
        many_base.push(s("m5", 11_020, y, 11_500, y + 600, "q"));
    }
    let many_room = wide_room(r(-10_000, -10_000, 20_000, 2_010_000), many_base);
    let widen_strip = Metal {
        layer: "m5",
        rect: r(-10, 0, 20, 2_000_000),
        net: "p",
    };
    let bystander = Metal {
        layer: "m5",
        rect: r(-5_000, -5_000, -4_500, -4_500),
        net: "r",
    };
    assert_eq!(
        wide_stub_breaks(&gf, &many_room, &[bystander, widen_strip]),
        Ok(vec![1])
    );

    // 4. Left-facing tip-only violation is caught identically under reflection.
    let lf_plate = r(0, 0, 12_000, 12_000);
    let lf_stub = r(-1_000, 5_000, 0, 7_000);
    let lf_other = r(-2_000, 5_700, -1_520, 6_300);
    for reflect in [false, true] {
        let tx = |rect: Rect| {
            if reflect {
                r(-rect.x1, rect.y0, -rect.x0, rect.y1)
            } else {
                rect
            }
        };
        let lf_room = wide_room(
            r(-20_000, -5_000, 20_000, 20_000),
            vec![
                Kept {
                    layer: "m5".into(),
                    rect: tx(lf_plate),
                    net: "p".into(),
                    relaxed_strip: false,
                },
                Kept {
                    layer: "m5".into(),
                    rect: tx(lf_other),
                    net: "q".into(),
                    relaxed_strip: false,
                },
            ],
        );
        let added = [Metal {
            layer: "m5",
            rect: tx(lf_stub),
            net: "p",
        }];
        assert_eq!(
            wide_stub_breaks(&gf, &lf_room, &added),
            Ok(vec![0]),
            "reflect={reflect}"
        );
    }

    // 5. Transitive multi-hop same-net chain in `near_wide_stub`: both Check B
    //    (extending a two-extension chain toward another net) and Check C
    //    (another net approaching the chain's tip) catch the 520 nm violation
    //    before rollback, on both right-facing and left-facing orientations.
    for reflect in [false, true] {
        let tx = |rect: Rect| {
            if reflect {
                r(-rect.x1, rect.y0, -rect.x0, rect.y1)
            } else {
                rect
            }
        };
        let plate = tx(r(0, 0, 12_000, 12_000));
        let ext1 = tx(r(11_500, 5_000, 13_000, 7_000));
        let ext2 = tx(r(12_500, 5_000, 14_000, 7_000));
        let tip = tx(r(14_000, 5_000, 15_000, 7_000));
        let other_for_b = tx(r(15_520, 5_700, 16_000, 6_300));
        let other_for_c = tx(r(14_520, 5_700, 15_000, 6_300));
        let chain_room = wide_room(
            r(-25_000, -5_000, 25_000, 20_000),
            vec![
                Kept {
                    layer: "m5".into(),
                    rect: plate,
                    net: "p".into(),
                    relaxed_strip: false,
                },
                Kept {
                    layer: "m5".into(),
                    rect: other_for_b,
                    net: "q".into(),
                    relaxed_strip: false,
                },
            ],
        );
        let mut chain_near = Near::new();
        for (rect, net) in [(plate, "p"), (ext1, "p"), (ext2, "p"), (other_for_b, "q")] {
            chain_near.add(Kept {
                layer: "m5".into(),
                rect,
                net: net.into(),
                relaxed_strip: false,
            });
        }
        // Check B: candidate `tip` extends `plate -> ext1 -> ext2` to 520 nm from `other_for_b`.
        assert_eq!(
            near_wide_stub(
                &gf,
                &chain_room,
                Metal {
                    layer: "m5",
                    rect: ext2,
                    net: "p",
                },
                &[tip],
                &chain_near,
            ),
            Ok(true),
            "Check B reflect={reflect}"
        );
        // Check C: candidate `other_for_c` on net "r" approaches `ext2` at 520 nm.
        assert_eq!(
            near_wide_stub(
                &gf,
                &chain_room,
                Metal {
                    layer: "m5",
                    rect: other_for_c,
                    net: "r",
                },
                &[other_for_c],
                &chain_near,
            ),
            Ok(true),
            "Check C reflect={reflect}"
        );
    }

    // 6. Linear duplicate expansion when many spatially separated additions are
    //    blamed at once.
    let mut dup_base: Vec<Kept> = Vec::with_capacity(2_001);
    dup_base.push(s("m5", 0, 0, 12_000, 4_000_000, "p"));
    let mut dup_added: Vec<Metal<'_>> = Vec::with_capacity(2_000);
    for k in 0..1_000 {
        let y = k * 4_000;
        dup_base.push(s("m5", 13_520, y + 700, 14_000, y + 1_300, "q"));
        let stub = r(12_000, y, 13_000, y + 2_000);
        dup_added.push(Metal {
            layer: "m5",
            rect: stub,
            net: "p",
        });
        dup_added.push(Metal {
            layer: "m5",
            rect: stub,
            net: "p",
        });
    }
    let dup_room = wide_room(r(-5_000, -5_000, 20_000, 4_010_000), dup_base);
    let expected: Vec<usize> = (0..2_000).collect();
    assert_eq!(wide_stub_breaks(&gf, &dup_room, &dup_added), Ok(expected));

    // 7. Check C marks every visited shape of a disconnected same-net component
    //    so a long chain near a candidate strip is traversed once, not once per
    //    nearby rectangle.
    let far_plate = s("m5", 0, 0, 12_000, 12_000, "p");
    let mut chain_base = vec![far_plate.clone()];
    let mut disc_near = Near::new();
    disc_near.add(far_plate);
    let chain_len = 200;
    for k in 0..chain_len {
        let x0 = 50_000 + k * 500;
        let seg = s("m5", x0, 0, x0 + 500, 500, "p");
        chain_base.push(seg.clone());
        disc_near.add(seg);
    }
    let disc_room = wide_room(r(-5_000, -5_000, 200_000, 20_000), chain_base);
    let long_q = r(50_000, 900, 50_000 + chain_len * 500, 1_400);
    WIDE_REACH_STEPS.with(|c| c.set(0));
    assert_eq!(
        near_wide_stub(
            &gf,
            &disc_room,
            Metal {
                layer: "m5",
                rect: long_q,
                net: "q",
            },
            &[long_q],
            &disc_near,
        ),
        Ok(false)
    );
    let steps = WIDE_REACH_STEPS.with(|c| c.get());
    assert_eq!(steps, chain_len as usize);

    // 8. Two pre-pass wide pieces of the same net already joined elsewhere by
    //    an earlier-round bridge: a pad on the first piece 550 nm from the
    //    second piece's stub (Check A) or earlier-round extension (Check C)
    //    passes `near_wide_stub` in both orientations, while an unbridged pair
    //    still rejects it.
    for reflect in [false, true] {
        let tx = |rect: Rect| {
            if reflect {
                r(-rect.x1, rect.y0, -rect.x0, rect.y1)
            } else {
                rect
            }
        };
        let p1 = tx(r(0, 0, 12_000, 12_000));
        let p2 = tx(r(14_000, 0, 26_000, 12_000));
        let stub2 = tx(r(12_600, 5_000, 14_000, 7_000));
        let ext2 = tx(r(12_600, 8_000, 14_000, 10_000));
        let bridge = tx(r(12_000, 0, 14_000, 1_000));
        let pad_stub = tx(r(12_000, 5_700, 12_050, 6_300)); // 550 nm from stub2
        let pad_ext = tx(r(12_000, 8_700, 12_050, 9_300)); // 550 nm from ext2
        let kept = |rect: Rect| Kept {
            layer: "m5".into(),
            rect,
            net: "p".into(),
            relaxed_strip: false,
        };
        let merged_room = wide_room(
            r(-30_000, -5_000, 30_000, 20_000),
            vec![kept(p1), kept(p2), kept(stub2)],
        );
        let mut unbridged_near = Near::new();
        for rect in [p1, p2, stub2, ext2] {
            unbridged_near.add(kept(rect));
        }
        assert_eq!(
            near_wide_stub(
                &gf,
                &merged_room,
                Metal {
                    layer: "m5",
                    rect: p1,
                    net: "p",
                },
                &[pad_stub],
                &unbridged_near,
            ),
            Ok(true),
            "unbridged Check A reflect={reflect}"
        );
        assert_eq!(
            near_wide_stub(
                &gf,
                &merged_room,
                Metal {
                    layer: "m5",
                    rect: p1,
                    net: "p",
                },
                &[pad_ext],
                &unbridged_near,
            ),
            Ok(true),
            "unbridged Check C reflect={reflect}"
        );
        let mut bridged_near = unbridged_near.clone();
        bridged_near.add(kept(bridge));
        assert_eq!(
            near_wide_stub(
                &gf,
                &merged_room,
                Metal {
                    layer: "m5",
                    rect: p1,
                    net: "p",
                },
                &[pad_stub],
                &bridged_near,
            ),
            Ok(false),
            "bridged Check A reflect={reflect}"
        );
        assert_eq!(
            near_wide_stub(
                &gf,
                &merged_room,
                Metal {
                    layer: "m5",
                    rect: p1,
                    net: "p",
                },
                &[pad_ext],
                &bridged_near,
            ),
            Ok(false),
            "bridged Check C reflect={reflect}"
        );
        assert_eq!(
            wide_stub_breaks(
                &gf,
                &merged_room,
                &[
                    Metal {
                        layer: "m5",
                        rect: bridge,
                        net: "p",
                    },
                    Metal {
                        layer: "m5",
                        rect: pad_stub,
                        net: "p",
                    },
                    Metal {
                        layer: "m5",
                        rect: ext2,
                        net: "p",
                    },
                    Metal {
                        layer: "m5",
                        rect: pad_ext,
                        net: "p",
                    },
                ],
            ),
            Ok(vec![]),
            "bridged exact check reflect={reflect}"
        );

        // `pair_wide_stub` is symmetric in `(a, b)` and respects `near`
        // connectivity (both earlier-round bridges and multi-hop extensions).
        let m_p1 = Metal {
            layer: "m5",
            rect: pad_stub,
            net: "p",
        };
        let m_p2 = Metal {
            layer: "m5",
            rect: tx(r(12_600, 5_700, 14_000, 6_300)),
            net: "p",
        };
        assert_eq!(
            pair_wide_stub(&gf, &merged_room, m_p1, m_p2, &unbridged_near),
            Ok(true),
            "unbridged pair_wide_stub (a, b) reflect={reflect}"
        );
        assert_eq!(
            pair_wide_stub(&gf, &merged_room, m_p2, m_p1, &unbridged_near),
            Ok(true),
            "unbridged pair_wide_stub (b, a) reflect={reflect}"
        );
        assert_eq!(
            pair_wide_stub(&gf, &merged_room, m_p1, m_p2, &bridged_near),
            Ok(false),
            "bridged pair_wide_stub (a, b) reflect={reflect}"
        );
        assert_eq!(
            pair_wide_stub(&gf, &merged_room, m_p2, m_p1, &bridged_near),
            Ok(false),
            "bridged pair_wide_stub (b, a) reflect={reflect}"
        );
    }

    // 9. Distant pairs in `pair_strips_wide_stub` return before scanning
    //    `member_xs` even when many wide plates share their x-span.
    let mut stacked_plates: Vec<Kept> = Vec::with_capacity(200);
    for k in 0..200 {
        let y0 = k * 20_000;
        stacked_plates.push(s("m5", 0, y0, 12_000, y0 + 12_000, "p"));
    }
    let stacked_room = wide_room(r(-5_000, -5_000, 20_000, 4_100_000), stacked_plates);
    let empty_near = Near::new();
    // Warm up the lazy index once so the check below measures per-pair work.
    assert_eq!(
        pair_strips_wide_stub(
            &gf,
            &stacked_room,
            Metal {
                layer: "m5",
                rect: r(1_000, 0, 1_440, 2_000),
                net: "p",
            },
            &[r(1_440, 0, 1_485, 2_000)],
            Metal {
                layer: "m5",
                rect: r(1_000, 10_000, 1_440, 12_000),
                net: "p",
            },
            &[r(1_440, 10_000, 1_485, 12_000)],
            &empty_near,
        ),
        Ok(false)
    );
    WIDE_MEMBER_CHECKS.with(|c| c.set(0));
    WIDE_REACH_STEPS.with(|c| c.set(0));
    for k in 0..50 {
        let ya = k * 20_000;
        let yb = (k + 1) * 20_000;
        assert_eq!(
            pair_strips_wide_stub(
                &gf,
                &stacked_room,
                Metal {
                    layer: "m5",
                    rect: r(1_000, ya, 1_440, ya + 2_000),
                    net: "p",
                },
                &[r(1_440, ya, 1_485, ya + 2_000)],
                Metal {
                    layer: "m5",
                    rect: r(1_000, yb, 1_440, yb + 2_000),
                    net: "p",
                },
                &[r(1_440, yb, 1_485, yb + 2_000)],
                &empty_near,
            ),
            Ok(false)
        );
    }
    assert_eq!(WIDE_MEMBER_CHECKS.with(|c| c.get()), 0);
    assert_eq!(WIDE_REACH_STEPS.with(|c| c.get()), 0);
}

#[test]
fn checked_abutment_gates_relaxed_additions_by_origin_and_offered_span() {
    let gf = tech("GF180MCUD");
    // Vertical strip `col` on m2 spans x = [1000, 1400], y = [9920, 10000] touching the top
    // edge of bbox [0, 0, 10000, 10000], offered ONLY at `Side::Top`!
    // Unrelated same-net wire `other_same_net` sits behind `col` at y = [9820, 9900] (disjoint
    // from `col`, inside the same transverse x-span [1000, 1400], within margin from top).
    // A second vertical column `col_full` touches both top and bottom, also offered ONLY at top.
    let col = r(1000, 9920, 1400, 10000);
    let other_same_net = r(1050, 9820, 1350, 9900);
    let col_bottom_origin = r(1000, 0, 1400, 200);
    let checked = CheckedAbutment {
        sides: vec![(
            Side::Top,
            vec![EligibleEnd {
                layer: "m2".into(),
                net: "a".into(),
                strip: col,
                contributors: vec![col, col_bottom_origin],
                forwarded_instances: Vec::new(),
            }],
        )],
    };
    let room = Room {
        bbox: r(0, 0, 10000, 10000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![Side::Top, Side::Bottom],
        allowed: vec![],
        checked_abutment: Some(checked),
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    };
    let empty_near = Near::new();

    // 1. Valid in-span G13 pad on eligible conductor at the offered TOP edge -> allowed!
    let in_span_top = Metal {
        layer: "m2",
        rect: r(1050, 9800, 1350, 10000),
        net: "a",
    };
    assert_eq!(
        blocker_with_origin(
            &gf,
            &room,
            col,
            in_span_top,
            &[in_span_top.rect],
            &empty_near,
            280,
            true
        ),
        Ok(String::new()),
        "in-span pad originating on eligible conductor at offered top edge must be allowed"
    );

    // 2. Overhanging G13 pad extending past transverse span [1000, 1400] at TOP -> blocked!
    let overhang_top = Metal {
        layer: "m2",
        rect: r(950, 9800, 1450, 10000),
        net: "a",
    };
    assert!(
        !blocker_with_origin(
            &gf,
            &room,
            col,
            overhang_top,
            &[overhang_top.rect],
            &empty_near,
            280,
            true
        )
        .unwrap()
        .is_empty(),
        "overhanging pad outside offered transverse span must be blocked on abutting top edge"
    );

    // 3. Unrelated same-net wire behind TOP edge inside offered transverse span -> blocked!
    let unrelated_pad = Metal {
        layer: "m2",
        rect: r(1050, 9850, 1350, 10000),
        net: "a",
    };
    assert!(
        !blocker_with_origin(
            &gf,
            &room,
            other_same_net,
            unrelated_pad,
            &[unrelated_pad.rect],
            &empty_near,
            280,
            true
        )
        .unwrap()
        .is_empty(),
        "addition originating on unrelated same-net wire behind offered edge must be blocked"
    );

    // 4. Same eligible conductor at unoffered BOTTOM edge -> blocked!
    let bottom_pad = Metal {
        layer: "m2",
        rect: r(1050, 0, 1350, 200),
        net: "a",
    };
    assert!(
        !blocker_with_origin(
            &gf,
            &room,
            col,
            bottom_pad,
            &[bottom_pad.rect],
            &empty_near,
            280,
            true
        )
        .unwrap()
        .is_empty(),
        "pad on unoffered bottom edge must be blocked even though conductor is offered at top"
    );
}

#[test]
fn collect_in_span_contributors_recovers_backing_column_while_rejecting_disjoint_and_overhanging() {
    let gf = tech("GF180MCUD");
    // Forwarded partial top site `[1000, 1300] x [6000, 10000]` backed by a
    // full-height M3 column `[1000, 1300] x [0, 10000]` plus an inline collinear
    // piece, alongside an overhanging wider bar and a disjoint in-span stub.
    let partial_top = r(1000, 6000, 1300, 10000);
    let full_backing = r(1000, 0, 1300, 10000);
    let disjoint_stub = r(1020, 9600, 1280, 9900);
    let overhanging = r(900, 5800, 1400, 6200);
    let mut end = EligibleEnd {
        layer: "m3".into(),
        net: "a".into(),
        strip: partial_top,
        contributors: vec![partial_top],
        forwarded_instances: vec!["X1".into()],
    };
    assert!(
        !end.owns(&full_backing, Side::Top),
        "before recovering backing conductors, partial site does not cover full-height column"
    );

    // Recovering backing conductors from X1's shapes (separate test for disjoint):
    // First test with only `partial_top` + a collinear tail + `overhanging` + a
    // genuinely disjoint stub at `[1020, 1280] x [9600, 9900]` (when backing does
    // not overlap the stub).
    let tail_below = r(1000, 0, 1300, 6000);
    let disjoint_beside_gap = r(1020, 5000, 1280, 5500);
    let mut split_end = EligibleEnd {
        layer: "m3".into(),
        net: "a".into(),
        strip: partial_top,
        contributors: vec![partial_top],
        forwarded_instances: vec!["X1".into()],
    };
    split_end.collect_in_span_contributors(
        Side::Top,
        [overhanging, r(1000, 5600, 1300, 6000), disjoint_beside_gap],
    );
    assert!(
        split_end.owns(&r(1000, 5600, 1300, 6000), Side::Top),
        "edge-connected collinear piece within strip span must be recovered"
    );
    assert!(
        !split_end.owns(&disjoint_beside_gap, Side::Top),
        "disjoint in-span shape must not be recovered across a gap"
    );
    assert!(
        !split_end.owns(&overhanging, Side::Top),
        "wider overhanging shape must not be recovered"
    );

    // Full-height single backing rectangle overlapping `partial_top`:
    end.collect_in_span_contributors(Side::Top, [full_backing, overhanging, tail_below]);
    assert!(
        end.owns(&full_backing, Side::Top),
        "full-height backing column overlapping partial top site must be owned at offered top edge"
    );
    assert!(
        !end.owns(&overhanging, Side::Top),
        "overhanging bar must remain rejected"
    );
    let _ = disjoint_stub;

    // On an abutting room offered ONLY at `Side::Top`, the recovered full-height
    // backing column allows in-span G13 additions at `Side::Top`, while `Side::Bottom`
    // remains strictly blocked.
    let checked = CheckedAbutment {
        sides: vec![(Side::Top, vec![end])],
    };
    assert!(checked.allows_pre_finishing(Side::Top, 10000, "m3", "a", &full_backing));
    assert!(!checked.allows_pre_finishing(Side::Bottom, 0, "m3", "a", &full_backing));
    let room = Room {
        bbox: r(0, 0, 10000, 10000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![Side::Top, Side::Bottom],
        allowed: vec![],
        checked_abutment: Some(checked),
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        allow_min_space: vec![],
        deck_plates: DeckPlates::default(),
        plate_metal: PlateMetal::default(),
        wide_metal: WideMetal::default(),
        checked_sites: Vec::new(),
    };
    let empty_near = Near::new();
    let top_pad = Metal {
        layer: "m3",
        rect: r(1000, 9700, 1300, 10000),
        net: "a",
    };
    assert_eq!(
        blocker_with_origin(
            &gf,
            &room,
            full_backing,
            top_pad,
            &[top_pad.rect],
            &empty_near,
            280,
            true
        ),
        Ok(String::new()),
        "in-span addition originating on recovered full-height backing column must be allowed at top"
    );
    let bot_pad = Metal {
        layer: "m3",
        rect: r(1000, 0, 1300, 300),
        net: "a",
    };
    assert!(
        !blocker_with_origin(
            &gf,
            &room,
            full_backing,
            bot_pad,
            &[bot_pad.rect],
            &empty_near,
            280,
            true
        )
        .unwrap()
        .is_empty(),
        "addition at unoffered bottom edge must stay blocked"
    );
}
