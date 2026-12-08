// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Shape, cell};
use decks_rust_proto::drc::{
    __buffa::oneof::deck::Runner, Deck, KlayoutDrc, MagicAntenna, Variable,
};
use report_rust_proto::drc::{
    Antenna, DeckReport, Place, Placement, Rect as DrcRect, Rule, Violation,
};

use super::*;

fn deck(id: &str, runner: Runner) -> Deck {
    Deck {
        id: id.to_string(),
        runner: Some(runner),
        ..Default::default()
    }
}

fn klayout(id: &str, deck: &str) -> Deck {
    self::deck(
        id,
        Runner::KlayoutDrc(Box::new(KlayoutDrc {
            source: Some(
                decks_rust_proto::drc::__buffa::oneof::klayout_drc::Source::Deck(deck.to_string()),
            ),
            variables: vec![Variable {
                name: "variant".to_string(),
                value: "D".to_string(),
                ..Default::default()
            }],
            ..Default::default()
        })),
    )
}

fn rule(name: &str, description: &str, kind: i32, violations: Vec<Violation>) -> Rule {
    Rule {
        name: name.to_string(),
        description: description.to_string(),
        kind: buffa::EnumValue::from(kind),
        violations,
        ..Default::default()
    }
}

fn marker(cell: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Violation {
    Violation {
        places: vec![Place {
            cell: cell.to_string(),
            bounds_nm: DrcRect {
                x0,
                y0,
                x1,
                y1,
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn shape(layer: &str, x0: i64, y0: i64, x1: i64, y1: i64, source: Source) -> Shape {
    Shape {
        layer: layer.to_string(),
        rect: cell_rust_proto::ledare::Rect {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        }
        .into(),
        source: (source as i32).into(),
        ..Default::default()
    }
}

/// A top cell "top" of `shapes`.
fn tree(shapes: Vec<Shape>) -> Tree {
    let library = Library {
        top: "top".to_string(),
        cells: vec![Cell {
            name: "top".to_string(),
            body: Some(cell::Body::Geometry(Box::new(Geometry {
                shapes,
                ..Default::default()
            }))),
            ..Default::default()
        }],
        ..Default::default()
    };
    Tree::read(library.encode_to_vec()).unwrap()
}

fn guidelines(rules: Vec<Rule>) -> DeckReport {
    DeckReport {
        configuration: klayout("guidelines", "guidelines.drc").into(),
        rules,
        ..Default::default()
    }
}

fn origins(report: &DrcReport) -> Vec<i32> {
    report
        .guideline_origins
        .iter()
        .map(|o| o.source.to_i32())
        .collect()
}

#[test]
fn a_landing_s_conductor_is_known_by_its_shapes() {
    let cells = tree(vec![
        // Made metal under the first landing, 1 nm short of its marker on
        // the right, as KLayout rounds a marker's edge outward.
        shape("m1", 0, 0, 99, 100, Source::GENERATED),
        // Two shapes that cover the second together, one drawn by hand.
        shape("m1", 200, 0, 250, 100, Source::GENERATED),
        shape("m1", 250, 0, 300, 100, Source::BLOCK),
        // The third half covered.
        shape("m1", 400, 0, 450, 100, Source::GENERATED),
    ]);
    let output = "DMF.5_Via1_Metal1";
    let report = Report {
        decks: vec![guidelines(vec![rule(
            output,
            "",
            GUIDELINE,
            vec![
                marker("top", 0, 0, 100, 100),
                marker("top", 200, 0, 300, 100),
                marker("top", 400, 0, 500, 100),
                // A cell that the cells don't have, and no bounds.
                marker("elsewhere", 0, 0, 100, 100),
                Violation {
                    places: vec![Place {
                        cell: "top".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                },
            ],
        )])],
        ..Default::default()
    };
    let found = adapt(&report, Some(&cells)).unwrap();
    let (g, b, u) = (
        Source::GENERATED as i32,
        Source::BLOCK as i32,
        Source::UNKNOWN as i32,
    );
    assert_eq!(origins(&found), vec![g, b, u, u, u]);
    // With no cells, every landing's unknown.
    let alone = adapt(&report, None).unwrap();
    assert_eq!(origins(&alone), vec![u; 5]);
    assert_eq!(found.guidelines.len(), 1);
}

#[test]
fn an_output_that_names_no_conductor_is_unknown() {
    let cells = tree(vec![shape("m1", 0, 0, 100, 100, Source::GENERATED)]);
    for output in ["DMF.5", "DMF.5_Via1_Metal", "DMF.5_Metal1", "X_Y_Poly2"] {
        let report = Report {
            decks: vec![guidelines(vec![rule(
                output,
                "",
                GUIDELINE,
                vec![marker("top", 0, 0, 100, 100)],
            )])],
            ..Default::default()
        };
        assert_eq!(
            origins(&adapt(&report, Some(&cells)).unwrap()),
            vec![Source::UNKNOWN as i32],
            "{output}"
        );
    }
}

#[test]
fn the_decks_rules_and_counts_are_drc_check_s() {
    let own = DeckReport {
        configuration: klayout("own", "decks/own.drc").into(),
        violations: 1,
        rules: vec![
            rule("mandatory", "b", RULE, vec![Violation::default()]),
            rule("passing", "a", RULE, Vec::new()),
            rule("soft", "c", GUIDELINE, vec![Violation::default()]),
        ],
        ..Default::default()
    };
    let pdk = DeckReport {
        configuration: klayout("klayout_drc", "").into(),
        violations: 2,
        rules: vec![
            rule("mandatory", "b", RULE, vec![Violation::default()]),
            rule("passing", "a", RULE, Vec::new()),
        ],
        ..Default::default()
    };
    let report = Report {
        cell: "top".to_string(),
        pdk: "gf180mcuD".to_string(),
        violations: 3,
        guideline_findings: 1,
        decks: vec![own, pdk],
        ..Default::default()
    };
    let found = adapt(&report, None).unwrap();
    assert_eq!(found.deck, "klayout own.drc variant=D; klayout  variant=D");
    assert_eq!(found.violations, 3);
    assert_eq!(found.guideline_findings, 1);
    let combined: Vec<(&str, i64)> = found
        .rules
        .iter()
        .map(|r| (r.name.as_str(), r.violations))
        .collect();
    assert_eq!(combined, vec![("mandatory", 2)]);
    // The own deck's every rule, passing too; another deck's broken alone.
    let own: Vec<&str> = found.decks[0]
        .rules
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(own, vec!["passing", "mandatory"]);
    let other: Vec<&str> = found.decks[1]
        .rules
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(other, vec!["mandatory"]);
    assert_eq!(found.decks[0].kind.to_i32(), Kind::OWN as i32);
    assert_eq!(found.decks[0].options, vec!["variant=D".to_string()]);
}

#[test]
fn a_path_s_name_is_its_file_name() {
    for (path, name) in [
        ("a/b/", "b"),
        ("", ""),
        ("/", ""),
        ("..", ""),
        ("a/.", "a"),
        (".", ""),
        ("//x/y", "y"),
        ("x//", "x"),
    ] {
        assert_eq!(path_name(path), name, "{path:?}");
    }
}

#[test]
fn the_worst_antenna_first() {
    let antenna = |figure: f64, x0: i64| Violation {
        antenna: Antenna {
            cell: "c".to_string(),
            plane: "metal1".to_string(),
            figure,
            gate: DrcRect {
                x0,
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }
        .into(),
        ..Default::default()
    };
    let report = Report {
        decks: vec![DeckReport {
            configuration: deck(
                "magic_antenna",
                Runner::MagicAntenna(Box::new(MagicAntenna {
                    style: "sky130".to_string(),
                    ..Default::default()
                })),
            )
            .into(),
            rules: vec![rule(
                "",
                "antenna",
                RULE,
                vec![antenna(1.0, 5), antenna(3.0, 0), antenna(1.0, 2)],
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = adapt(&report, None).unwrap();
    let order: Vec<(f64, i64)> = found.decks[0]
        .antennas
        .iter()
        .map(|a| (a.figure, a.gate.as_option().unwrap().x0))
        .collect();
    assert_eq!(order, vec![(3.0, 0), (1.0, 2), (1.0, 5)]);
    assert_eq!(found.deck, "magic antennacheck");
    assert_eq!(found.decks[0].options, vec!["style=sky130".to_string()]);
}

#[test]
fn a_refusal_is_python_s() {
    let unknown = Report {
        decks: vec![DeckReport {
            configuration: klayout("mystery", "").into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        adapt(&unknown, None).unwrap_err(),
        Raised::new("ValueError", "unknown DRC deck id: mystery")
    );
    let unrun = Report {
        decks: vec![DeckReport {
            configuration: Deck {
                id: "own".to_string(),
                ..Default::default()
            }
            .into(),
            ..Default::default()
        }],
        ..Default::default()
    };
    assert_eq!(
        adapt(&unrun, None).unwrap_err(),
        Raised::new("ValueError", "unknown DRC runner for own")
    );
    let past = Report {
        violations: u64::MAX,
        ..Default::default()
    };
    assert_eq!(
        adapt(&past, None).unwrap_err(),
        Raised::new("ValueError", "Value out of range: 18446744073709551615")
    );
    // A landing whose marker is empty, as Python's Rect refused it.
    let cells = tree(vec![shape("m1", 0, 0, 100, 100, Source::GENERATED)]);
    let empty = Report {
        decks: vec![guidelines(vec![rule(
            "DMF.5_Via1_Metal1",
            "",
            GUIDELINE,
            vec![marker("top", 0, 0, 0, 100)],
        )])],
        ..Default::default()
    };
    let raised = adapt(&empty, Some(&cells)).unwrap_err();
    assert_eq!(raised.class, "ValueError");
}

/// drc_check_test.py's cases of the Python's `_origin`, held here since the
/// adapter is Rust: a landing 1 nm wider than its conductor, rounded; a
/// conductor of another metal than the output's; a hand-drawn pad over made
/// metal; two shapes that cover a landing together; Poly2's poly; and an
/// output of another guideline's ID, or of a line, which names no cut.
#[test]
fn the_python_s_origin_cases() {
    let landing = |x1: i64| marker("top", 0, 0, x1, 260);
    let of = |output: &str, shapes: Vec<Shape>, x1: i64| {
        let report = Report {
            decks: vec![guidelines(vec![rule(
                output,
                "",
                GUIDELINE,
                vec![landing(x1)],
            )])],
            ..Default::default()
        };
        origins(&adapt(&report, Some(&tree(shapes))).unwrap())[0]
    };
    let (g, b, u) = (
        Source::GENERATED as i32,
        Source::BLOCK as i32,
        Source::UNKNOWN as i32,
    );
    let whole = |layer: &str, source: Source| shape(layer, 0, 0, 260, 260, source);
    assert_eq!(
        of(
            "DMF.5_Via1_Metal1",
            vec![whole("m1", Source::GENERATED)],
            261
        ),
        g
    );
    assert_eq!(
        of(
            "DMF.5_Via1_Metal2",
            vec![whole("m1", Source::GENERATED)],
            260
        ),
        u
    );
    assert_eq!(
        of(
            "DMF.5_Via1_Metal1",
            vec![whole("m1", Source::GENERATED), whole("m1", Source::BLOCK)],
            260
        ),
        b
    );
    let halves = |right: Source| {
        vec![
            shape("m1", 0, 0, 130, 260, Source::GENERATED),
            shape("m1", 130, 0, 260, 260, right),
        ]
    };
    assert_eq!(of("DMF.5_Via1_Metal1", halves(Source::GENERATED), 260), g);
    assert_eq!(of("DMF.5_Via1_Metal1", halves(Source::BLOCK), 260), b);
    assert_eq!(
        of(
            "DMF.5_Contact_Poly2",
            vec![whole("poly", Source::GENERATED)],
            260
        ),
        g
    );
    assert_eq!(
        of(
            "XP.5_Via1_Metal1",
            vec![whole("m1", Source::GENERATED)],
            260
        ),
        g
    );
    assert_eq!(
        of("DFM.2_Metal1", vec![whole("m1", Source::GENERATED)], 260),
        u
    );
}

/// 512 antennas, finite figures and NaNs mixed, enough for the sort's own
/// checks of its order: no panic; the finite ones worst first, -0.0 and 0.0
/// tied and ordered by their place; every NaN after them.
#[test]
fn antennas_of_nan_figures_are_ordered_whole() {
    let figures: Vec<f64> = (0..512)
        .map(|i| match i % 7 {
            0 => f64::NAN,
            1 => -0.0,
            2 => 0.0,
            3 => f64::INFINITY,
            _ => f64::from(i % 13),
        })
        .collect();
    let report = Report {
        decks: vec![DeckReport {
            configuration: deck("magic_antenna", Runner::MagicAntenna(Box::default())).into(),
            rules: vec![rule(
                "",
                "antenna",
                RULE,
                figures
                    .iter()
                    .enumerate()
                    .map(|(at, &figure)| Violation {
                        antenna: Antenna {
                            figure,
                            gate: DrcRect {
                                x0: at as i64,
                                ..Default::default()
                            }
                            .into(),
                            ..Default::default()
                        }
                        .into(),
                        ..Default::default()
                    })
                    .collect(),
            )],
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = adapt(&report, None).unwrap();
    let order: Vec<f64> = found.decks[0].antennas.iter().map(|a| a.figure).collect();
    assert_eq!(order.len(), 512);
    let finite = order.iter().take_while(|f| !f.is_nan()).count();
    assert!(order[finite..].iter().all(|f| f.is_nan()));
    assert!(order[..finite].windows(2).all(|w| w[0] >= w[1]));
    // The zeros, signed or not, tied, so ordered by their gates' places.
    let zeros: Vec<i64> = found.decks[0]
        .antennas
        .iter()
        .filter(|a| a.figure == 0.0)
        .map(|a| a.gate.as_option().unwrap().x0)
        .collect();
    assert!(zeros.windows(2).all(|w| w[0] < w[1]));
}

/// A kept place as a test reads it: its cell, role and value, and its
/// bounds' and rectangle's left edges.
type Kept<'a> = (&'a str, &'a str, &'a str, Option<i64>, Option<i64>);

/// A deck's rule keeps every place of its violations that has geometry, a
/// KLayout marker's bounds or Magic's rectangle, in their order, each in
/// its cell, with its variant and the placement that the package's report
/// lists, its marker's string cleared; a place of neither, as a KLayout
/// value that is a figure, is left out; the combined rules carry none.
#[test]
fn a_rule_keeps_its_places_with_geometry() {
    let value = |cell: &str, value: &str, bounds: Option<DrcRect>| Place {
        cell: cell.to_string(),
        value: value.to_string(),
        bounds_nm: bounds.into(),
        ..Default::default()
    };
    let rect = |x0: i64| DrcRect {
        x0,
        y0: 0,
        x1: x0 + 10,
        y1: 10,
        ..Default::default()
    };
    let antenna = Violation {
        places: vec![
            value(
                "top",
                "polygon: (0,0;0,0.01;0.01,0.01;0.01,0)",
                Some(rect(0)),
            ),
            value("top", "[#RATIO] float: 3257.8", None),
            value("top", "[#GATE_AREA] float: 0.1", None),
        ],
        ..Default::default()
    };
    let first = Placement {
        angle_degrees: 180.0,
        mirror: true,
        magnification: 1.0,
        dx_nm: 20000,
        ..Default::default()
    };
    let width = Violation {
        places: vec![Place {
            variant: "m90".to_string(),
            first_placement: first.clone().into(),
            ..value("child", "edge-pair: (0,0;1,0)|(1,1;0,1)", Some(rect(20)))
        }],
        ..Default::default()
    };
    let magic = Violation {
        places: vec![Place {
            cell: "top".to_string(),
            rect: rect(40).into(),
            role: "error area".to_string(),
            ..Default::default()
        }],
        ..Default::default()
    };
    let unplaced = Violation {
        places: vec![value("top", "text: 'no shape'", None)],
        ..Default::default()
    };
    let report = Report {
        cell: "top".to_string(),
        violations: 4,
        decks: vec![DeckReport {
            configuration: klayout("klayout_drc", "gf180mcu.drc").into(),
            violations: 4,
            rules: vec![
                rule("ANT", "antenna", RULE, vec![antenna, unplaced]),
                rule("M1.1", "width", RULE, vec![width, magic]),
            ],
            ..Default::default()
        }],
        ..Default::default()
    };
    let found = adapt(&report, None).unwrap();
    let places: Vec<Vec<Kept>> = found.decks[0]
        .rules
        .iter()
        .map(|rule| {
            rule.places
                .iter()
                .map(|p| {
                    (
                        p.cell.as_str(),
                        p.role.as_str(),
                        p.value.as_str(),
                        p.bounds_nm.as_option().map(|r| r.x0),
                        p.rect.as_option().map(|r| r.x0),
                    )
                })
                .collect()
        })
        .collect();
    assert_eq!(
        places,
        [
            vec![("top", "", "", Some(0), None)],
            vec![
                ("child", "", "", Some(20), None),
                ("top", "error area", "", None, Some(40)),
            ],
        ]
    );
    let kept = &found.decks[0].rules[1].places[0];
    assert_eq!(kept.variant, "m90");
    assert_eq!(kept.first_placement.as_option(), Some(&first));
    assert!(found.decks[0].rules[1].places[1].variant.is_empty());
    let violations: Vec<i64> = found.decks[0].rules.iter().map(|r| r.violations).collect();
    assert_eq!(violations, [2, 2]);
    assert!(found.rules.iter().all(|r| r.places.is_empty()));
    assert_eq!(found.rules.len(), 2);
}

#[test]
fn direct_placements_record_level_one_only_sorted_by_instance() {
    use cell_rust_proto::ledare::Placement as CellPlacement;

    let library = Library {
        top: "top".to_string(),
        cells: vec![
            Cell {
                name: "leaf".to_string(),
                body: Some(cell::Body::Geometry(Box::default())),
                ..Default::default()
            },
            Cell {
                name: "mid".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![CellPlacement {
                        name: "XLEAF".to_string(),
                        cell: "leaf".to_string(),
                        x: 500,
                        y: 600,
                        rotation: 90,
                        mirror: false,
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![
                        CellPlacement {
                            name: "XP".to_string(),
                            cell: "mid".to_string(),
                            x: -27355,
                            y: 160,
                            rotation: 180,
                            mirror: true,
                            ..Default::default()
                        },
                        CellPlacement {
                            name: "XC".to_string(),
                            cell: "leaf".to_string(),
                            x: 0,
                            y: 72295,
                            rotation: 0,
                            mirror: false,
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let cells = Tree::read(library.encode_to_vec()).unwrap();
    let report = Report {
        cell: "top".to_string(),
        ..Default::default()
    };
    let found = adapt(&report, Some(&cells)).unwrap();
    assert_eq!(
        found.placements,
        vec![
            DirectPlacement {
                instance: "XC".to_string(),
                cell: "leaf".to_string(),
                transform: Some(PlacementTransform {
                    x: 0,
                    y: 72295,
                    rotation: 0,
                    mirror: false,
                    ..Default::default()
                })
                .into(),
                subtree_cells: vec!["leaf".to_string()],
                ..Default::default()
            },
            DirectPlacement {
                instance: "XP".to_string(),
                cell: "mid".to_string(),
                transform: Some(PlacementTransform {
                    x: -27355,
                    y: 160,
                    rotation: 180,
                    mirror: true,
                    ..Default::default()
                })
                .into(),
                subtree_cells: vec!["leaf".to_string(), "mid".to_string()],
                ..Default::default()
            },
        ]
    );

    // Leaf cell placed both directly (`X1`) and inside a multi-level wrapper
    // (`UNIT/SUB/X2`) appears in both placements' sorted distinct `subtree_cells`.
    let wrapped = Library {
        top: "top".to_string(),
        cells: vec![
            Cell {
                name: "leaf".to_string(),
                body: Some(cell::Body::Geometry(Box::default())),
                ..Default::default()
            },
            Cell {
                name: "sub".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![
                        CellPlacement {
                            name: "X2A".to_string(),
                            cell: "leaf".to_string(),
                            ..Default::default()
                        },
                        CellPlacement {
                            name: "X2B".to_string(),
                            cell: "leaf".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "unit".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![CellPlacement {
                        name: "SUB".to_string(),
                        cell: "sub".to_string(),
                        ..Default::default()
                    }],
                    ..Default::default()
                }))),
                ..Default::default()
            },
            Cell {
                name: "top".to_string(),
                body: Some(cell::Body::Geometry(Box::new(Geometry {
                    placements: vec![
                        CellPlacement {
                            name: "X1".to_string(),
                            cell: "leaf".to_string(),
                            ..Default::default()
                        },
                        CellPlacement {
                            name: "UNIT".to_string(),
                            cell: "unit".to_string(),
                            ..Default::default()
                        },
                    ],
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let wrapped_cells = Tree::read(wrapped.encode_to_vec()).unwrap();
    let wrapped_found = adapt(&report, Some(&wrapped_cells)).unwrap();
    assert_eq!(wrapped_found.placements.len(), 2);
    assert_eq!(wrapped_found.placements[0].instance, "UNIT");
    assert_eq!(
        wrapped_found.placements[0].subtree_cells,
        vec!["leaf".to_string(), "sub".to_string(), "unit".to_string()]
    );
    assert_eq!(wrapped_found.placements[1].instance, "X1");
    assert_eq!(
        wrapped_found.placements[1].subtree_cells,
        vec!["leaf".to_string()]
    );

    // Leaf cell has no direct placements.
    let leaf_cells = tree(vec![]);
    let leaf_found = adapt(&report, Some(&leaf_cells)).unwrap();
    assert!(leaf_found.placements.is_empty());
}
