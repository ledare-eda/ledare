// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The guard rings' answers, each the old techniques.py's on the same
//! shapes before its port (scratch's generator ran it on these seeded
//! rings), and their corners: a column left out by its layer and
//! rectangle, no rings read nothing, and a tap reads the implants and wells
//! near it alone, counted.

use std::convert::Infallible;

use super::*;
use crate::index::READ;
use ledare_literals::quoted;

type Edges = (i64, i64, i64, i64);
type Given = (&'static str, Edges, &'static str);
type Answer = Result<&'static [&'static str], (&'static str, &'static str)>;

fn r((x0, y0, x1, y1): Edges) -> Rect {
    Rect::new(x0, y0, x1, y1)
}

fn metal(given: &[Given]) -> Vec<Metal<'static>> {
    (given.iter())
        .map(|&(layer, edges, net)| Metal {
            layer,
            rect: r(edges),
            net,
            relaxed_strip: false,
            layer_read: true,
            net_read: true,
        })
        .collect()
}

/// A refusal as Python raised it: its type's name and its words.
fn raised(refusal: Refusal<Infallible>) -> (String, String) {
    match refusal {
        Refusal::Key(key) => ("KeyError".to_owned(), format!("'{key}'")),
        Refusal::Arithmetic(failure) => (failure.class().to_owned(), failure.to_string()),
        Refusal::Value(words) => ("ValueError".to_owned(), words),
        Refusal::Index(words) => ("IndexError".to_owned(), words.to_owned()),
        Refusal::Empty(empty) => ("ValueError".to_owned(), empty.to_string()),
        other => ("Other".to_owned(), format!("{other:?}")),
    }
}

fn compared(found: Result<Vec<String>, Refusal<Infallible>>, answer: &Answer, case: usize) {
    match (found, answer) {
        (Ok(found), Ok(expected)) => assert_eq!(found, *expected, "case {case}"),
        (Err(refusal), Err((kind, words))) => {
            assert_eq!(
                raised(refusal),
                (kind.to_string(), words.to_string()),
                "case {case}"
            )
        }
        (found, answer) => panic!(
            "case {case}: {:?} against {answer:?}",
            found.map_err(raised)
        ),
    }
}

/// A ring's name, net, kind, tap rows, rows and columns.
type RingGiven = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static [&'static str],
    &'static [Edges],
);

pub(super) struct Case {
    shapes: &'static [Given],
    rows: &'static [(&'static str, Edges, bool)],
    rings: &'static [RingGiven],
    answer: Answer,
}

#[test]
fn a_column_is_left_out_by_its_layer_and_rectangle() {
    let (a, b) = (Rect::new(0, 0, 10, 10), Rect::new(20, 0, 30, 10));
    let shapes = [("m1", a), ("tap", a), ("m1", b), ("m1", a)];
    let rects: Vec<Rect> = shapes.iter().map(|(_, r)| *r).collect();
    let mut asked = Vec::new();
    let kept = without_columns(&rects, &[("m1", a)], |i| {
        asked.push(i);
        Ok::<_, Infallible>(shapes[i].0)
    });
    assert_eq!(kept, Ok(vec![1, 2]));
    // A layer asked only of a shape whose rectangle is a column's.
    assert_eq!(asked, vec![0, 1, 3]);
}

#[test]
fn no_rings_read_nothing() {
    let shapes = metal(&[("tap", (0, 0, 1, 1), "vss")]);
    let found: Result<_, Refusal<Infallible>> = unringed(&shapes, &[], &[], &mut |n| Ok(quoted(n)));
    assert_eq!(found, Ok(Vec::new()));
}

