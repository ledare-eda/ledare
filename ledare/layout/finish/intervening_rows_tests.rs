//! Each step of the check against what intervening_rows.py gave on the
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
