// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The matched pair and row below it (ledare/layout/matched_pair_case.py),
//! built in Rust on `rows_cases::declared` and `rows_cases::place_on`:
//!
//! - `fixture_pdk` (sky130A at Magic's 15 um tap distance, stock elsewhere)
//!   and `drawn_cuts_pdk` (sky130A without `matched_cuts` limits so contacts
//!   on 1 um gates draw as any other's);
//! - `block`: M1 and M2 (core NMOS, 2 um / 1 um, 2 fingers, diodes on a and
//!   b) matched by a preset (`MatchLevel`), and M3 (core NMOS, 2 um / 1 um,
//!   1 finger, diode on x);
//! - `placed`: pair above vss tap (0 nm) above lower M3 (1 um), placed on a
//!   custom PDK descriptor via `rows_cases::place_on`;
//! - kept routing graphs (`matched_free`, `matched_fixed`), statement helpers,
//!   gate / share measurement via `statements` and `techniques::matched_gates`,
//!   and in-process matching reports via `matching_check::report`.

use std::collections::{BTreeMap, HashSet};

use buffa::{Message, MessageField};
use cell_rust_proto::ledare::{AllowUnrelatedConductors, Library, Rect as RectMessage, Shape};
use cell_tree::Tree;
use circuit_rust_proto::ledare::{Module, Mosfet, Package};
use declarations_rust_proto::ledare::procedural::{DeclaredIntent, Preset, declared_intent};
use geometry::Rect;
use graph_rust_proto::ledare::routing as graph;
use matching_check::{Given, report as matching_check_report};
use matching_config_rust_proto::ledare::MatchingConfig;
use matching_report_rust_proto::ledare::MatchingReport;
use pdk_rust_proto::ledare::{MatchedCuts, Pdk, Unchecked, matched_cuts, tap_distance};
use quantity_rust_proto::ledare::Quantity;
use rows_cases::declared::{
    Nmos, block as declared_block, declarations, exact, frame, frames_at_top, ground, inout, taps,
    transistors,
};
use rows_cases::{Placed, descriptor, place_on};
use spacing::Shape as SpacingShape;
use statements::{
    Coverage as StatedCoverage, SameMetal as StatedSameMetal, mosfets as read_mosfets,
};
use statements_rust_proto::ledare::{
    SameMetal as StatementSameMetal, Statement, Statements, same_metal as statement_same_metal,
    statement as statement_proto,
};
use techniques::matched_gates::{self, Stated as CheckedSameMetal};
use techniques::stated_metal::Metal;

/// The processes tested by matched_gates_test, in Python's order.
pub const PDKS: [&str; 2] = ["gf180mcuD", "sky130A"];

/// The waiver reason in `KeepOffTest` (`matched_gates_test.WHY`).
pub const WHY: &str = "the column of x stands where its contact does";

/// The tap distance on sky130A for fixtures whose subject isn't tap distance
/// (`tap_distance_testing.FIXTURE_TAP_DISTANCE_NM`).
const SKY130A_FIXTURE_TAP_DISTANCE_NM: i64 = 15_000;

/// A preset of a matched group's intents (`ledare.schematic.intents`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchLevel {
    Minimal,
    Moderate,
    Precise,
}

/// The PDK descriptor `pdk_name` as a fixture whose subject isn't the tap
/// distance draws it (`tap_distance_testing.fixture_pdk`): sky130A at 15 um,
/// stock elsewhere.
pub fn fixture_pdk(pdk_name: &str) -> Pdk {
    let mut pdk = descriptor(pdk_name);
    if pdk_name == "sky130A" {
        let signoff = pdk.signoff.as_option_mut().expect("sky130A signoff");
        let tap = signoff
            .tap_distance
            .as_option_mut()
            .expect("sky130A tap_distance");
        let Some(tap_distance::Answer::Limits(limits)) = &mut tap.answer else {
            panic!("sky130A tap_distance must hold limits");
        };
        for rule in &mut limits.rules {
            for step in &mut rule.steps {
                step.distance_nm = SKY130A_FIXTURE_TAP_DISTANCE_NM;
            }
        }
    }
    pdk
}

