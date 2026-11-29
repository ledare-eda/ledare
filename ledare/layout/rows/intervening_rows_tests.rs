// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Each step of the check against what intervening_rows.py once gave on the
//! same inputs, its expected values written by the Python itself
//! (scratch's generator, run once on the Python before the port): the
//! regions that KLayout's merge makes, a concave region's boundary, the
//! separations to the bit, and the words of the problems, a row's name
//! quoted as Python's `repr` quotes it, a corridor crossed or not.

use super::*;

#[test]
fn merged_joins_corners_as_klayout_does() {
    let rects = vec![
        Rect::new(0, 0, 10, 10),
        Rect::new(10, 10, 20, 20),
        Rect::new(30, 0, 40, 10),
        Rect::new(5, 5, 15, 8),
        Rect::new(40, 10, 50, 20),
        Rect::new(100, 0, 110, 10),
    ];
    assert_eq!(
        merged(&rects),
        vec![
            vec![
                Rect::new(0, 0, 10, 10),
                Rect::new(10, 10, 20, 20),
                Rect::new(5, 5, 15, 8)
            ],
            vec![Rect::new(30, 0, 40, 10), Rect::new(40, 10, 50, 20)],
            vec![Rect::new(100, 0, 110, 10)]
        ]
    );
}

#[test]
fn boundary_of_a_region() {
    let region = vec![
        Rect::new(0, 0, 30, 10),
        Rect::new(0, 10, 10, 40),
        Rect::new(20, 10, 30, 25),
        Rect::new(5, 30, 50, 40),
    ];
    assert_eq!(
        boundary(&region),
        vec![
            Edge {
                side: "bottom",
                at: 0,
                low: 0,
                high: 30
            },
            Edge {
                side: "bottom",
                at: 30,
                low: 10,
                high: 50
            },
            Edge {
                side: "left",
                at: 0,
                low: 0,
                high: 40
            },
            Edge {
                side: "left",
                at: 20,
                low: 10,
                high: 25
            },
            Edge {
                side: "right",
                at: 10,
                low: 10,
                high: 30
            },
            Edge {
                side: "right",
                at: 30,
                low: 0,
                high: 25
            },
            Edge {
                side: "right",
                at: 50,
                low: 30,
                high: 40
            },
            Edge {
                side: "top",
                at: 10,
                low: 10,
                high: 20
            },
            Edge {
                side: "top",
                at: 25,
                low: 20,
                high: 30
            },
            Edge {
                side: "top",
                at: 40,
                low: 0,
                high: 50
            }
        ]
    );
}

#[test]
fn separations_as_python_measured_them() {
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 85000, 85000)]),
            &boundary(&[Rect::new(40000, 90000, 44000, 91000)])
        ),
        Ok(Some(f64::from_bits(0x40b3880000000000)))
    );
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 85000, 85000)]),
            &boundary(&[Rect::new(86000, 90000, 90000, 91000)])
        ),
        Ok(Some(f64::from_bits(0x40b3eb04fed7c2d7)))
    );
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 85000, 85000)]),
            &boundary(&[Rect::new(85000, 10000, 90000, 11000)])
        ),
        Ok(Some(f64::from_bits(0x0)))
    );
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 85000, 85000)]),
            &boundary(&[Rect::new(10000, 10000, 20000, 20000)])
        ),
        Ok(None)
    );
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 100, 100)]),
            &boundary(&[Rect::new(100, 101, 200, 200)])
        ),
        Ok(Some(f64::from_bits(0x3ff0000000000000)))
    );
    assert_eq!(
        separation(
            &boundary(&[Rect::new(0, 0, 1000, 1000), Rect::new(1000, 0, 3000, 300)]),
            &boundary(&[Rect::new(1500, 700, 2000, 900)])
        ),
        Ok(Some(f64::from_bits(0x4079000000000000)))
    );
}

