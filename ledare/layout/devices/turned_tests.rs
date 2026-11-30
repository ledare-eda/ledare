// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The crate's functions on a library of a leaf (two plates, one of them
//! twice, which it turns one of, and a shape of another layer), a cell that
//! places it turned -90 and 450, mirrored, a cell that no library holds and
//! a cell of GDS, and a top that places that cell and the leaf turned 45;
//! and on a flat extraction of capacitors. Each answer is what turned.py's
//! Python gave on the same messages before its port, but where Python's
//! ints would grow past 64 bits or its recursion would end, which these
//! refuse; turned_test.py tests `by_module`'s call from Python.

use super::*;
use buffa::MessageField;
use cell_rust_proto::ledare::{ExternalGds, Geometry, Shape, TurnedDevice};
use circuit_rust_proto::ledare::{Device, Netlist, PdkCapacitor, PdkResistor};
use pdk_rust_proto::ledare::{CapacitorClass, CapacitorLayout, LayoutRules, SpiceGeometry};

const PLATE: &str = "capm";

fn rect(x0: i64, y0: i64, x1: i64, y1: i64) -> Rect {
    Rect {
        x0,
        y0,
        x1,
        y1,
        ..Default::default()
    }
}

fn shape(layer: &str, r: Rect) -> Shape {
    Shape {
        layer: layer.to_owned(),
        rect: MessageField::some(r),
        net: "a".to_owned(),
        ..Default::default()
    }
}

fn turned(device: &str, rotation: i32, mirror: bool, plates: Vec<Rect>) -> TurnedDevice {
    TurnedDevice {
        device: device.to_owned(),
        rotation,
        mirror,
        plates,
        ..Default::default()
    }
}

fn placement(name: &str, cell: &str, x: i64, y: i64, rotation: i32, mirror: bool) -> Placement {
    Placement {
        name: name.to_owned(),
        cell: cell.to_owned(),
        x,
        y,
        rotation,
        mirror,
        ..Default::default()
    }
}

fn geometry_cell(name: &str, geometry: Geometry) -> Cell {
    Cell {
        name: name.to_owned(),
        body: Some(cell::Body::Geometry(Box::new(geometry))),
        ..Default::default()
    }
}

fn leaf() -> Cell {
    geometry_cell(
        "leaf",
        Geometry {
            shapes: vec![
                shape(PLATE, rect(0, 0, 8000, 5000)),
                shape(PLATE, rect(10000, 0, 15000, 8000)),
                shape(PLATE, rect(0, 0, 8000, 5000)),
                shape("m1", rect(1, 2, 3, 4)),
            ],
            turned: vec![
                turned("C1", 90, false, vec![rect(0, 0, 8000, 5000)]),
                turned("R1", 270, true, vec![]),
            ],
            ..Default::default()
        },
    )
}

fn library() -> Library {
    Library {
        top: "top".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![
            leaf(),
            geometry_cell(
                "mid",
                Geometry {
                    placements: vec![
                        placement("X1", "leaf", 100, -200, -90, false),
                        placement("X2", "leaf", 0, 0, 450, true),
                        placement("X3", "gone", 0, 0, 0, false),
                        placement("X4", "ext", 0, 0, 90, false),
                    ],
                    turned: vec![turned("C9", 90, false, vec![])],
                    ..Default::default()
                },
            ),
            geometry_cell(
                "top",
                Geometry {
                    placements: vec![
                        placement("Y1", "mid", 7, 11, 180, false),
                        placement("Y2", "mid", -50000, 3, 90, true),
                        placement("Y3", "leaf", 1, 1, 45, false),
                    ],
                    ..Default::default()
                },
            ),
            Cell {
                name: "ext".to_owned(),
                body: Some(cell::Body::ExternalGds(Box::<ExternalGds>::default())),
                ..Default::default()
            },
        ],
        ..Default::default()
    }
}