/// `fixture_pdk`'s descriptor, and on sky130A with `signoff.matched_cuts`
/// cleared and marked unchecked (`matched_pair_case.drawn_cuts_pdk`), so
/// contacts on 1 um gates draw as any other's.
pub fn drawn_cuts_pdk(pdk_name: &str) -> Pdk {
    let mut pdk = fixture_pdk(pdk_name);
    if pdk_name == "sky130A" {
        let signoff = pdk.signoff.as_option_mut().expect("sky130A signoff");
        signoff.matched_cuts = MessageField::some(MatchedCuts {
            answer: Some(matched_cuts::Answer::Unchecked(Box::new(Unchecked {
                reason: "drawn as any other's".into(),
                ..Default::default()
            }))),
            ..Default::default()
        });
    }
    pdk
}

fn match_intent(level: MatchLevel, members: &[&str]) -> DeclaredIntent {
    let preset = Box::new(Preset {
        members: members.iter().map(|&m| m.into()).collect(),
        ..Default::default()
    });
    let intent = match level {
        MatchLevel::Minimal => declared_intent::Intent::MinimalMatch(preset),
        MatchLevel::Moderate => declared_intent::Intent::ModerateMatch(preset),
        MatchLevel::Precise => declared_intent::Intent::PreciseMatch(preset),
    };
    DeclaredIntent {
        intent: Some(intent),
        ..Default::default()
    }
}

/// M1 and M2 (diodes of 2 fingers each, 2 um / 1 um, matched by `level`) and
/// M3 (diode of 1 finger, 2 um / 1 um, on net `x`), built on `pdk_name` with
/// module base name `name` (`matched_pair_case.block`).
pub fn block(pdk_name: &str, level: MatchLevel, name: &str) -> Package {
    let devices = [
        Nmos {
            name: "M1",
            width_nm: 2000,
            length_nm: 1000,
            fingers: 2,
            pins: ["a", "a", "vss", "vss"],
        },
        Nmos {
            name: "M2",
            width_nm: 2000,
            length_nm: 1000,
            fingers: 2,
            pins: ["b", "b", "vss", "vss"],
        },
        Nmos {
            name: "M3",
            width_nm: 2000,
            length_nm: 1000,
            fingers: 1,
            pins: ["x", "x", "vss", "vss"],
        },
    ];
    let ports = [inout("a"), inout("b"), inout("x"), ground("vss")];
    let intents = [match_intent(level, &["M1", "M2"])];
    declared_block(name, pdk_name, &devices, &intents, &ports)
}

/// The pair above vss tap (0 nm) above lower M3 (1 um), placed on `pdk`
/// (`matched_pair_case.placed`).
pub fn placed_with(pdk: Pdk, pdk_name: &str, level: MatchLevel, name: &str) -> Placed {
    let rows = declarations(
        vec![
            transistors("pair", &["M1", "M2"], None, "down"),
            taps("vss", "vss"),
            transistors("lower", &["M3"], None, "up"),
        ],
        &[0, 1000],
    );
    place_on(
        block(pdk_name, level, name),
        pdk,
        rows,
        Statements::default(),
    )
}

/// The pair with moderate matching (or minimal when `!matched`) on
/// `drawn_cuts_pdk` (`matched_gates_test._placed`).
pub fn placed_drawn_cuts(pdk_name: &str, matched: bool) -> Placed {
    let (level, name) = if matched {
        (MatchLevel::Moderate, "kept")
    } else {
        (MatchLevel::Minimal, "unkept")
    };
    placed_with(drawn_cuts_pdk(pdk_name), pdk_name, level, name)
}

