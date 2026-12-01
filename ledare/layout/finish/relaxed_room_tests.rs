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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![KeepOff {
                    rect: r(5300, 5000, 5400, 5100),
                    nets: vec![],
                }],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![KeepOff {
                    rect: r(5300, 5000, 5400, 5100),
                    nets: vec!["a".into(), "z".into()],
                }],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![(("a".into(), "b".into(), "m2".into()), 840)],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
            },
            vec![s("m2", 5605, 2000, 5885, 12000, "b")],
            s("m2", 5000, 2000, 5280, 12000, "a"),
            vec![r(5280, 2000, 5310, 12000)],
            280,
            true,
            "b's m2",
        ),
        // the least space where a least_spaces covers the pair
        (
            "GF180MCUD",
            Room {
                bbox: r(0, 0, 20000, 20000),
                least: LeastRows::default(),
                pins: vec![],
                abutting: vec![],
                allowed: vec![],
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![Relaxation {
                    kind: statements::Relaxed::LeastSpaces,
                    nets: vec!["b".into()],
                    layers: vec![],
                    why: "why".into(),
                    at: vec![],
                }],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::new(vec![(
                    ("m2".into(), r(5630, 2000, 5910, 12000)),
                    1200,
                )]),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![Plate {
                    layer: "m4".into(),
                    space: 1200,
                    parts: vec![
                        (r(-600, -600, 5600, 5600), r(-1060, -1060, 6060, 6060)),
                        (r(5600, 2400, 6060, 2680), r(-1060, -1060, 6060, 6060)),
                    ],
                }],
                plate_metal: vec![
                    s("m4", -600, -600, 5600, 5600, "bot"),
                    s("m4", 5600, 2400, 6060, 2680, "bot"),
                ],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
                separations: vec![],
                keep_off: vec![],
                capacitor_bases: Bases::default(),
                least_spaces: vec![],
                deck_plates: vec![],
                plate_metal: vec![],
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
/// capacitor's bottom plate's space on m4, and a `least_spaces` of net b
/// on m2.
fn stated_room() -> Room {
    Room {
        bbox: r(0, 0, 20000, 20000),
        least: LeastRows::default(),
        pins: vec![],
        abutting: vec![],
        allowed: vec![],
        separations: vec![(("a".into(), "b".into(), "m2".into()), 5000)],
        keep_off: vec![],
        capacitor_bases: Bases::new(vec![(("m4".into(), r(0, 0, 20000, 20000)), 1200)]),
        least_spaces: vec![Relaxation {
            kind: statements::Relaxed::LeastSpaces,
            nets: vec!["b".into()],
            layers: vec!["m2".into()],
            why: "why".into(),
            at: vec![],
        }],
        deck_plates: vec![],
        plate_metal: vec![],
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
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        least_spaces: vec![],
        deck_plates: vec![Plate {
            layer: "m4".into(),
            space: 1200,
            parts: vec![
                (r(-600, -600, 5600, 5600), r(-1060, -1060, 6060, 6060)),
                (r(5600, 2400, 6060, 2680), r(-1060, -1060, 6060, 6060)),
            ],
        }],
        plate_metal: vec![
            s("m4", -600, -600, 5600, 5600, "bot"),
            s("m4", 5600, 2400, 6060, 2680, "bot"),
        ],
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
        separations: vec![],
        keep_off: vec![],
        capacitor_bases: Bases::default(),
        least_spaces: vec![],
        deck_plates,
        plate_metal,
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