#[test]
fn a_channel_above_without_a_row() {
    let shapes = vec![
        Shape {
            layer: "ndmy",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(40000, 90000, 44000, 91000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(41750, 89700, 42250, 91300),
            net: "g",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("".to_owned()));
    assert_eq!(
        found.expect("no refusal"),
        Vec::<&str>::from([
            "cell: the channel at (41.75, 90)-(42.25, 91) um, is 5 um from the ndmy at (0, 0)-(85, 85) um, 85 x 85 um, with no contacted substrate tie across the space between them, along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.11b): state a tap of the substrate's net between them, or keep the channel's diffusion 20 um from the marker"
        ])
    );
}

#[test]
fn a_row_answers_it() {
    let shapes = vec![
        Shape {
            layer: "ndmy",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(40000, 90000, 44000, 91000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(41750, 89700, 42250, 91300),
            net: "g",
        },
        Shape {
            layer: "tap",
            rect: Rect::new(0, 87000, 85000, 87600),
            net: "vss",
        },
        Shape {
            layer: "pplus",
            rect: Rect::new(-200, 86800, 85200, 87800),
            net: "",
        },
        Shape {
            layer: "contact",
            rect: Rect::new(100, 87100, 320, 87320),
            net: "vss",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("".to_owned()));
    assert_eq!(found.expect("no refusal"), Vec::<&str>::from([]));
}

#[test]
fn a_channel_beside_needs_a_column() {
    let shapes = vec![
        Shape {
            layer: "ndmy",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(90000, 40000, 94000, 41000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(91750, 39700, 92250, 41300),
            net: "g",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("pair".to_owned()));
    assert_eq!(
        found.expect("no refusal"),
        Vec::<&str>::from([
            "cell: the channel at (91.75, 40)-(92.25, 41) um, in row 'pair', is 5 um from the ndmy at (0, 0)-(85, 85) um, 85 x 85 um, with no contacted substrate tie across the space between them, along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.11b): state a tap of the substrate's net between them, or a guard ring around the channel's rows, `ring(...)`, whose column stands between them, or keep the channel's diffusion 20 um from the marker"
        ])
    );
}

#[test]
fn res_mk() {
    let shapes = vec![
        Shape {
            layer: "res_mk",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(40000, 90000, 44000, 91000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(41750, 89700, 42250, 91300),
            net: "g",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("".to_owned()));
    assert_eq!(
        found.expect("no refusal"),
        Vec::<&str>::from([
            "cell: the channel at (41.75, 90)-(42.25, 91) um, is 5 um from the res_mk at (0, 0)-(85, 85) um, 85 x 85 um, with no contacted substrate tie across the space between them, along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.8b): state a tap of the substrate's net between them, or keep the channel's diffusion 20 um from the marker"
        ])
    );
}

#[test]
fn an_uncontacted_tie() {
    let shapes = vec![
        Shape {
            layer: "ndmy",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(40000, 90000, 44000, 91000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(41750, 89700, 42250, 91300),
            net: "g",
        },
        Shape {
            layer: "tap",
            rect: Rect::new(0, 87000, 85000, 87600),
            net: "vss",
        },
        Shape {
            layer: "pplus",
            rect: Rect::new(-200, 86800, 85200, 87800),
            net: "",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("".to_owned()));
    assert_eq!(
        found.expect("no refusal"),
        Vec::<&str>::from([
            "cell: the channel at (41.75, 90)-(42.25, 91) um, is 5 um from the ndmy at (0, 0)-(85, 85) um, 85 x 85 um, with no contacted substrate tie across the space between them, along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.11b): state a tap of the substrate's net between them, or keep the channel's diffusion 20 um from the marker"
        ])
    );
}

#[test]
fn a_row_with_a_gap() {
    let shapes = vec![
        Shape {
            layer: "ndmy",
            rect: Rect::new(0, 0, 85000, 85000),
            net: "",
        },
        Shape {
            layer: "diff",
            rect: Rect::new(40000, 90000, 44000, 91000),
            net: "d",
        },
        Shape {
            layer: "poly",
            rect: Rect::new(41750, 89700, 42250, 91300),
            net: "g",
        },
        Shape {
            layer: "tap",
            rect: Rect::new(0, 87000, 41000, 87600),
            net: "vss",
        },
        Shape {
            layer: "pplus",
            rect: Rect::new(-200, 86800, 41200, 87800),
            net: "",
        },
        Shape {
            layer: "contact",
            rect: Rect::new(100, 87100, 320, 87320),
            net: "vss",
        },
        Shape {
            layer: "tap",
            rect: Rect::new(44500, 87000, 85000, 87600),
            net: "vss",
        },
        Shape {
            layer: "pplus",
            rect: Rect::new(44300, 86800, 85200, 87800),
            net: "",
        },
        Shape {
            layer: "contact",
            rect: Rect::new(44600, 87100, 44820, 87320),
            net: "vss",
        },
    ];
    let figures = Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    };
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, &figures, |_| Ok("".to_owned()));
    assert_eq!(
        found.expect("no refusal"),
        Vec::<&str>::from([
            "cell: the channel at (41.75, 90)-(42.25, 91) um, is 5 um from the ndmy at (0, 0)-(85, 85) um, 85 x 85 um, with no contacted substrate tie across the space between them, along the channel's side and 3 um past each end, with gaps of 3 um at most (DCF.11b): state tap(\"vss\") between them, or keep the channel's diffusion 20 um from the marker"
        ])
    );
}

/// The sweep gives its pairs as it meets them, gathering none: 4,096
/// rectangles sharing an x span meet in 8,386,560 pairs, which `groups`
/// joins as they come into one region, and `across` passes the pairs of
/// one side over, keeping only the 4,096 of each with the other's
/// rectangle, so that neither holds more than its rectangles and its
/// results.
#[test]
fn the_sweep_gathers_no_pairs() {
    let stacked: Vec<Rect> = (0..4096).map(|k| Rect::new(0, k, 10, k + 1)).collect();
    let mut met = 0usize;
    meeting(&stacked, |_, _| met += 1);
    assert_eq!(met, 4096 * 4095 / 2);
    assert_eq!(groups(&stacked), vec![(0..4096).collect::<Vec<usize>>()]);
    let mut crossing = Vec::new();
    across(&stacked, &[Rect::new(5, 0, 6, 4096)], |i, j| {
        crossing.push((i, j))
    });
    assert_eq!(crossing, (0..4096).map(|i| (i, 0)).collect::<Vec<_>>());
}

// intervening_rows_test.py's cases, ported with their figures: gf180mcuD's
// NDMY 85 um square, its top edge at y = 85 um, and a channel 5 um above it.

const UM: i64 = 1000;
const SIDE: i64 = 85 * UM;

fn gf180() -> Figures<'static> {
    Figures {
        markers: vec![
            MarkerLayer {
                layer: "res_mk",
                rule: "DCF.8b",
            },
            MarkerLayer {
                layer: "ndmy",
                rule: "DCF.11b",
            },
        ],
        marker_side_nm: 80000,
        reach_nm: 20000,
        gap_nm: 3000,
    }
}

fn shape(layer: &'static str, rect: Rect, net: &'static str) -> Shape<'static> {
    Shape { layer, rect, net }
}

/// The marker, `width` by `height` from the origin, on `layer`.
fn marker(width: i64, height: i64, layer: &'static str) -> Shape<'static> {
    shape(layer, Rect::new(0, 0, width, height), "")
}

/// A transistor's diffusion, 1 um tall and `width` wide, from (x0, y0),
/// under a gate `gate` wide across it at its middle.
fn channel(x0: i64, y0: i64, width: i64, gate: i64) -> Vec<Shape<'static>> {
    let middle = x0 + width / 2;
    vec![
        shape("diff", Rect::new(x0, y0, x0 + width, y0 + UM), "d"),
        shape(
            "poly",
            Rect::new(
                middle - gate / 2,
                y0 - 300,
                middle + gate / 2,
                y0 + UM + 300,
            ),
            "g",
        ),
    ]
}

/// A substrate tie on vss: p diffusion, its implant and, where `contacted`,
/// a contact.
fn tie(x0: i64, y0: i64, x1: i64, y1: i64, contacted: bool) -> Vec<Shape<'static>> {
    let mut shapes = vec![
        shape("tap", Rect::new(x0, y0, x1, y1), "vss"),
        shape(
            "pplus",
            Rect::new(x0 - 200, y0 - 200, x1 + 200, y1 + 200),
            "",
        ),
    ];
    if contacted {
        shapes.push(shape(
            "contact",
            Rect::new(x0 + 100, y0 + 100, x0 + 320, y0 + 320),
            "vss",
        ));
    }
    shapes
}

/// The channel 5 um above the marker, its x within it.
fn above() -> Vec<Shape<'static>> {
    channel(40 * UM, SIDE + 5 * UM, 4 * UM, 500)
}

/// A tie 0.6 um tall 2 um above the marker, from end to end of it.
fn tie_above() -> Vec<Shape<'static>> {
    tie(0, SIDE + 2 * UM, SIDE, SIDE + 2600, true)
}

/// The problems of the shapes of `parts`, on `figures`.
fn problems_on(figures: &Figures<'_>, parts: &[Vec<Shape<'static>>]) -> Vec<String> {
    let shapes: Vec<Shape<'static>> = parts.iter().flatten().copied().collect();
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &shapes, figures, |_| Ok(String::new()));
    found.expect("no refusal")
}

fn problems(parts: &[Vec<Shape<'static>>]) -> Vec<String> {
    problems_on(&gf180(), parts)
}

#[test]
fn the_markers_size_counts_both_ways() {
    assert!(problems(&[vec![marker(SIDE, 80 * UM, "ndmy")], above()]).is_empty());
    assert!(problems(&[vec![marker(80 * UM, SIDE, "ndmy")], above()]).is_empty());
    let past = 80 * UM + 1;
    assert_eq!(
        problems(&[vec![marker(past, past, "ndmy")], above()]).len(),
        1
    );
}

#[test]
fn the_fills_reach_ends_at_20_um() {
    let near = channel(40 * UM, SIDE + 19_999, 4 * UM, 500);
    assert_eq!(problems(&[vec![marker(SIDE, SIDE, "ndmy")], near]).len(), 1);
    let far = channel(40 * UM, SIDE + 20 * UM, 4 * UM, 500);
    assert!(problems(&[vec![marker(SIDE, SIDE, "ndmy")], far]).is_empty());
}

#[test]
fn a_row_with_gaps_of_up_to_3_um_answers_it() {
    // A gate 8 um wide, from x = 41 to 49 um, and a row in two pieces, split
    // at x = 44 um.
    let wide = channel(40 * UM, SIDE + 5 * UM, 10 * UM, 8 * UM);
    let left = tie(0, SIDE + 2 * UM, 44 * UM, SIDE + 2600, true);
    for (gap, found) in [(3 * UM, 0), (3 * UM + 1, 1)] {
        let right = tie(44 * UM + gap, SIDE + 2 * UM, SIDE, SIDE + 2600, true);
        let marker = vec![marker(SIDE, SIDE, "ndmy")];
        assert_eq!(
            problems(&[marker, wide.clone(), left.clone(), right]).len(),
            found,
            "gap {gap}"
        );
    }
}

#[test]
fn the_row_spans_the_channel_from_its_near_end() {
    // A row that stops short of the channel's end, or starts past it,
    // crosses nothing.
    let short = tie(0, SIDE + 2 * UM, 42 * UM, SIDE + 2600, true);
    assert_eq!(
        problems(&[vec![marker(SIDE, SIDE, "ndmy")], above(), short]).len(),
        1
    );
    let late = tie(41 * UM + 850, SIDE + 2 * UM, SIDE, SIDE + 2600, true);
    assert_eq!(
        problems(&[vec![marker(SIDE, SIDE, "ndmy")], above(), late]).len(),
        1
    );
}

#[test]
fn beside_the_marker_a_column_answers_it_and_a_row_above_doesnt() {
    let beside = channel(SIDE + 6 * UM, 40 * UM, 4 * UM, 500);
    let marker = vec![marker(SIDE, SIDE, "ndmy")];
    assert_eq!(
        problems(&[marker.clone(), beside.clone(), tie_above()]).len(),
        1
    );
    let column = tie(SIDE + 2 * UM, 30 * UM, SIDE + 2600, 50 * UM, true);
    assert!(problems(&[marker, beside, column]).is_empty());
}

#[test]
fn a_corridor_past_64_bits_names_its_edge() {
    // A channel beside the marker, near its top, the marker's top the
    // largest length that a Rect holds: the corridor between them, 3 um past
    // the channel's top and so 1 um past the marker's, is refused with the
    // edge that passes.
    let top = i64::MAX;
    let lift = top - SIDE;
    let lifted = |s: Shape<'static>| {
        let r = s.rect;
        shape(
            s.layer,
            Rect::new(r.x0, r.y0 + lift, r.x1, r.y1 + lift),
            s.net,
        )
    };
    let mut beside = vec![lifted(marker(SIDE, SIDE, "ndmy"))];
    beside.extend(
        channel(SIDE + 6 * UM, 82 * UM, 4 * UM, 500)
            .into_iter()
            .map(lifted),
    );
    let found: Result<Vec<String>, Refusal<()>> =
        unprotected("cell", &beside, &gf180(), |_| Ok(String::new()));
    match found {
        Err(Refusal::Edge(edge)) => assert_eq!(edge, i128::from(top) + i128::from(UM)),
        Err(Refusal::UnknownSide(side)) => panic!("refused a side, {side}"),
        Err(Refusal::Named(())) => panic!("refused a name"),
        Ok(found) => panic!("no refusal: {found:?}"),
    }
}

#[test]
fn a_tie_in_an_n_well_or_without_a_contact_isnt_a_row() {
    let well = vec![shape(
        "nwell",
        Rect::new(-UM, SIDE + UM, SIDE + UM, SIDE + 3600),
        "vdd",
    )];
    let marker = vec![marker(SIDE, SIDE, "ndmy")];
    assert_eq!(
        problems(&[marker.clone(), above(), tie_above(), well]).len(),
        1
    );
    let bare = tie(0, SIDE + 2 * UM, SIDE, SIDE + 2600, false);
    assert_eq!(problems(&[marker, above(), bare]).len(), 1);
}

#[test]
fn a_resistors_own_channel_isnt_one() {
    let body = vec![shape(
        "resistor",
        Rect::new(39 * UM, SIDE + 4 * UM, 45 * UM, SIDE + 7 * UM),
        "",
    )];
    assert!(problems(&[vec![marker(SIDE, SIDE, "ndmy")], above(), body]).is_empty());
}

#[test]
fn a_pdk_of_no_markers_asks_for_none() {
    // sky130A's descriptor names no marker.
    let none = Figures {
        markers: Vec::new(),
        ..gf180()
    };
    assert!(problems_on(&none, &[vec![marker(SIDE, SIDE, "ndmy")], above()]).is_empty());
}

#[test]
fn a_channels_place_is_asked_of_a_channel_that_a_problem_names_alone() {
    let mut asked: Vec<Rect> = Vec::new();
    let shapes: Vec<Shape<'static>> =
        [vec![marker(SIDE, SIDE, "ndmy")], above(), tie_above()].concat();
    let found: Result<Vec<String>, Refusal<()>> = unprotected("cell", &shapes, &gf180(), |r| {
        asked.push(r);
        Ok(String::new())
    });
    assert_eq!(found.expect("no refusal"), Vec::<String>::new());
    assert!(asked.is_empty());
    let shapes: Vec<Shape<'static>> = [vec![marker(SIDE, SIDE, "ndmy")], above()].concat();
    let found: Result<Vec<String>, Refusal<()>> = unprotected("cell", &shapes, &gf180(), |r| {
        asked.push(r);
        Ok(String::new())
    });
    assert_eq!(found.expect("no refusal").len(), 1);
    assert_eq!(asked, vec![Rect::new(41750, 90000, 42250, 91000)]);
}

/// The regions of `rects` by comparing every pair, each by its first
/// rectangle's place, its rectangles in their order.
fn pairwise_groups(rects: &[Rect]) -> Vec<Vec<Rect>> {
    let mut parent: Vec<usize> = (0..rects.len()).collect();
    fn find(parent: &[usize], mut i: usize) -> usize {
        while parent[i] != i {
            i = parent[i];
        }
        i
    }
    for i in 0..rects.len() {
        for j in 0..i {
            if joined(&rects[i], &rects[j]) {
                let (a, b) = (find(&parent, i), find(&parent, j));
                parent[a] = b;
            }
        }
    }
    let mut order: Vec<usize> = Vec::new();
    let mut groups: std::collections::HashMap<usize, Vec<Rect>> = std::collections::HashMap::new();
    for (i, rect) in rects.iter().enumerate() {
        let root = find(&parent, i);
        if !groups.contains_key(&root) {
            order.push(root);
        }
        groups.entry(root).or_default().push(*rect);
    }
    order
        .into_iter()
        .map(|root| groups.remove(&root).expect("a group"))
        .collect()
}

#[test]
fn the_sweep_groups_as_every_pair_does() {
    // On rectangles of a coarse grid, which touch at edges and corners and
    // overlap often, the sweep makes the regions that comparing every pair
    // makes, in the same order: 20 sets, of a seeded generator's.
    let mut state: u64 = 26;
    let mut next = |below: u64| {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        i64::try_from((state >> 33) % below).expect("small")
    };
    for _ in 0..20 {
        let count = next(119) + 1;
        let rects: Vec<Rect> = (0..count)
            .map(|_| {
                let (x, y) = (next(40), next(40));
                let (w, h) = (next(5) + 1, next(5) + 1);
                Rect::new(x * UM, y * UM, (x + w) * UM, (y + h) * UM)
            })
            .collect();
        assert_eq!(merged(&rects), pairwise_groups(&rects));
    }
}

#[test]
fn thousands_of_rectangles_join_at_their_corners() {
    // A grid of 4,096 squares 1 um apart, each touching its diagonal
    // neighbours at nothing, and every other one of a grid shifted to touch
    // them at corners: one region.
    let apart: Vec<Rect> = (0..64)
        .flat_map(|x| {
            (0..64)
                .map(move |y| Rect::new(x * 2 * UM, y * 2 * UM, x * 2 * UM + UM, y * 2 * UM + UM))
        })
        .collect();
    assert_eq!(merged(&apart).len(), 4096);
    let corners: Vec<Rect> = (0..64)
        .flat_map(|x| (0..64).map(move |y| (x, y)))
        .filter(|(x, y)| (x + y) % 2 == 0)
        .map(|(x, y)| Rect::new(x * UM, y * UM, x * UM + UM, y * UM + UM))
        .collect();
    assert_eq!(merged(&corners).len(), 1);
}

#[test]
fn markers_that_touch_at_a_corner_are_one() {
    // NDMY (0, 0)-(50, 50) and (50, 50)-(100, 100) um, one region of 100 x
    // 100 um as KLayout merges them, though neither is larger than 80 um
    // alone: a channel above the second needs a row.
    let low = shape("ndmy", Rect::new(0, 0, 50 * UM, 50 * UM), "");
    let high = shape("ndmy", Rect::new(50 * UM, 50 * UM, 100 * UM, 100 * UM), "");
    let near = channel(70 * UM, 105 * UM, 4 * UM, 500);
    let found = problems(&[vec![low, high], near.clone()]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("100 x 100 um"), "{found:?}");
    assert!(problems(&[vec![low], near]).is_empty());
}

#[test]
fn a_channel_inside_a_concave_markers_box() {
    // An L of NDMY, (0, 0)-(85, 10) and (0, 0)-(10, 85) um, and a channel at
    // (15, 40)-(15.5, 42), outside it but inside its box, 5 um from its
    // upright: the corridor between them holds a tie at (11, 39)-(12, 43).
    let foot = shape("ndmy", Rect::new(0, 0, 85 * UM, 10 * UM), "");
    let upright = shape("ndmy", Rect::new(0, 0, 10 * UM, 85 * UM), "");
    let inside = vec![
        shape("diff", Rect::new(15 * UM, 40 * UM, 15500, 42 * UM), "d"),
        shape("poly", Rect::new(14 * UM, 40 * UM, 16500, 42 * UM), "g"),
    ];
    let found = problems(&[vec![foot, upright], inside.clone()]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("is 5 um from the ndmy"), "{found:?}");
    let between = tie(11 * UM, 39 * UM, 12 * UM, 43 * UM, true);
    assert!(problems(&[vec![foot, upright], inside, between]).is_empty());
}

#[test]
fn a_diffusion_that_abuts_the_marker_is_0_um_from_it() {
    let found = problems(&[
        vec![marker(SIDE, SIDE, "ndmy")],
        channel(SIDE, 40 * UM, 4 * UM, 500),
    ]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("is 0 um from the ndmy at (0, 0)-(85, 85) um,"),
        "{found:?}"
    );
}

#[test]
fn collinear_edges_apart_along_are_no_separation() {
    // NDMY (0, 0)-(85, 85) and (85, 0)-(100, 30) um, merged, and a
    // transistor's diffusion at (80, 30)-(81, 31), wholly inside it: the
    // marker's top edge from (85, 30) to (100, 30) lies on the line of the
    // diffusion's bottom edge, 4 um from it along, which the deck's
    // separation doesn't pair, so no row.
    let foot = Rect::new(0, 0, SIDE, SIDE);
    let step = Rect::new(SIDE, 0, 100 * UM, 30 * UM);
    let diffusion = Rect::new(80 * UM, 30 * UM, 81 * UM, 31 * UM);
    assert_eq!(
        separation(&boundary(&[foot, step]), &boundary(&[diffusion])),
        Ok(None)
    );
    let inside = vec![
        shape("diff", diffusion, "d"),
        shape("poly", Rect::new(80_400, 29_700, 80_600, 31_300), "g"),
    ];
    assert!(
        problems(&[
            vec![shape("ndmy", foot, ""), shape("ndmy", step, "")],
            inside
        ])
        .is_empty()
    );
}

#[test]
fn a_side_of_no_word_is_refused_by_its_word() {
    // intervening_rows_test.py's `test_edges`: a marker's edge whose side is
    // none of the four, which the deck's separation can't face, refused by
    // its word, after an edge that it reads.
    let edges = boundary(&[Rect::new(0, 0, 10, 10)]);
    let marker = [
        Edge {
            side: "top",
            at: 10,
            low: 0,
            high: 10,
        },
        Edge {
            side: "up",
            at: 0,
            low: 0,
            high: 1,
        },
    ];
    assert_eq!(separation(&marker, &edges), Err("up".to_owned()));
}

#[test]
fn what_naming_a_channel_raises_is_the_checks_refusal() {
    // intervening_rows_test.py's `test_the_place_that_named_gives`: the
    // caller's naming of a problem's channel, which fails, refuses the check
    // with its own error.
    let shapes: Vec<Shape<'static>> = [vec![marker(SIDE, SIDE, "ndmy")], above()].concat();
    let found: Result<Vec<String>, Refusal<&str>> =
        unprotected("cell", &shapes, &gf180(), |_| Err("no row"));
    match found {
        Err(Refusal::Named(words)) => assert_eq!(words, "no row"),
        Err(Refusal::UnknownSide(side)) => panic!("refused a side, {side}"),
        Err(Refusal::Edge(edge)) => panic!("refused an edge, {edge}"),
        Ok(found) => panic!("no refusal: {found:?}"),
    }
}

#[test]
fn a_channel_wholly_inside_the_marker_needs_none() {
    // NDMY (0, 0)-(100, 100) um over a transistor's diffusion at (45, 45)-(49,
    // 46): no edge of the diffusion faces one of the marker's, as the deck's
    // separation finds them, so no row.
    let marker = vec![shape("ndmy", Rect::new(0, 0, 100 * UM, 100 * UM), "")];
    assert!(problems(&[marker, channel(45 * UM, 45 * UM, 4 * UM, 500)]).is_empty());
}

#[test]
fn a_ties_net_names_the_tap_row_to_state_where_it_is_missing() {
    // A tie on vss far from the marker and the channel: none between them,
    // and its net names the tap row to state.
    let far = tie(-30 * UM, 0, -29 * UM, UM, true);
    let found = problems(&[vec![marker(SIDE, SIDE, "ndmy")], above(), far]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("state tap(\"vss\") between them"),
        "{found:?}"
    );
}

#[test]
fn beside_a_marker_a_guard_rings_column_is_named() {
    // A channel 6 um beside the marker, whose corridor runs in x: its words
    // name a guard ring's column; above, they don't.
    let beside = channel(SIDE + 6 * UM, 40 * UM, 4 * UM, 500);
    let found = problems(&[vec![marker(SIDE, SIDE, "ndmy")], beside]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0].contains("or a guard ring around the channel's rows, `ring(...)`"),
        "{found:?}"
    );
    let found = problems(&[vec![marker(SIDE, SIDE, "ndmy")], above()]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(!found[0].contains("guard ring"), "{found:?}");
}