/// The pair with precise matching (or moderate when `!precise`) on
/// `fixture_pdk` (`matched_gates_test._unrelated`).
pub fn placed_unrelated(pdk_name: &str, precise: bool) -> Placed {
    let (level, name) = if precise {
        (MatchLevel::Precise, "unrelated")
    } else {
        (MatchLevel::Moderate, "related")
    };
    placed_with(fixture_pdk(pdk_name), pdk_name, level, name)
}

/// The pair's frame (`pair`, `vss`, gap 0) beside a second frame (`lower`,
/// `beside`, gap 0), top-aligned with a 1 um gap between frames, on
/// `drawn_cuts_pdk` (`EqualTest.test_a_reported_room_keeps_off_a_crossing_that_only_pinned_gaps_prove`).
pub fn placed_two_frames(pdk_name: &str) -> Placed {
    let rows = frames_at_top(
        vec![
            frame(
                "pair",
                vec![
                    transistors("pair", &["M1", "M2"], None, "down"),
                    taps("vss", "vss"),
                ],
                &[0],
            ),
            frame(
                "beside",
                vec![
                    transistors("lower", &["M3"], None, "up"),
                    taps("beside", "vss"),
                ],
                &[0],
            ),
        ],
        vec![exact(1000)],
    );
    place_on(
        block(pdk_name, MatchLevel::Moderate, "kept"),
        drawn_cuts_pdk(pdk_name),
        rows,
        Statements::default(),
    )
}

/// The kept `matched_free.txtpb` routing graph decoded from binary proto.
pub fn matched_free_graph() -> graph::Graph {
    graph::Graph::decode_from_slice(&lowering_cases::testdata("MATCHED_FREE"))
        .expect("decode matched_free graph")
}

/// The kept `matched_fixed.txtpb` routing graph decoded from binary proto.
pub fn matched_fixed_graph() -> graph::Graph {
    graph::Graph::decode_from_slice(&lowering_cases::testdata("MATCHED_FIXED"))
        .expect("decode matched_fixed graph")
}