#[test]
fn the_rings_answer_as_the_python_did() {
    for (k, case) in cases().iter().enumerate() {
        let rows: Vec<Row<'_>> = (case.rows.iter())
            .map(|&(name, active, transistors)| Row {
                name,
                active: r(active),
                transistors,
            })
            .collect();
        let rings: Vec<Ring<'_>> = (case.rings.iter())
            .map(|&(name, net, kind, taps, rows, columns)| Ring {
                name,
                net,
                kind,
                taps: taps.to_vec(),
                rows: rows.to_vec(),
                columns: columns.iter().map(|c| r(*c)).collect(),
            })
            .collect();
        compared(
            unringed(&metal(case.shapes), &rows, &rings, &mut |n| Ok(quoted(n))),
            &case.answer,
            k,
        );
    }
}

#[test]
fn a_tap_reads_the_implants_and_wells_near_it_alone() {
    // A ring whose bottom row of taps is n pieces, each under its own p+
    // implant, beside an n-well each: each tap reads those near it, so that
    // four times the taps read about four times as much, where the Python
    // read every implant and well against every tap.
    let mut reads = Vec::new();
    for n in [500i64, 2000] {
        let mut given: Vec<Metal<'static>> = Vec::new();
        for k in 0..n {
            let x = k * 1000;
            let shape = |layer: &'static str, rect: Rect, net: &'static str| Metal {
                layer,
                rect,
                net,
                relaxed_strip: false,
                layer_read: true,
                net_read: true,
            };
            given.push(shape("tap", Rect::new(x, 0, x + 500, 500), "vss"));
            given.push(shape("pplus", Rect::new(x - 50, -50, x + 550, 550), ""));
            given.push(shape("nwell", Rect::new(x, 2000, x + 500, 2500), ""));
        }
        let rows = [Row {
            name: "r",
            active: Rect::new(0, 1000, 1000, 1500),
            transistors: false,
        }];
        let rings = [Ring {
            name: "g",
            net: "vss",
            kind: "ptap",
            taps: vec!["r"],
            rows: vec![],
            columns: vec![Rect::new(0, 0, n * 1000, 500)],
        }];
        READ.with(|r| r.set(0));
        let found = unringed::<Infallible>(&given, &rows, &rings, &mut |n| Ok(quoted(n)));
        assert_eq!(found, Ok(Vec::new()));
        reads.push(READ.with(std::cell::Cell::get));
    }
    assert!(reads[0] > 0, "the taps' work is counted");
    assert!(
        reads[1] <= 5 * reads[0],
        "{} read of 2,000 taps against {} of 500",
        reads[1],
        reads[0]
    );
}

