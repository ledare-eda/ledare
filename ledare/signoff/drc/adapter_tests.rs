use buffa::Message;
use cell_rust_proto::ledare::{Cell, Geometry, Library, Shape, cell};
use decks_rust_proto::drc::{
    __buffa::oneof::deck::Runner, Deck, KlayoutDrc, MagicAntenna, Variable,
};
use report_rust_proto::drc::{Antenna, DeckReport, Place, Rect as DrcRect, Rule, Violation};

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
fn a_path_s_name_is_pathlib_s() {
    for (path, name) in [
        ("a/b/", "b"),
        ("", ""),
        ("/", ""),
        ("..", ".."),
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