/// gf180mcuD's capacitor layout and class, as far as these read them.
fn pdk() -> Pdk {
    Pdk {
        layout: MessageField::some(LayoutRules {
            capacitors: vec![CapacitorLayout {
                plate: PLATE.to_owned(),
                bottom: "m4".to_owned(),
                ..Default::default()
            }],
            ..Default::default()
        }),
        capacitor_classes: vec![CapacitorClass {
            cell: "cap_mim_2f0fF".to_owned(),
            extracted_cell: "cap_mim_2f0_m4m5_noshield".to_owned(),
            spice: MessageField::some(SpiceGeometry {
                width: "c_width".to_owned(),
                length: "c_length".to_owned(),
                ..Default::default()
            }),
            ..Default::default()
        }],
        ..Default::default()
    }
}

/// The cells of `library` as `by_module` reads them: each name, and its
/// turned records' devices where it has geometry.
fn read(library: &Library) -> Vec<(&str, Option<Vec<&str>>)> {
    (library.cells.iter())
        .map(|c| {
            let devices = match &c.body {
                Some(cell::Body::Geometry(g)) => {
                    Some(g.turned.iter().map(|t| t.device.as_str()).collect())
                }
                _ => None,
            };
            (c.name.as_str(), devices)
        })
        .collect()
}

fn named(found: &[(String, BTreeSet<String>)]) -> Vec<(&str, Vec<&str>)> {
    (found.iter())
        .map(|(name, devices)| (name.as_str(), devices.iter().map(String::as_str).collect()))
        .collect()
}

#[test]
fn the_devices_that_each_cell_turns_by_module() {
    let library = library();
    assert_eq!(
        named(&by_module(&read(&library))),
        [("leaf", vec!["C1", "R1"]), ("mid", vec!["C9"])]
    );
}

#[test]
fn of_cells_of_one_name_the_last_is_read_at_the_firsts_place() {
    let mut library = library();
    library.cells.push(geometry_cell(
        "leaf",
        Geometry {
            turned: vec![turned("C2", 90, false, vec![])],
            ..Default::default()
        },
    ));
    library.cells.push(geometry_cell(
        "first",
        Geometry {
            turned: vec![turned("Z", 90, false, vec![])],
            ..Default::default()
        },
    ));
    assert_eq!(
        named(&by_module(&read(&library))),
        [
            ("leaf", vec!["C2"]),
            ("mid", vec!["C9"]),
            ("first", vec!["Z"])
        ]
    );
    assert_eq!(standing(&library, &pdk()), Ok(vec![]));
}

#[test]
fn the_plates_that_stand_turned_in_the_top_cells_frame() {
    assert_eq!(
        standing(&library(), &pdk()),
        Ok(vec![
            (-58200, 103, -50200, 5103),
            (-50000, 3, -42000, 5003),
            (-8093, 10211, -93, 15211),
            (-7993, -14989, 7, -9989),
            (1, 1, 8001, 5001),
        ])
    );
}

#[test]
fn the_plates_from_another_top_or_a_missing_one() {
    let mut library = library();
    library.top = "mid".to_owned();
    assert_eq!(
        standing(&library, &pdk()),
        Ok(vec![(0, 10000, 8000, 15000), (100, -15200, 8100, -10200)])
    );
    library.top = "none".to_owned();
    assert_eq!(standing(&library, &pdk()), Ok(vec![]));
}

#[test]
fn a_plate_placed_past_64_bits_is_refused() {
    let mut library = library();
    library.top = "far".to_owned();
    library.cells.push(geometry_cell(
        "far",
        Geometry {
            placements: vec![placement("F", "leaf", i64::MAX, 0, 0, false)],
            ..Default::default()
        },
    ));
    assert_eq!(
        standing(&library, &pdk()),
        Err(Refusal::Overflow(
            "(9223372036854775807, 0, 9223372036854783807, 5000)".to_owned()
        ))
    );
}

#[test]
fn a_cell_that_places_itself_is_refused() {
    let mut library = library();
    library.top = "loop".to_owned();
    library.cells.push(geometry_cell(
        "loop",
        Geometry {
            placements: vec![placement("L", "back", 0, 0, 0, false)],
            ..Default::default()
        },
    ));
    library.cells.push(geometry_cell(
        "back",
        Geometry {
            placements: vec![placement("B", "loop", 0, 0, 0, false)],
            ..Default::default()
        },
    ));
    assert_eq!(
        standing(&library, &pdk()),
        Err(Refusal::Cycle("loop".to_owned()))
    );
}