pub(super) fn cases() -> Vec<Case> {
    vec![
        Case {
            shapes: &[
                ("m1", (5000, -500, 5500, 2000), "vss"),
                ("tap", (5000, -500, 5500, 2000), "vss"),
                ("pplus", (-1500, -500, -1000, 2000), ""),
                ("nplus", (-1600, 1900, 5600, 2600), ""),
                ("tap", (-1500, -1000, 5500, -500), "vss"),
                ("tap", (-1500, 2000, 5500, 2500), "vss"),
                ("tap", (-1500, -1000, 5500, -500), "vss"),
                ("tap", (-1500, -500, -1000, 2000), "vss"),
                ("m1", (-1500, 2000, 5500, 2500), "vss"),
                ("pplus", (4950, -550, 5550, 2050), ""),
                ("tap", (5000, -500, 5500, 2000), "vss"),
                ("diff", (0, 0, 3470, 1000), ""),
                ("m1", (-1500, -1000, 5500, -500), "vss"),
                ("tap", (-1500, 2000, 5500, 2500), "vss"),
                ("m1", (5000, -500, 5500, 2000), "vss"),
                ("m1", (-1500, -500, -1000, 2000), "vss"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (-1500, 2000, 5500, 2500), "vss"),
                ("m1", (-1500, -500, -1000, 2000), "vss"),
                ("pplus", (-1600, 1900, 5600, 2600), ""),
                ("tap", (-1500, -500, -1000, 2000), "vss"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (-1500, -1000, 5500, -500), "vss"),
            ],
            rows: &[("r0", (0, 0, 3470, 1000), false)],
            rings: &[
                (
                    "g0",
                    "vss",
                    "ptap",
                    &["r0"],
                    &["r0"],
                    &[(-1500, -500, -1000, 2000), (5000, -500, 5500, 2000)],
                ),
                (
                    "g1",
                    "vss",
                    "ntap",
                    &["r0"],
                    &["r0"],
                    &[(-1500, -500, -1000, 2000), (5000, -500, 5500, 2000)],
                ),
            ],
            answer: Ok(&[
                "guard ring 'g0' on vss: 4 of its 4 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g1' on vss: 4 of its 4 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
            ]),
        },
        Case {
            shapes: &[
                ("nwell", (-2000, -1500, 2810, 7000), ""),
                ("diff", (0, 2000, 2570, 3000), ""),
                ("diff", (0, 4000, 1980, 5000), ""),
                ("diff", (0, 0, 3080, 1000), ""),
            ],
            rows: &[
                ("r0", (0, 0, 3080, 1000), true),
                ("r1", (0, 2000, 2570, 3000), false),
                ("r2", (0, 4000, 1980, 5000), true),
            ],
            rings: &[],
            answer: Ok(&[]),
        },
        Case {
            shapes: &[
                ("m1", (-1500, -500, -1000, 4000), "vss"),
                ("m1", (-1500, -1000, 5500, -500), "vss"),
                ("m1", (-1500, 4000, 5500, 4500), "vss"),
                ("nplus", (5000, -500, 5500, 4000), ""),
                ("tap", (5000, -500, 5500, 4000), "vss"),
                ("diff", (0, 0, 3650, 1000), ""),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("tap", (-1500, 4000, 5500, 4500), "vss"),
                ("m1", (5000, -500, 5500, 4000), "vss"),
                ("nwell", (-2000, -1500, 740, 5000), ""),
                ("tap", (-1500, -1000, 5500, -500), "vss"),
                ("nplus", (-1500, -500, -1000, 4000), ""),
                ("diff", (0, 2000, 3090, 3000), ""),
                ("tap", (-1500, -500, -1000, 4000), "vss"),
                ("pplus", (-1600, 3900, 5600, 4600), ""),
            ],
            rows: &[
                ("r0", (0, 0, 3650, 1000), true),
                ("r1", (0, 2000, 3090, 3000), false),
            ],
            rings: &[(
                "g0",
                "vss",
                "ptap",
                &["r0", "r1"],
                &["r0"],
                &[(-1500, -500, -1000, 4000), (5000, -500, 5500, 4000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vss: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g0' on vss: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (3.65, 1) um reaches outside it",
                "guard ring 'g0' on vss: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (3.65, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("diff", (0, 2000, 2260, 3000), ""),
                ("m1", (5000, -500, 5500, 4000), "vdd"),
                ("m1", (-1500, 4000, 5500, 4500), "vdd"),
                ("pplus", (-1550, -550, -950, 4050), ""),
                ("tap", (-1500, 4000, 5500, 4500), "vdd"),
                ("tap", (5000, -500, 5500, 4000), "vdd"),
                ("m1", (-1500, -500, -1000, 4000), "vdd"),
                ("pplus", (5000, -500, 5500, 4000), ""),
                ("nplus", (-1600, 3900, 5600, 4600), ""),
                ("tap", (-1500, -500, -1000, 4000), "vdd"),
                ("diff", (0, 0, 1370, 1000), ""),
            ],
            rows: &[
                ("r0", (0, 0, 1370, 1000), true),
                ("r1", (0, 2000, 2260, 3000), true),
            ],
            rings: &[(
                "g0",
                "vdd",
                "ntap",
                &["r1", "r0"],
                &["r0"],
                &[(-1500, -500, -1000, 4000), (5000, -500, 5500, 4000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.37, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.37, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("pplus", (-1500, -500, -1000, 6000), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("pplus", (-1550, -550, -950, 6050), ""),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("diff", (0, 0, 3940, 1000), ""),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("diff", (0, 4000, 2250, 5000), ""),
                ("m1", (-1500, -500, -1000, 6000), "vdd"),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("pplus", (4950, -550, 5550, 6050), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("diff", (0, 2000, 1740, 3000), ""),
                ("nplus", (-1600, 5900, 5600, 6600), ""),
            ],
            rows: &[
                ("r0", (0, 0, 3940, 1000), true),
                ("r1", (0, 2000, 1740, 3000), true),
                ("r2", (0, 4000, 2250, 5000), true),
            ],
            rings: &[
                (
                    "g0",
                    "vdd",
                    "ntap",
                    &["r0", "r2"],
                    &["r1", "r0"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
                (
                    "g1",
                    "vdd",
                    "ptap",
                    &["r1", "nowhere"],
                    &["r0", "r1", "r2"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
            ],
            answer: Err(("KeyError", "'nowhere'")),
        },
        Case {
            shapes: &[
                ("tap", (-1500, -500, -1000, 4000), "vdd"),
                ("m1", (-1500, -500, -1000, 4000), "vdd"),
                ("diff", (0, 2000, 2920, 3000), ""),
                ("tap", (5000, -500, 5500, 4000), "vdd"),
                ("diff", (0, 0, 2300, 1000), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("nplus", (-1500, -500, -1000, 4000), ""),
                ("pplus", (5000, -500, 5500, 4000), ""),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (5000, -500, 5500, 4000), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
            ],
            rows: &[
                ("r0", (0, 0, 2300, 1000), true),
                ("r1", (0, 2000, 2920, 3000), true),
            ],
            rings: &[(
                "g0",
                "vdd",
                "other",
                &["r1", "r0"],
                &["r0"],
                &[(-1500, -500, -1000, 4000), (5000, -500, 5500, 4000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (2.3, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (2.3, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("diff", (0, 0, 2800, 1000), ""),
                ("diff", (0, 4000, 1120, 5000), ""),
                ("diff", (0, 2000, 2120, 3000), ""),
            ],
            rows: &[
                ("r0", (0, 0, 2800, 1000), true),
                ("r1", (0, 2000, 2120, 3000), false),
                ("r2", (0, 4000, 1120, 5000), false),
            ],
            rings: &[],
            answer: Ok(&[]),
        },
        Case {
            shapes: &[
                ("pplus", (5000, -500, 5500, 2000), ""),
                ("tap", (-1500, -500, -1000, 2000), "vdd"),
                ("m1", (-1500, -500, -1000, 2000), "vdd"),
                ("tap", (5000, -500, 5500, 2000), "vdd"),
                ("pplus", (-1550, -550, -950, 2050), ""),
                ("m1", (5000, -500, 5500, 2000), "vdd"),
                ("diff", (0, 0, 1970, 1000), ""),
            ],
            rows: &[("r0", (0, 0, 1970, 1000), true)],
            rings: &[(
                "g0",
                "vdd",
                "ptap",
                &["r0"],
                &["r0"],
                &[(-1500, -500, -1000, 2000), (5000, -500, 5500, 2000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.97, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.97, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("m1", (-1500, 4000, 5500, 4500), "vdd"),
                ("nplus", (-1550, -550, -950, 4050), ""),
                ("tap", (-1500, 4000, 5500, 4500), "vdd"),
                ("tap", (5000, -500, 5500, 4000), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (-1500, -500, -1000, 4000), "vdd"),
                ("pplus", (-1600, 3900, 5600, 4600), ""),
                ("diff", (0, 2000, 1830, 3000), ""),
                ("nplus", (5000, -500, 5500, 4000), ""),
                ("diff", (0, 0, 1390, 1000), ""),
                ("m1", (-1500, -500, -1000, 4000), "vdd"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
            ],
            rows: &[
                ("r0", (0, 0, 1390, 1000), true),
                ("r1", (0, 2000, 1830, 3000), false),
            ],
            rings: &[(
                "g0",
                "vdd",
                "ptap",
                &["r1", "r0"],
                &["r1"],
                &[(-1500, -500, -1000, 4000), (5000, -500, 5500, 4000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
            ]),
        },
        Case {
            shapes: &[
                ("tap", (5000, -500, 5500, 6000), "vss"),
                ("m1", (5000, -500, 5500, 6000), "vss"),
                ("tap", (-1500, -1000, 5500, -500), "vss"),
                ("nplus", (5000, -500, 5500, 6000), ""),
                ("diff", (0, 0, 1750, 1000), ""),
                ("m1", (-1500, -1000, 5500, -500), "vss"),
                ("diff", (0, 2000, 3530, 3000), ""),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (-1500, -500, -1000, 6000), "vss"),
                ("diff", (0, 4000, 2640, 5000), ""),
                ("tap", (-1500, -500, -1000, 6000), "vss"),
            ],
            rows: &[
                ("r0", (0, 0, 1750, 1000), true),
                ("r1", (0, 2000, 3530, 3000), false),
                ("r2", (0, 4000, 2640, 5000), true),
            ],
            rings: &[(
                "g0",
                "vss",
                "ptap",
                &["r1", "r2"],
                &["r0", "r1"],
                &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vss: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g0' on vss: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.75, 1) um reaches outside it",
                "guard ring 'g0' on vss: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.75, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("pplus", (-1500, -500, -1000, 6000), ""),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("m1", (-1500, -500, -1000, 6000), "vdd"),
                ("diff", (0, 2000, 1730, 3000), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("pplus", (5000, -500, 5500, 6000), ""),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("diff", (0, 4000, 3840, 5000), ""),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("nplus", (-1550, -550, -950, 6050), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("diff", (0, 0, 2720, 1000), ""),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
            ],
            rows: &[
                ("r0", (0, 0, 2720, 1000), true),
                ("r1", (0, 2000, 1730, 3000), true),
                ("r2", (0, 4000, 3840, 5000), false),
            ],
            rings: &[
                (
                    "g0",
                    "vdd",
                    "ntap",
                    &["r2", "r1"],
                    &["r1"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
                (
                    "g1",
                    "vdd",
                    "other",
                    &["r0", "r2"],
                    &["r1"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
            ],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 4 of its 4 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r1', whose diffusion from (0, 2) to (1.73, 3) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r1', whose diffusion from (0, 2) to (1.73, 3) um reaches outside it",
                "guard ring 'g1' on vdd: 4 of its 4 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g1' on vdd: its tap isn't closed around row 'r1', whose diffusion from (0, 2) to (1.73, 3) um reaches outside it",
                "guard ring 'g1' on vdd: its m1 isn't closed around row 'r1', whose diffusion from (0, 2) to (1.73, 3) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("diff", (0, 2000, 2820, 3000), ""),
                ("nplus", (-1600, 5900, 5600, 6600), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("diff", (0, 4000, 2850, 5000), ""),
                ("diff", (0, 0, 3080, 1000), ""),
                ("m1", (-1500, -500, -1000, 6000), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("nwell", (-2000, -1500, 3510, 7000), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (-1500, -500, -1000, 6000), "vdd"),
                ("nplus", (5000, -500, 5500, 6000), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
            ],
            rows: &[
                ("r0", (0, 0, 3080, 1000), true),
                ("r1", (0, 2000, 2820, 3000), true),
                ("r2", (0, 4000, 2850, 5000), true),
            ],
            rings: &[
                (
                    "g0",
                    "vdd",
                    "ntap",
                    &["r0", "r2"],
                    &["r0", "r2", "r1"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
                (
                    "g1",
                    "vdd",
                    "ptap",
                    &["r2", "r0"],
                    &["r2", "r1", "r0"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
            ],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 4 of its 4 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (3.08, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (3.08, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.85, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.85, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r1', whose diffusion from (0, 2) to (2.82, 3) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r1', whose diffusion from (0, 2) to (2.82, 3) um reaches outside it",
                "guard ring 'g1' on vdd: 4 of its 4 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g1' on vdd: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.85, 5) um reaches outside it",
                "guard ring 'g1' on vdd: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.85, 5) um reaches outside it",
                "guard ring 'g1' on vdd: its tap isn't closed around row 'r1', whose diffusion from (0, 2) to (2.82, 3) um reaches outside it",
                "guard ring 'g1' on vdd: its m1 isn't closed around row 'r1', whose diffusion from (0, 2) to (2.82, 3) um reaches outside it",
                "guard ring 'g1' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (3.08, 1) um reaches outside it",
                "guard ring 'g1' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (3.08, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("tap", (5000, -500, 5500, 2000), "vdd"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (-1500, 2000, 5500, 2500), "vdd"),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("diff", (0, 0, 3610, 1000), ""),
                ("tap", (-1500, 2000, 5500, 2500), "vdd"),
                ("nplus", (-1600, 1900, 5600, 2600), ""),
                ("nwell", (-2000, -1500, 2450, 3000), ""),
                ("m1", (-1500, -500, -1000, 2000), "vdd"),
                ("nplus", (5000, -500, 5500, 2000), ""),
                ("m1", (5000, -500, 5500, 2000), "vdd"),
                ("tap", (-1500, -500, -1000, 2000), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
            ],
            rows: &[("r0", (0, 0, 3610, 1000), true)],
            rings: &[(
                "g0",
                "vdd",
                "ntap",
                &["r0"],
                &["r0"],
                &[(-1500, -500, -1000, 2000), (5000, -500, 5500, 2000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (3.61, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (3.61, 1) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("diff", (0, 0, 1840, 1000), ""),
                ("tap", (-1500, 6000, 5500, 6500), "vss"),
                ("nplus", (5000, -500, 5500, 6000), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("pplus", (-1500, -500, -1000, 6000), ""),
                ("tap", (5000, -500, 5500, 6000), "vss"),
                ("diff", (0, 4000, 2290, 5000), ""),
                ("nplus", (-1500, -500, -1000, 6000), ""),
                ("tap", (-1500, -500, -1000, 6000), "vss"),
                ("m1", (-1500, 6000, 5500, 6500), "vss"),
                ("m1", (5000, -500, 5500, 6000), "vss"),
                ("diff", (0, 2000, 2410, 3000), ""),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("nplus", (-1600, 5900, 5600, 6600), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("nplus", (-1600, 5900, 5600, 6600), ""),
                ("nwell", (-2000, -1500, 5340, 7000), ""),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("pplus", (4950, -550, 5550, 6050), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
            ],
            rows: &[
                ("r0", (0, 0, 1840, 1000), true),
                ("r1", (0, 2000, 2410, 3000), false),
                ("r2", (0, 4000, 2290, 5000), true),
            ],
            rings: &[
                (
                    "g0",
                    "vdd",
                    "ptap",
                    &["r1", "r0"],
                    &["r1", "r2", "r0"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
                (
                    "g1",
                    "vss",
                    "ntap",
                    &["r2", "r0"],
                    &["r1", "r0", "r2"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
            ],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.29, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.29, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.84, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.84, 1) um reaches outside it",
                "guard ring 'g1' on vss: 2 of its 2 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g1' on vss: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.84, 1) um reaches outside it",
                "guard ring 'g1' on vss: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.84, 1) um reaches outside it",
                "guard ring 'g1' on vss: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.29, 5) um reaches outside it",
                "guard ring 'g1' on vss: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.29, 5) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("nplus", (-1500, -500, -1000, 6000), ""),
                ("pplus", (5000, -500, 5500, 6000), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("diff", (0, 2000, 1350, 3000), ""),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("diff", (0, 4000, 2690, 5000), ""),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("diff", (0, 0, 1760, 1000), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("pplus", (-1550, -550, -950, 6050), ""),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("nplus", (4950, -550, 5550, 6050), ""),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("m1", (-1500, -500, -1000, 6000), "vdd"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("pplus", (-1600, -1100, 5600, -400), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
            ],
            rows: &[
                ("r0", (0, 0, 1760, 1000), true),
                ("r1", (0, 2000, 1350, 3000), true),
                ("r2", (0, 4000, 2690, 5000), true),
            ],
            rings: &[
                (
                    "g0",
                    "vdd",
                    "ntap",
                    &["r0", "r1"],
                    &["r2", "r0"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
                (
                    "g1",
                    "vdd",
                    "ptap",
                    &["r1", "r2"],
                    &["r2"],
                    &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
                ),
            ],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 4 of its 4 taps aren't a well's n+ tap in their n-well, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.69, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.69, 5) um reaches outside it",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (1.76, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (1.76, 1) um reaches outside it",
                "guard ring 'g1' on vdd: 4 of its 4 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g1' on vdd: its tap isn't closed around row 'r2', whose diffusion from (0, 4) to (2.69, 5) um reaches outside it",
                "guard ring 'g1' on vdd: its m1 isn't closed around row 'r2', whose diffusion from (0, 4) to (2.69, 5) um reaches outside it",
            ]),
        },
        Case {
            shapes: &[
                ("diff", (0, 0, 3480, 1000), ""),
                ("pplus", (5000, -500, 5500, 6000), ""),
                ("tap", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (-1500, -1000, 5500, -500), "vdd"),
                ("m1", (-1500, 6000, 5500, 6500), "vdd"),
                ("tap", (-1500, 6000, 5500, 6500), "vdd"),
                ("nplus", (-1600, -1100, 5600, -400), ""),
                ("m1", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (5000, -500, 5500, 6000), "vdd"),
                ("tap", (-1500, -500, -1000, 6000), "vdd"),
                ("diff", (0, 4000, 3800, 5000), ""),
                ("pplus", (-1600, 5900, 5600, 6600), ""),
                ("diff", (0, 2000, 3370, 3000), ""),
            ],
            rows: &[
                ("r0", (0, 0, 3480, 1000), true),
                ("r1", (0, 2000, 3370, 3000), false),
                ("r2", (0, 4000, 3800, 5000), false),
            ],
            rings: &[(
                "g0",
                "vdd",
                "ptap",
                &["r1", "r2"],
                &["r0", "r2"],
                &[(-1500, -500, -1000, 6000), (5000, -500, 5500, 6000)],
            )],
            answer: Ok(&[
                "guard ring 'g0' on vdd: 2 of its 2 taps aren't a substrate's p+ tap outside n-wells, the type of its rows' region",
                "guard ring 'g0' on vdd: its tap isn't closed around row 'r0', whose diffusion from (0, 0) to (3.48, 1) um reaches outside it",
                "guard ring 'g0' on vdd: its m1 isn't closed around row 'r0', whose diffusion from (0, 0) to (3.48, 1) um reaches outside it",
            ]),
        },
    ]
}

#[test]
fn rings_whose_bounds_meet_every_shape_hold_a_batch_of_hits_at_once() {
    // n rings on one net, each bounded by the same column, over n m1
    // rectangles of the net there: every ring meets every rectangle, n²
    // hits, which a batch of the rings at a time holds to about the
    // input's size, where one sweep of every ring's bounds held them all.
    let n = 1000;
    let column = Rect::new(0, 0, 10, 10);
    let given: Vec<Metal<'static>> = (0..n)
        .map(|_| Metal {
            layer: "m1",
            rect: column,
            net: "vss",
            relaxed_strip: false,
            layer_read: true,
            net_read: true,
        })
        .collect();
    let rings: Vec<Ring<'static>> = (0..n)
        .map(|_| Ring {
            name: "g",
            net: "vss",
            kind: "ptap",
            taps: vec![],
            rows: vec![],
            columns: vec![column],
        })
        .collect();
    crate::rings::HELD.with(|h| h.set(0));
    let found = unringed::<Infallible>(&given, &[], &rings, &mut |n| Ok(quoted(n)));
    assert_eq!(found, Ok(Vec::new()));
    let held = crate::rings::HELD.with(std::cell::Cell::get);
    assert!(held > 0, "the hits are counted");
    assert!(
        held <= 2 * (given.len() + rings.len()),
        "{held} hits held at once"
    );
}