/// `same_metal("M1", "M2", coverage="none")` as a layout `Statement` (`KEPT`).
pub fn kept_statement() -> Statement {
    Statement {
        kind: Some(statement_proto::Kind::SameMetal(Box::new(
            StatementSameMetal {
                members: vec!["M1".into(), "M2".into()],
                coverage: statement_same_metal::Coverage::NONE.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// `allow_unrelated_conductors(*members, why=why)` as a layout `Statement`,
/// with `members` sorted as the old statements.py's `allowed_unrelated` sorted them.
pub fn allow_unrelated_conductors(members: &[&str], why: &str) -> Statement {
    let mut sorted: Vec<String> = members.iter().map(|&m| m.into()).collect();
    sorted.sort();
    Statement {
        kind: Some(statement_proto::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: sorted,
                why: why.into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    }
}

/// Converts a layout `SameMetal` statement into the routing IR's `SameMetal`,
/// named by the statement's canonical text (`matched_gates_test._same_metals`).
pub fn graph_same_metal_of(statement: &Statement) -> graph::SameMetal {
    let parsed = statements::from_message(statement).expect("valid statement");
    let name = parsed.to_string();
    let statements::Stated::SameMetal(sm) = parsed else {
        panic!("expected SameMetal statement, got {parsed:?}");
    };
    let coverage = match sm.coverage {
        StatedCoverage::Nothing => graph::same_metal::Coverage::NONE,
        StatedCoverage::Equal => graph::same_metal::Coverage::EQUAL,
    };
    graph::SameMetal {
        name,
        members: sm.members,
        coverage: coverage.into(),
        ..Default::default()
    }
}

/// A graph-level `SameMetal` named `"off"` over `("M1", "M2")` with `coverage`
/// (`matched_gates_test._lowered` and `_EQUAL_OFF`).
pub fn off_same_metal(coverage: graph::same_metal::Coverage) -> graph::SameMetal {
    graph::SameMetal {
        name: "off".into(),
        members: vec!["M1".into(), "M2".into()],
        coverage: coverage.into(),
        ..Default::default()
    }
}

/// A shape of `net` on `layer` at `(x0, y0, x1, y1)`.
pub fn shape(layer: &str, net: &str, x0: i64, y0: i64, x1: i64, y1: i64) -> Shape {
    lowering_cases::request_testing::shape(
        layer,
        net,
        RectMessage {
            x0,
            y0,
            x1,
            y1,
            ..Default::default()
        },
    )
}

/// Converts a protobuf `Rect` into a `geometry::Rect`.
pub fn rect_of(r: &RectMessage) -> Rect {
    Rect::new(r.x0, r.y0, r.x1, r.y1)
}

fn top_module(placed: &Placed) -> &Module {
    placed
        .inputs
        .package
        .modules
        .iter()
        .find(|m| m.name == placed.inputs.package.top)
        .expect("top module")
}

/// The top module's MOSFETs (`Layout._mosfets()`).
pub fn mosfets(placed: &Placed) -> Vec<(String, Mosfet)> {
    read_mosfets(top_module(placed))
}

/// Shapes of `placed.drawing.cell` adapted for `statements` checks.
fn spacing_shapes(shapes: &[Shape]) -> Vec<SpacingShape<'_>> {
    shapes
        .iter()
        .map(|s| SpacingShape {
            layer: s.layer.as_str(),
            rect: rect_of(s.rect.as_option().expect("shape rect")),
            net: s.net.as_str(),
        })
        .collect()
}

/// Shapes of `placed.drawing.cell` adapted for `techniques::matched_gates`.
fn metal_shapes(shapes: &[Shape]) -> Vec<Metal<'_>> {
    shapes
        .iter()
        .map(|s| Metal {
            layer: s.layer.as_str(),
            layer_read: true,
            rect: rect_of(s.rect.as_option().expect("shape rect")),
            net: s.net.as_str(),
            net_read: true,
            relaxed_strip: s.relaxed_strip,
        })
        .collect()
}

/// M1's and M2's gate channel rectangles in `placed` (`matched_gates_test._gates`).
pub fn gates(placed: &Placed) -> Vec<(String, Vec<Rect>)> {
    let shapes = spacing_shapes(&placed.drawing.cell.shapes);
    let sm = StatedSameMetal {
        members: vec!["M1".into(), "M2".into()],
        coverage: StatedCoverage::Nothing,
    };
    statements::gates(&shapes, &sm, &[], &mosfets(placed))
}

/// Rectangles of net `"x"` on `"m3"` in `placed` (`matched_gates_test._columns`).
pub fn x_m3_columns(placed: &Placed) -> Vec<Rect> {
    placed
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.net == "x" && s.layer == "m3")
        .map(|s| rect_of(s.rect.as_option().expect("shape rect")))
        .collect()
}

/// Whether any rectangle in `rects` overlaps any gate channel in `gate_map`
/// (`matched_gates_test._over`).
pub fn overlaps_any(rects: &[Rect], gate_map: &[(String, Vec<Rect>)]) -> bool {
    rects.iter().any(|r| {
        gate_map
            .iter()
            .any(|(_, channels)| channels.iter().any(|g| r.overlaps(g)))
    })
}

/// M1's and M2's shares of their gate area under `layer`
/// (`matched_gates_test._shares`).
pub fn shares(placed: &Placed, layer: &str) -> BTreeMap<String, f64> {
    let shapes = spacing_shapes(&placed.drawing.cell.shapes);
    let gate_map = gates(placed);
    statements::shares(&gate_map, &shapes, layer)
        .into_iter()
        .collect()
}

/// Each member's share of its gate area under `x`'s `m1`/`m2`/`m3` metal
/// (`matched_gates_test._x_shares`).
pub fn x_shares(placed: &Placed) -> BTreeMap<String, f64> {
    let x: Vec<Rect> = placed
        .drawing
        .cell
        .shapes
        .iter()
        .filter(|s| s.net == "x" && matches!(s.layer.as_str(), "m1" | "m2" | "m3"))
        .map(|s| rect_of(s.rect.as_option().expect("shape rect")))
        .collect();
    let mut out = BTreeMap::new();
    for (member, channels) in gates(placed) {
        let area: i64 = channels.iter().map(|c| c.width() * c.height()).sum();
        let mut under: i64 = 0;
        for c in &channels {
            for r in &x {
                let x0 = r.x0.max(c.x0);
                let y0 = r.y0.max(c.y0);
                let x1 = r.x1.min(c.x1);
                let y1 = r.y1.min(c.y1);
                if x0 < x1 && y0 < y1 {
                    under += (x1 - x0) * (y1 - y0);
                }
            }
        }
        out.insert(member, under as f64 / area as f64);
    }
    out
}

/// Runs `techniques::matched_gates::covered_gates` on `shapes` for `coverage`
/// (`"none"` or `"equal"`), returning any reported gate-coverage problems.
pub fn covered_gates_problems(placed: &Placed, shapes: &[Shape], coverage: &str) -> Vec<String> {
    let metals = metal_shapes(shapes);
    let drawings = [metals.clone()];
    let stated = [CheckedSameMetal {
        members: vec!["M1".into(), "M2".into()],
        coverage: coverage.into(),
    }];
    let label = format!("same_metal(\"M1\", \"M2\", coverage=\"{coverage}\")");
    let mut checked = |_: usize| -> Result<(), ()> { Ok(()) };
    let mut words = |_: usize| -> Result<String, ()> { Ok(label.clone()) };
    matched_gates::covered_gates(
        &drawings,
        &metals,
        &stated,
        &[],
        &mosfets(placed),
        &[],
        &mut checked,
        &mut words,
    )
    .expect("covered_gates succeeds")
}

/// Poly's typical resistance per square from the PDK's matching
/// configuration, as `matching_report.rs`'s `poly_ohms` reads it.
fn poly_ohms(pdk_name: &str) -> Option<f64> {
    let env_var = match pdk_name {
        "gf180mcuD" => "GF180MCUD_MATCHING",
        "sky130A" => "SKY130A_MATCHING",
        other => panic!("unknown PDK for matching: {other}"),
    };
    let config = MatchingConfig::decode_from_slice(&lowering_cases::testdata(env_var))
        .expect("decode the matching configuration");
    let given = config.poly_resistance.as_option()?;
    if given.layer != "poly" || !given.typical.is_set() {
        return None;
    }
    let unset = Quantity::default();
    let ohms = quantity::value_in(given.typical.as_option().unwrap_or(&unset), "ohm")
        .expect("poly typical resistance in ohm");
    (ohms > 0.0).then_some(ohms)
}

/// Runs `matching_check::report` in-process on `placed`'s current cell
/// (finished or unfinished) against the stock PDK descriptor `pdk_name`
/// (`matching_program.report(cell, package, pdks.load(pdk_name))`).
pub fn matching_report(placed: &Placed, pdk_name: &str) -> MatchingReport {
    let stock_pdk = descriptor(pdk_name);
    let cell = draw_finishing::cell_message(&placed.inputs.package.top, &placed.drawing.cell);
    let library = Library {
        cells: vec![cell],
        top: placed.inputs.package.top.clone(),
        pdk: pdk_name.into(),
        ..Default::default()
    };
    let tree = Tree::read(library.encode_to_vec()).expect("valid cell tree");
    let given = Given {
        package: &placed.inputs.package,
        pdk: &stock_pdk,
        sizes: None,
        estimated: Vec::new(),
        tested: HashSet::new(),
        coverage: matching_check::Coverage::Flat,
        foreign: None,
    };
    let poly = poly_ohms(pdk_name);
    matching_check_report(&tree, &given, || Ok(poly)).expect("matching_check::report succeeds")
}