#[test]
fn the_turned_capacitors_alone_are_swapped() {
    let capacitor = |name: &str| Device {
        name: name.to_owned(),
        kind: Some(device::Kind::from(PdkCapacitor {
            width_nm: 5000,
            length_nm: 8000,
            ..Default::default()
        })),
        ..Default::default()
    };
    let resistor = Device {
        name: "R1".to_owned(),
        kind: Some(device::Kind::from(PdkResistor {
            width_nm: 1000,
            length_nm: 4000,
            ..Default::default()
        })),
        ..Default::default()
    };
    let mut module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices: vec![capacitor("C1"), resistor.clone(), capacitor("C2")],
            ..Default::default()
        }))),
        ..Default::default()
    };
    assert_eq!(swapped(&module, &["C1", "R1"]), [0]);
    swap(&mut module, &["C1", "R1"]);
    let Some(module::Body::Netlist(netlist)) = &module.body else {
        panic!("no netlist");
    };
    let sizes: Vec<(i64, i64)> = (netlist.devices.iter())
        .filter_map(|d| match &d.kind {
            Some(device::Kind::PdkCapacitor(c)) => Some((c.width_nm, c.length_nm)),
            _ => None,
        })
        .collect();
    assert_eq!(sizes, [(8000, 5000), (5000, 8000)]);
    assert_eq!(netlist.devices[1], resistor);
}

/// The flat extraction's cards: X0 and X1 on the turned plate (X1 at its
/// corner, with a comment), X2 of the class's cell rather than its
/// extracted one, its length first, on it too, X3 just beside it, and a
/// resistor.
fn cards() -> Vec<(&'static str, &'static str, Vec<&'static str>)> {
    let x = "cap_mim_2f0_m4m5_noshield";
    vec![
        (
            "X0",
            x,
            vec!["X0", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        (
            "X1",
            x,
            vec!["X1", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        (
            "X2",
            "cap_mim_2f0fF",
            vec!["X2", "p", "r", "cap_mim_2f0fF", "c_length=1u", "c_width=2u"],
        ),
        (
            "X3",
            x,
            vec!["X3", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        ("R1", "10", vec!["R1", "p", "q", "10"]),
    ]
}

fn read_cards<'a>(cards: &'a [(&'a str, &'a str, Vec<&'a str>)]) -> Vec<Card<'a>> {
    (cards.iter())
        .map(|(name, cell, words)| Card {
            name,
            cell,
            words: &words[..],
        })
        .collect()
}

const POINTS: [(&str, (i64, i64)); 5] = [
    ("X0", (0, 0)),
    ("X1", (8000, 5000)),
    ("X2", (5, 5)),
    ("X3", (8001, 0)),
    ("Q", (0, 0)),
];

#[test]
fn the_capacitors_on_turned_plates_are_swapped_back() {
    let given = cards();
    let found = intended(&read_cards(&given), &pdk(), &POINTS, &[(0, 0, 8000, 5000)]);
    let x = "cap_mim_2f0_m4m5_noshield";
    let words = |w: &[&str]| Some(w.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>());
    assert_eq!(
        found,
        Ok(Some(vec![
            words(&["X0", "p", "q", x, "c_width=5u", "c_length=8u"]),
            words(&["X1", "p", "q", x, "c_width=5u", "c_length=8u"]),
            words(&["X2", "p", "r", "cap_mim_2f0fF", "c_length=2u", "c_width=1u"]),
            None,
            None,
        ]))
    );
}

#[test]
fn none_swapped_keeps_the_extraction() {
    let given = cards();
    assert_eq!(
        intended(
            &read_cards(&given),
            &pdk(),
            &[("X3", (8001, 0))],
            &[(0, 0, 8000, 5000)]
        ),
        Ok(None)
    );
}

#[test]
fn a_swapped_card_without_its_width_is_a_missing_key() {
    let x = "cap_mim_2f0_m4m5_noshield";
    let given = [("X0", x, vec!["X0", "p", "q", x, "c_length=5u"])];
    assert_eq!(
        intended(
            &read_cards(&given),
            &pdk(),
            &[("X0", (0, 0))],
            &[(0, 0, 1, 1)]
        ),
        Err(MissingKey("c_width".to_owned()))
    );
    // A card of another cell that shares a swapped card's name.
    let given = [
        (
            "X0",
            x,
            vec!["X0", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        ("X0", "res", vec!["X0", "p", "q", "res"]),
    ];
    assert_eq!(
        intended(
            &read_cards(&given),
            &pdk(),
            &[("X0", (0, 0))],
            &[(0, 0, 1, 1)]
        ),
        Err(MissingKey("res".to_owned()))
    );
}

#[test]
fn a_hierarchy_deeper_than_any_stack_is_walked() {
    // A chain of 30,000 cells, each placing the next 1 nm right of it, the
    // last a plate that it turns, which the Python's recursion couldn't
    // walk and a recursive walk would overflow the thread's stack on.
    let depth = 30_000;
    let mut cells: Vec<Cell> = (0..depth - 1)
        .map(|k| {
            geometry_cell(
                &format!("c{k}"),
                Geometry {
                    placements: vec![placement("X", &format!("c{}", k + 1), 1, 0, 0, false)],
                    ..Default::default()
                },
            )
        })
        .collect();
    cells.push(geometry_cell(
        &format!("c{}", depth - 1),
        Geometry {
            shapes: vec![shape(PLATE, rect(0, 0, 8000, 5000))],
            turned: vec![turned("C1", 90, false, vec![rect(0, 0, 8000, 5000)])],
            ..Default::default()
        },
    ));
    let library = Library {
        top: "c0".to_owned(),
        cells,
        ..Default::default()
    };
    let shift = depth - 1;
    assert_eq!(
        standing(&library, &pdk()),
        Ok(vec![(shift, 0, 8000 + shift, 5000)])
    );
}

/// The old turned_test.py's library: the pair's cell, which turns C1 a
/// quarter, its top plate 8 um along x, and R1 three quarters, mirrored,
/// beside C2's upright plate, 5 um along x; and `two`, which places the
/// pair as X1 at the origin and X2 at x = 100 um, each turned and mirrored
/// as given.
fn pairs(x1: (i32, bool), x2: (i32, bool)) -> Library {
    let c1 = rect(0, 0, 8000, 5000);
    let pair = geometry_cell(
        "pair",
        Geometry {
            shapes: vec![
                shape(PLATE, c1.clone()),
                shape(PLATE, rect(10000, 0, 15000, 8000)),
            ],
            turned: vec![
                turned("C1", 90, false, vec![c1]),
                turned("R1", 270, true, vec![]),
            ],
            ..Default::default()
        },
    );
    let two = geometry_cell(
        "two",
        Geometry {
            placements: vec![
                placement("X1", "pair", 0, 0, x1.0, x1.1),
                placement("X2", "pair", 100_000, 0, x2.0, x2.1),
            ],
            ..Default::default()
        },
    );
    Library {
        top: "two".to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![pair, two],
        ..Default::default()
    }
}

#[test]
fn the_pairs_plates_stand_as_their_placements_compose_the_turns() {
    // The old turned_test.py's `StandingTest`. X1 turned a quarter: C2's
    // plate, which its cell doesn't turn, stands turned, (x, y) to (-y, x);
    // C1's, which it turns, is turned twice, which swaps nothing. X2 half
    // turned and mirrored, (x, y) to (-x, y), then moved 100 um: C1's, as
    // its own cell turns it.
    assert_eq!(
        standing(&pairs((90, false), (180, true)), &pdk()),
        Ok(vec![(-8000, 10_000, 0, 15_000), (92_000, 0, 100_000, 5000)])
    );
    // A mirror turns nothing a quarter.
    assert_eq!(
        standing(&pairs((0, true), (0, false)), &pdk()),
        Ok(vec![(0, -5000, 8000, 0), (100_000, 0, 108_000, 5000)])
    );
    // Nested placements compose: the top places `two` turned a quarter, as
    // X9; X1, turned there too, is turned twice, so C1 stands turned as its
    // cell turns it, and X2, upright there, once, so C2 stands turned.
    let mut nested = pairs((90, false), (0, false));
    nested.cells.push(geometry_cell(
        "top",
        Geometry {
            placements: vec![placement("X9", "two", 0, 0, 90, false)],
            ..Default::default()
        },
    ));
    nested.top = "top".to_owned();
    assert_eq!(
        standing(&nested, &pdk()),
        Ok(vec![(-8000, -5000, 0, 0), (-8000, 110_000, 0, 115_000)])
    );
    // A black box, the pair's cell of GDS, is left out.
    let mut boxed = pairs((90, false), (0, false));
    boxed.cells[0] = Cell {
        name: "pair".to_owned(),
        body: Some(cell::Body::ExternalGds(Box::<ExternalGds>::default())),
        ..Default::default()
    };
    assert_eq!(standing(&boxed, &pdk()), Ok(vec![]));
}

#[test]
fn a_parent_composes_its_leafs_turn() {
    // The old cell_test.py's `test_a_parent_composes_a_reloaded_leafs_turn`,
    // its plates: a leaf that turns C1 a quarter, mirrored, stands it turned
    // alone; a parent that places it turned another quarter, moved 1 um
    // along x, stands C1 upright and C2, which the leaf doesn't turn,
    // turned, (x, y) to (-y, x), then moved.
    let (c1, c2) = (rect(0, 0, 8000, 5000), rect(10_000, 0, 15_000, 8000));
    let leaf = geometry_cell(
        "leaf",
        Geometry {
            shapes: vec![shape(PLATE, c1.clone()), shape(PLATE, c2)],
            turned: vec![turned("C1", 90, true, vec![c1])],
            ..Default::default()
        },
    );
    let parent = geometry_cell(
        "parent",
        Geometry {
            placements: vec![placement("X1", "leaf", 1000, 0, 90, false)],
            ..Default::default()
        },
    );
    let library = |top: &str| Library {
        top: top.to_owned(),
        pdk: "gf180mcuD".to_owned(),
        cells: vec![leaf.clone(), parent.clone()],
        ..Default::default()
    };
    assert_eq!(
        standing(&library("parent"), &pdk()),
        Ok(vec![(-7000, 10_000, 1000, 15_000)])
    );
    assert_eq!(
        standing(&library("leaf"), &pdk()),
        Ok(vec![(0, 0, 8000, 5000)])
    );
}

#[test]
fn a_capacitor_on_a_turned_plate_alone_is_swapped_back() {
    // The old turned_test.py's `IntendedTest`: two in parallel on p and q,
    // both read 8 by 5: X0, on a plate that stands turned, a 5 by 8 turned;
    // X1, beside it, an 8 by 5 upright, which keeps its figures, though its
    // nets are X0's; and X2, on p and r, beside them. With no card's point,
    // none is swapped.
    let x = "cap_mim_2f0_m4m5_noshield";
    let given = [
        (
            "X0",
            x,
            vec!["X0", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        (
            "X1",
            x,
            vec!["X1", "p", "q", x, "c_width=8u", "c_length=5u"],
        ),
        (
            "X2",
            x,
            vec!["X2", "p", "r", x, "c_width=8u", "c_length=5u"],
        ),
    ];
    let points = [("X0", (0, 0)), ("X1", (20_000, 0)), ("X2", (40_000, 0))];
    let plates = [(0, 0, 8000, 5000)];
    let swapped = ["X0", "p", "q", x, "c_width=5u", "c_length=8u"];
    assert_eq!(
        intended(&read_cards(&given), &pdk(), &points, &plates),
        Ok(Some(vec![
            Some(swapped.iter().map(|s| (*s).to_owned()).collect()),
            None,
            None,
        ]))
    );
    assert_eq!(
        intended(&read_cards(&given[..1]), &pdk(), &[], &plates),
        Ok(None)
    );
    // The old turned_test.py's `BoundaryTest.test_what_they_take`: X0 alone,
    // at a corner of a plate 1 nm square that stands turned, is swapped; with
    // no point and no plate, none is.
    let alone = read_cards(&given[..1]);
    assert_eq!(
        intended(&alone, &pdk(), &[("X0", (0, 0))], &[(0, 0, 1, 1)]),
        Ok(Some(vec![Some(
            swapped.iter().map(|s| (*s).to_owned()).collect()
        )]))
    );
    assert_eq!(intended(&alone, &pdk(), &[], &[]), Ok(None));
}
