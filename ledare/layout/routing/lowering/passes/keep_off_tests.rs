// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Equal coverage, grid and arithmetic boundaries, and the inequality
//! explanations for choices that keep conductors off matched gates.

#[path = "keep_off_coverage_tests.rs"]
mod coverage;

#[path = "keep_off_placed_tests.rs"]
mod placed_tests;

#[path = "../testing/request_testing.rs"]
mod request_testing;

use cell_rust_proto::ledare::AllowUnrelatedConductors;
use circuit_rust_proto::ledare::{Device, Intent, MatchGroup, device};
use match_group::Geometry::{EQUAL_METAL_COVERAGE as EQ, NO_UNRELATED_CONDUCTORS as NC};
use request_testing::{first, request};
use statements_rust_proto::ledare::{Statement, statement};

use super::*;

fn mosfet(name: &str, d: &str, g: &str, s: &str, b: &str) -> Device {
    Device {
        name: name.into(),
        kind: Some(device::Kind::Mosfet(Box::new(Mosfet {
            d: d.into(),
            g: g.into(),
            s: s.into(),
            b: b.into(),
            fingers: 1,
            multiplier: 1,
            ..Default::default()
        }))),
        ..Default::default()
    }
}

fn group(members: &[&str], geometry: &[match_group::Geometry]) -> Intent {
    Intent {
        kind: Some(intent::Kind::Match(Box::new(MatchGroup {
            members: members.iter().map(|m| m.to_string()).collect(),
            geometry: geometry
                .iter()
                .map(|g| buffa::EnumValue::from(*g))
                .collect(),
            ..Default::default()
        }))),
        ..Default::default()
    }
}

/// The hand-written request with three MOSFETs and five matched groups,
/// one of which the layout allows unrelated conductors over.
fn grouped() -> lowering_rust_proto::ledare::lowering::Request {
    let mut m = first("sky130A");
    let module = m
        .circuit
        .get_or_insert_default()
        .module
        .get_or_insert_default();
    if !matches!(module.body, Some(module::Body::Netlist(_))) {
        module.body = Some(module::Body::Netlist(Box::default()));
    }
    let Some(module::Body::Netlist(netlist)) = &mut module.body else {
        unreachable!("a netlist, made above");
    };
    netlist.devices.extend([
        mosfet("M1", "d1", "g", "s", "b"),
        mosfet("M2", "d2", "g", "s", "b"),
        mosfet("M3", "d3", "g3", "s", "b"),
    ]);
    netlist.intents.extend([
        group(&["M1", "M2"], &[NC]),
        group(&["M2", "M3", "R9"], &[EQ, NC]),
        group(&["M1", "R9"], &[NC]),
        group(&["M3", "M1"], &[EQ]),
        group(&["M3", "M2", "M1"], &[NC]),
    ]);
    m.stated.push(Statement {
        kind: Some(statement::Kind::AllowUnrelatedConductors(Box::new(
            AllowUnrelatedConductors {
                members: vec!["M1".into(), "M2".into(), "M3".into()],
                why: "allowed".into(),
                ..Default::default()
            },
        ))),
        ..Default::default()
    });
    m
}

#[test]
fn intent_groups_filter_non_mosfets_and_honor_the_whole_group_waiver() {
    let IntentGroups {
        groups,
        own,
        placed,
    } = intent_groups(&request(&grouped()));
    assert!(placed.is_empty());
    // Only NC groups count. R9 is not a MOSFET; the M1/R9 group then has
    // one member. The M1/M2/M3 group's waiver is independent of order.
    assert_eq!(
        groups,
        vec![
            (
                "no unrelated conductors over M1/M2".into(),
                vec!["M1".into(), "M2".into()]
            ),
            (
                "no unrelated conductors over M2/M3".into(),
                vec!["M2".into(), "M3".into()]
            ),
        ]
    );
    for (member, drain, gate) in [("M1", "d1", "g"), ("M2", "d2", "g"), ("M3", "d3", "g3")] {
        // A member owns exactly its four terminal nets.
        assert_eq!(
            own.get(member),
            Some(&BTreeSet::from([
                "b".into(),
                drain.into(),
                gate.into(),
                "s".into(),
            ]))
        );
    }
}

#[test]
fn a_lowering_on_pinned_rows_takes_the_crossings_that_the_discovery_found() {
    use graph_rust_proto::ledare::routing::SameMetal;
    let plain = request(&first("sky130A"));
    let names = vec!["$row.a".to_string(), "$row.b".to_string()];
    let free = vec!["$row.a".to_string()];
    let none: BTreeSet<Crossing> = BTreeSet::new();
    // The crossings given, whatever the rows; none, where the rows are free
    // or there are none, or nothing states equal coverage.
    assert_eq!(
        classifying(&plain.graph, Some(&none), &names, &[]),
        Some(&none)
    );
    assert_eq!(classifying(&plain.graph, None, &names, &free), None);
    assert_eq!(classifying(&plain.graph, None, &[], &[]), None);
    assert_eq!(classifying(&plain.graph, None, &names, &[]), None);
    let mut equal = plain.graph.clone();
    equal.same_metals.push(SameMetal {
        name: "m".into(),
        members: vec!["M1".into(), "M2".into()],
        coverage: buffa::EnumValue::from(Coverage::EQUAL),
        ..Default::default()
    });
    assert_eq!(classifying(&equal, None, &names, &free), None);
    assert_eq!(classifying(&equal, Some(&none), &names, &[]), Some(&none));
    let pinned = std::panic::catch_unwind(|| classifying(&equal, None, &names, &[]).is_none());
    assert!(
        pinned.is_err(),
        "a lowering on pinned rows finds no crossings"
    );
}

#[test]
fn integer_to_float_conversion_rounds_once_to_nearest_even() {
    // IEEE 754 binary64: U=2^(e-52), q=floor(|v|/U). Round q once using
    // the exact remainder (ties to even), then encode sign, e+1023 and
    // q-2^52, carrying into e if needed. Unlike a cast via an intermediate
    // float, this preserves the sticky bits of these wide integers too.
    let big = |text: &str| text.parse::<BigInt>().expect("an int");
    for (v, bits) in [
        // At U=2^1, |v|/U = 0x10000000000000 + 1/2;
        // 2r = denominator: round down to even.
        ("9007199254740993", 0x4340000000000000_u64),
        // At U=2^2, |v|/U = 0x10000000000000 + 3/4;
        // 2r > denominator: round up.
        ("18014398509481987", 0x4350000000000001),
        // At U=2^2, |v|/U = 0x10000000000000 + 1/2;
        // 2r = denominator: round down to even.
        ("18014398509481986", 0x4350000000000000),
        // At U=2^12, |v|/U = 0x10000000000000 + 1/4096;
        // 2r < denominator: round down.
        ("-18446744073709551617", 0xc3f0000000000000),
        // At U=2^74, |v|/U = 0x1fffffffffffff + 18889465931478580854783/18889465931478580854784;
        // 2r > denominator: round up.
        (
            "170141183460469231731687303715884105727",
            0x47e0000000000000,
        ),
        // At U=2^74, |v|/U = 0x1bccbc7be2c628 + 12917110270758068278337/18889465931478580854784;
        // 2r > denominator: round up.
        (
            "147808829414345923316083210206383297601",
            0x47dbccbc7be2c629,
        ),
        // At U=2^21, |v|/U = 0x10f0cf064dd592 exactly.
        ("10000000000000000000000", 0x4480f0cf064dd592),
        // At U=2^1, |v|/U = 0x10000000000000 exactly.
        ("9007199254740992", 0x4340000000000000),
    ] {
        assert_eq!(to_float(&big(v)).to_bits(), bits, "float({v})");
    }
}

/// Only the two devices, their matching intent and the optional coverage
/// statement are relevant to these keep-off inputs.
fn pair_request(intent: match_group::Geometry, coverage: Option<Coverage>) -> Request {
    let mut req = request(&first("sky130A"));
    let devices = vec![
        mosfet("M1", "d1", "g", "s", "b"),
        mosfet("M2", "d2", "g", "s", "b"),
    ];
    req.circuit.module = Module {
        body: Some(module::Body::Netlist(Box::new(Netlist {
            devices,
            intents: vec![group(&["M1", "M2"], &[intent])],
            ..Default::default()
        }))),
        ..Default::default()
    };
    req.graph = Graph::default();
    if let Some(coverage) = coverage {
        req.graph
            .same_metals
            .push(graph_rust_proto::ledare::routing::SameMetal {
                name: "e".into(),
                members: vec!["M1".into(), "M2".into()],
                coverage: coverage.into(),
                ..Default::default()
            });
    }
    req.placed.shapes.clear();
    req.placed.frozen = false;
    req.placed.native_rows = None;
    req.stated.clear();
    req.pins = Ordered::new();
    req.objects = None;
    req
}

fn equal_request(coverage: Coverage) -> Request {
    pair_request(EQ, Some(coverage))
}

fn footprint(owner: &str, layer: &str, x: [Expr; 2], y: [Expr; 2]) -> Footprint {
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: "x".into(),
        x0: x[0].clone(),
        x1: x[1].clone(),
        y0: y[0].clone(),
        y1: y[1].clone(),
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

fn fixed(value: i64) -> Expr {
    Expr::new("$zero", value.into())
}

fn gate(member: &str, channel: Rect) -> Gate {
    Gate::own(
        "e",
        "equal",
        member,
        channel,
        footprint(
            "gate",
            "diff",
            [fixed(channel.x0), fixed(channel.x1)],
            [fixed(channel.y0), fixed(channel.y1)],
        ),
    )
}

/// `shapes` as the keep-off reads the shapes drawn before the routing,
/// each fixed where it stands, with no objects.
fn fixed_before(shapes: &[Shape]) -> Before<'_> {
    let rows: &'static Ordered<Shape, String> = Box::leak(Box::new(Ordered::new()));
    let rows_at: &'static Ordered<String, i64> = Box::leak(Box::new(Ordered::new()));
    let objects: &'static Ordered<String, lowered_rows::Object> =
        Box::leak(Box::new(Ordered::new()));
    Before {
        shapes,
        moves: Moves {
            rows,
            tops: rows,
            frames: rows,
        },
        rows_at,
        objects,
    }
}

/// `kept_off` of `req`'s graph, the shapes drawn before the routing
/// `shapes`, moving with the rows and frames that `rows` and `frames` give
/// at `rows_at`, with no objects.
#[allow(clippy::too_many_arguments)]
fn kept_with(
    req: &Request,
    c: &mut Constraints<metric::Native>,
    footprints: &[Footprint],
    shapes: &[Shape],
    rows: &Ordered<Shape, String>,
    frames: &Ordered<Shape, String>,
    rows_at: &Ordered<String, i64>,
    crossings: Option<&BTreeSet<Crossing>>,
) -> Result<KeptOff, Error> {
    let tops = Ordered::new();
    let objects = req.objects.clone().unwrap_or_default();
    let before = Before {
        shapes,
        moves: Moves {
            rows,
            tops: &tops,
            frames,
        },
        rows_at,
        objects: &objects,
    };
    kept_off(
        req,
        &req.graph,
        c,
        footprints,
        &before,
        crossings,
        &Tech::new(req.rules.clone()).expect("the rules"),
    )
}

/// Each member's gate area and the area of it under the conductors of
/// other nets drawn before the routing, by member (`own_intent`).
type Areas = (Ordered<String, BigInt>, Ordered<String, BigInt>);

/// `intent_gates` of `req`'s own groups among `shapes`, each fixed where
/// it stands: each member's gate area and what other nets' conductors
/// drawn before the routing cover of it.
fn own_intent(req: &Request, shapes: &[Shape]) -> Result<Areas, Error> {
    let intent = intent_groups(req);
    let before = fixed_before(shapes);
    let tech = Tech::new(req.rules.clone()).expect("the rules");
    let placing = GatePlaces::of(req, &before, &tech);
    let found = intent_gates(
        &intent,
        shapes,
        &statements::mosfets(&req.circuit.module),
        &before,
        &placing,
        &mut Vec::new(),
    )?;
    Ok((found.area, found.fixed))
}

fn pair(channels: [Rect; 2]) -> Vec<Gate> {
    ["M1", "M2"]
        .into_iter()
        .zip(channels)
        .map(|(m, r)| gate(m, r))
        .collect()
}

/// A channel with its gate poly and the source/drain on either side.
fn finger(r: Rect, drain: &str) -> [Shape; 4] {
    [
        Shape::new("diff", r, ""),
        Shape::new("poly", Rect::new(r.x0, r.y0 - 100, r.x1, r.y1 + 100), "g"),
        Shape::new("diff", Rect::new(r.x0 - 200, r.y0, r.x0, r.y1), "s"),
        Shape::new("diff", Rect::new(r.x1, r.y0, r.x1 + 200, r.y1), drain),
    ]
}

/// Recognize two channels and state their keep-off. A supplied row offset
/// moves every native shape with that row; without one they are fixed.
fn keep(
    req: &Request,
    c: &mut Constraints<metric::Native>,
    channels: [Rect; 2],
    footprints: &[Footprint],
    row: Option<i64>,
) -> Result<KeptOff, Error> {
    keep_moved(req, c, channels, footprints, row, None)
}

/// `keep`, where a supplied frame offset also moves every native shape
/// with that frame, `$frame.f`, across.
fn keep_moved(
    req: &Request,
    c: &mut Constraints<metric::Native>,
    channels: [Rect; 2],
    footprints: &[Footprint],
    row: Option<i64>,
    frame: Option<i64>,
) -> Result<KeptOff, Error> {
    let shapes: Vec<Shape> = finger(channels[0], "d1")
        .into_iter()
        .chain(finger(channels[1], "d2"))
        .chain(req.placed.shapes.iter().cloned())
        .collect();
    let mut shape_rows = Ordered::new();
    let mut shape_frames = Ordered::new();
    let mut rows_at = Ordered::new();
    if let Some(at) = row {
        for shape in &shapes {
            shape_rows.insert(shape.clone(), "$row.r".into());
        }
        rows_at.insert("$row.r".into(), at);
    }
    if let Some(at) = frame {
        for shape in &shapes {
            shape_frames.insert(shape.clone(), "$frame.f".into());
        }
        rows_at.insert("$frame.f".into(), at);
    }
    kept_with(
        req,
        c,
        footprints,
        &shapes,
        &shape_rows,
        &shape_frames,
        &rows_at,
        None,
    )
}

fn between(c: &mut Constraints<metric::Native>, name: &str, low: i64, high: i64) {
    c.add(
        "$zero",
        name,
        low.into(),
        &format!("{name} from {low}"),
        &[],
        "",
    )
    .unwrap();
    c.add(
        name,
        "$zero",
        -i128::from(high),
        &format!("{name} up to {high}"),
        &[],
        "",
    )
    .unwrap();
}

fn solved(c: &mut Constraints<metric::Native>) -> placing::Coordinates {
    let at = c.solve().expect("a feasible placement");
    c.settle(&at)
        .expect("settled choices")
        .into_iter()
        .collect()
}

/// Intersection in integer nm², independently of the coverage model.
fn overlap(a: Rect, b: Rect) -> i128 {
    let width = (i128::from(a.x1.min(b.x1)) - i128::from(a.x0.max(b.x0))).max(0);
    let height = (i128::from(a.y1.min(b.y1)) - i128::from(a.y0.max(b.y0))).max(0);
    width * height
}

fn refused_text<T: std::fmt::Debug>(found: Result<T, Error>) -> String {
    match found {
        Err(Error::Refused(text)) => text,
        other => panic!("expected request refusal: {other:?}"),
    }
}

#[test]
fn a_propagated_conflict_preserves_the_equalitys_source_and_the_independent_rows_empty_source() {
    let mut c = Constraints::new(5, &[], metric::Native);
    c.equal("p", "q", "p, q alike", &[], "alike").unwrap();
    for name in ["r", "s"] {
        c.add(
            name,
            "p",
            -50,
            &format!("{name} at most 50 nm past p"),
            &[],
            "",
        )
        .unwrap();
    }
    let options = ["r", "s"]
        .into_iter()
        .map(|name| vec![Wide::new("q", name, 100, &format!("{name} past q"), &[])])
        .collect();
    let (alive, conflict) = propagated(
        &c,
        &[(options, "r or s past q".into(), "owner".into())],
        false,
    )
    .unwrap();
    // q=p and r,s<=p+50 exclude both r,s>=q+100: each cycle has
    // excess 50 nm. The equality must keep the graph source "alike".
    assert_eq!(alive, vec![Vec::<usize>::new()]);
    let conflict = conflict.unwrap().held().0;
    let equality = diagnostic(&conflict, "p, q alike");
    assert_eq!(equality.source, "alike");
    assert_eq!(equality.lower, 0);
    for name in ["r", "s"] {
        let reason = format!("{name} at most 50 nm past p");
        let row = diagnostic(&conflict, &reason);
        assert_eq!(row.source, "");
        assert_eq!(row.lower, -50 / 5);
        assert_eq!(row.terms, vec![("p".into(), 1), (name.into(), -1)]);
    }
}

/// A column of half-width 150 outside [x0,x1]: its right edge at or left
/// of x0, or its left edge at or right of x1. Distances are in nm.
fn off(name: &str, x0: i64, x1: i64) -> Pending {
    let side = |low: &str, high: &str, bound: i64, word: &str| {
        vec![Wide::new(
            low,
            high,
            bound.into(),
            &format!("{name} {word} of {x0}..{x1}"),
            &[],
        )]
    };
    (
        vec![
            side(name, "$zero", 150 - x0, "left"),
            side("$zero", name, x1 + 150, "right"),
        ],
        format!("{name} off"),
        name.into(),
    )
}

fn implication_input(w_high: i64) -> (Constraints<metric::Native>, Vec<Pending>) {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v", 300, 1600);
    between(&mut c, "w", 300, w_high);
    c.add("v", "w", 500, "w after v", &[], "").unwrap();
    (c, vec![off("v", 260, 1260), off("w", 1780, 2780)])
}

#[test]
fn one_columns_forced_side_leaves_the_other_on_its_legal_right_side() {
    let (mut c, pending) = implication_input(3500);
    let req = equal_request(Coverage::NONE);
    // v>=300 excludes v<=260-150=110, so v>=1260+150=1410.
    // w>=v+500>=1910 excludes w<=1780-150=1630. It must stand
    // right, w>=2780+150=2930. The least pair is (1410,2930).
    assert!(
        stated_choices(&mut c, &req, &pending, 100_000)
            .unwrap()
            .is_none()
    );
    c.ties = vec!["v".into(), "w".into()];
    let point = solved(&mut c);
    assert_eq!((point["v"], point["w"]), (1410, 2930));
    let mut gates = pair([
        Rect::new(260, 0, 1260, 1000),
        Rect::new(1780, 0, 2780, 1000),
    ]);
    for gate in &mut gates {
        gate.coverage = "none".into();
    }
    let drawn: Vec<_> = ["v", "w"]
        .into_iter()
        .map(|name| {
            let x = i64::try_from(point[name]).unwrap();
            (
                name.into(),
                Shape::new("m2", Rect::new(x - 150, -500, x + 150, 1500), "x"),
            )
        })
        .collect();
    // Both 300 nm columns fit without positive-area gate overlap.
    check_kept_off(&gates, &drawn, &[]).unwrap();
}

fn diagnostic<'a>(conflict: &'a Conflict, reason: &str) -> &'a Row {
    conflict
        .rows
        .iter()
        .find(|r| r.reason == reason)
        .unwrap_or_else(|| panic!("missing {reason}"))
}

/// Substitute the choice binaries; convert the visible nm bound to grid steps.
fn inequality(
    conflict: &Conflict,
    reason: &str,
    terms: &[(&str, i64)],
    nm: i64,
    option: Option<&str>,
) {
    let row = diagnostic(conflict, reason);
    let mut expected: Vec<(String, i64)> = terms.iter().map(|(n, k)| ((*n).into(), *k)).collect();
    if let Some(binary) = option {
        expected.push((binary.into(), -1));
    }
    assert_eq!(row.terms, expected, "{reason}");
    assert_eq!(row.lower, nm / 5 - i64::from(option.is_some()), "{reason}");
    assert_eq!(row.upper, None);
}

fn side_inequalities(conflict: &Conflict, name: &str, x0: i64, x1: i64, k: usize) {
    // A 150 nm half-width gives centre <= x0-150 or >= x1+150.
    for (side, coefficient, bound, option) in [("left", -1, 150 - x0, 0), ("right", 1, x1 + 150, 1)]
    {
        inequality(
            conflict,
            &format!("{name} {side} of {x0}..{x1}"),
            &[(name, coefficient)],
            bound,
            Some(&format!("$choice.{k}.{option}")),
        );
    }
}

fn choice_reason(conflict: &Conflict, name: &str, k: usize) {
    let row = diagnostic(conflict, &format!("{name} off"));
    // At least one of these two side binaries must be true.
    assert_eq!(
        row.terms,
        vec![(format!("$choice.{k}.0"), 1), (format!("$choice.{k}.1"), 1)]
    );
    assert_eq!(row.lower, 1);
    assert_eq!(row.names, vec![name.to_string()]);
}

#[test]
fn a_choice_left_no_side_explains_the_option_that_forced_it_there() {
    let (c, pending) = implication_input(2500);
    let (_, conflict) = propagated(&c, &pending, false).unwrap();
    let (conflict, unheld) = conflict.expect("no place for w").held();
    assert_eq!(unheld, None);
    assert!(conflict.chooses);
    // w's left side needs w<=1630, but v's forced right side and
    // w>=v+500 give w>=1910. Its right side needs w>=2930>2500.
    // The explanation includes both choices, each failed option and
    // the independent inequalities that rule them out: 4+3+2 rows.
    assert_eq!(conflict.rows.len(), 9);
    side_inequalities(&conflict, "v", 260, 1260, 0);
    side_inequalities(&conflict, "w", 1780, 2780, 1);
    inequality(&conflict, "v from 300", &[("v", 1)], 300, None);
    inequality(&conflict, "w up to 2500", &[("w", -1)], -2500, None);
    inequality(&conflict, "w after v", &[("w", 1), ("v", -1)], 500, None);
    choice_reason(&conflict, "v", 0);
    choice_reason(&conflict, "w", 1);
}

#[test]
fn jointly_forced_opposite_sides_name_their_positive_inequality_cycle() {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v", 300, 1600);
    between(&mut c, "w", -1000, 1000);
    c.add("v", "w", -1000, "w at most 1 um left of v", &[], "")
        .unwrap();
    let (_, conflict) = propagated(&c, &[off("v", 260, 1260), off("w", 260, 1260)], false).unwrap();
    let (conflict, unheld) = conflict.unwrap().held();
    assert_eq!(unheld, None);
    // v can only be right (>=1410); w only left (<=110). With
    // w>=v-1000, adding the three inequalities gives 0>=300 nm.
    assert_eq!(1410 - 110 - 1000, 300);
    side_inequalities(&conflict, "v", 260, 1260, 0);
    side_inequalities(&conflict, "w", 260, 1260, 1);
    inequality(
        &conflict,
        "w at most 1 um left of v",
        &[("w", 1), ("v", -1)],
        -1000,
        None,
    );
    choice_reason(&conflict, "v", 0);
    choice_reason(&conflict, "w", 1);
    // Both alternate sides and their excluding box inequalities remain
    // named too; the cycle is explained through choices, not bare edges.
    inequality(&conflict, "v from 300", &[("v", 1)], 300, None);
    inequality(&conflict, "w up to 1000", &[("w", -1)], -1000, None);
    assert_eq!(conflict.rows.len(), 4 + 3 + 2);
}

/// A choice of `name`'s, of `options`, each one difference.
fn choice(name: &str, options: &[(&str, &str, i64, &str)]) -> Pending {
    let options = options
        .iter()
        .map(|&(before, after, distance, why)| {
            vec![Wide::new(before, after, distance.into(), why, &[])]
        })
        .collect();
    (options, format!("{name} placed"), name.into())
}

/// The reasons of `conflict`'s rows, in their order.
fn reasons(conflict: &Conflict) -> Vec<&str> {
    conflict.rows.iter().map(|r| r.reason.as_str()).collect()
}

#[test]
fn an_option_taken_in_one_round_rules_out_others_in_the_next() {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v", 300, 1600);
    between(&mut c, "w", 300, 2500);
    c.add("v", "w", 500, "w after v", &[], "").unwrap();
    let w = choice(
        "w",
        &[
            ("w", "$zero", -1630, "w at most 1630"),
            ("$zero", "w", 2930, "w at least 2930"),
            ("w", "$zero", -1800, "w at most 1800"),
        ],
    );
    let (alive, conflict) = propagated(&c, &[off("v", 260, 1260), w], false).unwrap();
    // Round 0: v >= 300 rules out v <= 110, which leaves v its right side,
    // v >= 1410, which it takes; w <= 2500 rules out w >= 2930, and w >=
    // 300 + 500 leaves it two places. Round 1: w >= 1410 + 500 = 1910, by
    // the side that v took, rules out both, w <= 1630 and w <= 1800.
    assert_eq!(alive, vec![vec![1], vec![]]);
    let (conflict, unheld) = conflict.expect("no place for w").held();
    assert_eq!(unheld, None);
    // w's three options and what rules each out, in the round that did:
    // w after v, through v's side, for the first and third, and w up to
    // 2500 for the second; then v's choice, which that path takes from, as
    // the round that took it explains it: its two options and v from 300.
    assert_eq!(
        reasons(&conflict),
        [
            "w at most 1630",
            "w after v",
            "w at least 2930",
            "w up to 2500",
            "w at most 1800",
            "w placed",
            "v left of 260..1260",
            "v from 300",
            "v right of 260..1260",
            "v off",
        ]
    );
}

#[test]
fn an_option_taken_in_one_round_rules_out_others_in_the_next_through_an_anchor() {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "z", 0, 1000);
    between(&mut c, "y", 100, 5000);
    c.add("y", "z", 0, "z after y", &[], "").unwrap();
    let y = choice(
        "y",
        &[
            ("y", "$zero", -50, "y at most 50"),
            ("$zero", "y", 750, "y at least 750"),
            ("$zero", "y", 400, "y at least 400"),
        ],
    );
    let (alive, conflict) = propagated(&c, &[off("z", 260, 1260), y], false).unwrap();
    // Round 0: z <= 1000 rules out z >= 1410, which leaves z its left side,
    // z <= 110, which it takes; y >= 100 rules out y <= 50, and y <= z <=
    // 1000 leaves it two places. Round 1: y <= z <= 110, by the side that z
    // took, rules out y >= 750 and y >= 400, each the most that the paths
    // into the origin let y be.
    assert_eq!(alive, vec![vec![0], vec![]]);
    let (conflict, unheld) = conflict.expect("no place for y").held();
    assert_eq!(unheld, None);
    assert_eq!(
        reasons(&conflict),
        [
            "y at most 50",
            "y from 100",
            "y at least 750",
            "z after y",
            "y at least 400",
            "y placed",
            "z left of 260..1260",
            "z right of 260..1260",
            "z up to 1000",
            "z off",
        ]
    );
}

#[test]
fn an_option_ruled_out_by_the_lower_bound_alone_stays() {
    // v from 300 to 1600, p pinned at 100. p - v >= -300 (v <= 400) holds
    // where v is least, as p - v is at most 100 - 300 = -200, and v >= 1000
    // where v is most, 1600: neither is ruled out. Each difference's least,
    // p - v at 100 - 1600 and v at 300, is below its distance, which would
    // rule both out; and p - v at most -400, p's value with its sign turned,
    // would rule out the first.
    let mut c = Constraints::new(5, &[("p", 100)], metric::Native);
    between(&mut c, "v", 300, 1600);
    let v = choice(
        "v",
        &[
            ("v", "p", -300, "v at most 300 past p"),
            ("$zero", "v", 1000, "v at least 1000"),
        ],
    );
    let (alive, conflict) = propagated(&c, &[v], false).unwrap();
    assert_eq!(alive, vec![vec![0, 1]]);
    assert!(conflict.is_none());
}

#[test]
fn a_cycle_that_two_options_taken_in_a_later_round_make_is_that_rounds_conflict() {
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v", 300, 1600);
    between(&mut c, "w", -5000, 3000);
    between(&mut c, "x", -5000, 2500);
    c.add("v", "w", -500, "w from 500 before v", &[], "")
        .unwrap();
    c.add("v", "x", -500, "x from 500 before v", &[], "")
        .unwrap();
    let w = choice(
        "w",
        &[
            ("$zero", "w", 1600, "w at least 1600"),
            ("w", "$zero", -600, "w at most 600"),
        ],
    );
    let x = choice(
        "x",
        &[
            ("x", "$zero", -600, "x at most 600"),
            ("w", "x", 1000, "x 1000 past w"),
        ],
    );
    let (alive, conflict) = propagated(&c, &[off("v", 260, 1260), w, x], false).unwrap();
    // Round 0: v takes its right side, v >= 1410, as above; w and x, each
    // at least 300 - 500, keep both places. Round 1: each is at least 1410
    // - 500 = 910, which rules out w <= 600 and x <= 600; w >= 1600 holds
    // as w <= 3000, and x >= w + 1000 as x <= 2500 and w >= 910, so each
    // takes the other. Together they make w >= 1600 and x >= 2600, past x
    // <= 2500: the cycle from the origin through w and x adds up to 1600 +
    // 1000 - 2500 = 100, the conflict of the round that took them.
    assert_eq!(alive, vec![vec![1], vec![0], vec![1]]);
    let (conflict, unheld) = conflict.expect("a cycle").held();
    assert_eq!(unheld, None);
    // The cycle's edge of neither option, then each choice that it takes
    // from with what rules its other option out, then v's choice, which
    // those paths take from.
    assert_eq!(
        reasons(&conflict),
        [
            "x up to 2500",
            "w at least 1600",
            "w at most 600",
            "w from 500 before v",
            "w placed",
            "x at most 600",
            "x from 500 before v",
            "x 1000 past w",
            "x placed",
            "v left of 260..1260",
            "v from 300",
            "v right of 260..1260",
            "v off",
        ]
    );
}

#[test]
fn a_choice_conflicts_bound_is_exact_until_the_message_checks_64_bits() {
    let req = pair_request(EQ, None);
    for apart in [1_i128 << 63, (1_i128 << 63) - 1] {
        let mut c = Constraints::new(1, &[("p", 0), ("q", 0)], metric::Native);
        c.add("x", "a", 1_i128 << 62, "a past x", &[], "").unwrap();
        c.add("b", "y", 1_i128 << 62, "y past b", &[], "").unwrap();
        let pending = vec![
            (
                vec![
                    vec![Wide::new("a", "b", -apart, "b well below a", &["o"])],
                    vec![Wide::new("p", "q", 1, "q past p", &["o"])],
                ],
                "A".into(),
                "o".into(),
            ),
            (
                vec![
                    vec![Wide::new("y", "x", 1, "x past y", &["o"])],
                    vec![Wide::new("y", "x", 2, "x well past y", &["o"])],
                ],
                "E".into(),
                "o".into(),
            ),
        ];
        let explained = stated_choices(&mut c, &req, &pending, 100_000)
            .unwrap()
            .unwrap();
        // p=q excludes A's second option. Its first implies
        // y-x >= 2^62-apart+2^62 = 2^63-apart >= 0, ruling out
        // both E options (x-y>=1 or >=2). A's diagnostic row is
        // b-a-binary >= -apart-1. The -1 makes the message overflow.
        let (_, exact) = explained
            .rows
            .iter()
            .find(|(r, _)| r.reason == "b well below a")
            .unwrap();
        assert_eq!(*exact, -apart - 1);
        let (conflict, unheld) = explained.held();
        if apart == 1_i128 << 63 {
            assert_eq!(
                unheld.as_deref(),
                Some(
                    "b well below a: a bound of -9223372036854775809 grid steps, past the 64 bits in which a conflict's message holds it"
                )
            );
        } else {
            assert_eq!(unheld, None);
            let row = diagnostic(&conflict, "b well below a");
            assert_eq!(row.lower, i64::MIN);
            assert_eq!(
                row.terms,
                vec![
                    ("b".into(), 1),
                    ("a".into(), -1),
                    ("$choice.0.0".into(), -1)
                ]
            );
        }
    }
}

#[test]
fn declarations_refuse_reserved_names_missing_members_and_missing_fingers() {
    for (edit, words) in [
        (
            0,
            "statements of the same metal need unique, nonempty names without a $ prefix",
        ),
        (1, "names part of the matched group M1/M2"),
        (2, "doesn't ask for the same metal"),
        (3, "is finished"),
        (4, "M2 has 1 of its 6 fingers drawn before the routing"),
    ] {
        let mut req = equal_request(Coverage::NONE);
        let module::Body::Netlist(net) = req.circuit.module.body.as_mut().unwrap() else {
            unreachable!()
        };
        match edit {
            0 => req.graph.same_metals[0].name = "$e".into(),
            1 => req.graph.same_metals[0].members.truncate(1),
            2 => net.intents = vec![group(&["M1", "M2"], &[NC])],
            3 => req.placed.frozen = true,
            4 => {
                let Some(device::Kind::Mosfet(m)) = &mut net.devices[1].kind else {
                    unreachable!()
                };
                m.fingers = 2;
                m.multiplier = 3;
            }
            _ => unreachable!(),
        }
        // Each edit violates the named declaration rule; 2*3 needs six
        // recognized fingers, while this input draws only one for M2.
        let mut c = Constraints::new(5, &[], metric::Native);
        let text = refused_text(keep(
            &req,
            &mut c,
            [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)],
            &[],
            None,
        ));
        assert!(
            text.starts_with("same_metal ") && text.contains(words),
            "{text}"
        );
    }
}

#[test]
fn unrelated_crossings_share_the_remaining_budget_and_exempt_only_the_members_own_nets() {
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
    for (old_height, net, extra, legal) in [
        (0, "x", false, true),
        (5, "x", false, false),
        (5, "g", false, true),
        (5, "d1", false, true),
        (5, "d2", false, true),
        (5, "poly", false, false),
        (0, "poly", false, true),
        (0, "x", true, false),
    ] {
        let mut req = pair_request(NC, None);
        req.placed
            .shapes
            .push(Shape::new("m2", Rect::new(1000, 0, 1500, 20), "x"));
        if old_height > 0 {
            req.placed.shapes.push(Shape::new(
                "m1",
                Rect::new(0, 400, 500, 400 + old_height),
                "x",
            ));
        }
        let mut column = footprint(
            "col",
            "m2",
            [Expr::new("p.x", 0), Expr::new("p.x", 505)],
            [fixed(-500), fixed(1500)],
        );
        column.net = net.into();
        if net == "poly" {
            column.layer = "poly".into();
        }
        let mut c = Constraints::new(5, &[], metric::Native);
        between(&mut c, "p.x", 400, 1000);
        c.ties.push("p.x".into());
        let mut footprints = vec![column];
        if extra {
            // A second intruder covers 5*1000 nm² at M1's left edge;
            // the first covers as much at its right: together 2%, not 1%.
            footprints.push(footprint(
                "second",
                "m1",
                [fixed(-195), fixed(5)],
                [fixed(-500), fixed(1500)],
            ));
        }
        let held = keep(&req, &mut c, channels, &footprints, None).unwrap();
        let fits = held.ruled_out.is_none() && c.solve().is_ok();
        // M2's old 2% leaves no new allowance. M1 allows 5 nm depth
        // without old metal: [495,1000] fits. Old 0.5% leaves only
        // 2.5 nm, rounded down to zero grid steps: 505 cannot fit 500.
        // g exempts both; d1 only M1 (min 400), d2 only M2 (min 500).
        // Another net's poly counts as MP.10 counts it, as the matching
        // test's UNDER_METALS do (`counts_over_gate`), as metal does.
        assert_eq!(fits, legal, "old={old_height}, net={net}");
        if legal {
            let want = match net {
                "g" | "d1" => 400,
                "d2" => 500,
                _ => 495,
            };
            assert_eq!(solved(&mut c)["p.x"], want);
        }
    }
}

#[test]
fn existing_metal_of_a_members_own_net_consumes_none_of_its_allowance() {
    let req = pair_request(NC, None);
    for (net, covered) in [
        ("d2", 0),
        ("g", 0),
        ("s", 0),
        ("b", 0),
        ("d1", 10_000),
        ("x", 10_000),
    ] {
        let shapes: Vec<_> = finger(Rect::new(0, 0, 500, 1000), "d1")
            .into_iter()
            .chain(finger(Rect::new(1000, 0, 1500, 1000), "d2"))
            .chain([Shape::new("m1", Rect::new(1000, 500, 1500, 520), net)])
            .collect();
        let (_, fixed) = own_intent(&req, &shapes).unwrap();
        // M2 owns d2/g/s/b, so its 500*20 nm² strip spends no budget.
        // d1 is M1's terminal only; on M2 it consumes the full 10000 nm².
        assert_eq!(fixed.get("M2"), Some(&BigInt::from(covered)), "{net}");
        assert_eq!(fixed.get("M1"), Some(&BigInt::zero()));
    }
}

#[test]
fn a_rows_conflict_is_preferred_only_when_frames_make_it_independent() {
    let mut c = Constraints::new(5, &[], metric::Native);
    c.add("a.y", "b.y", 100, "b above a", &[], "").unwrap();
    c.add("q.x", "p.x", 10, "p right of q", &[], "").unwrap();
    let pending = vec![
        (
            vec![vec![Wide::new("b.y", "a.y", 0, "a above b", &[])]],
            "first".into(),
            "o".into(),
        ),
        (
            vec![vec![Wide::new("p.x", "q.x", 0, "q right of p", &[])]],
            "second".into(),
            "o".into(),
        ),
    ];
    for framed in [false, true] {
        let mut req = equal_request(Coverage::NONE);
        if framed {
            req.placed.native_rows = request(&request_testing::frames_request(
                request_testing::frames_rows(),
            ))
            .placed
            .native_rows;
            assert!(!req.placed.native_rows.as_ref().unwrap().frames.is_empty());
        }
        let conflict =
            stated_choices(&mut c.freed(&[], None).unwrap(), &req, &pending, 100_000).unwrap();
        let (conflict, unheld) = conflict.unwrap().held();
        assert_eq!(unheld, None);
        // The x cycle needs no vertical room; choose it for a stack.
        // With frames even x may need room, so the first (y) cycle wins.
        let reason = if framed { "b above a" } else { "p right of q" };
        let row = diagnostic(&conflict, reason);
        assert_eq!(row.lower, if framed { 100 / 5 } else { 10 / 5 });
        assert_eq!(conflict.rows.len(), 3); // option, excluding bound, choice
    }
}

#[test]
fn crossing_depth_and_budget_hold_both_signed_64_bit_boundaries_and_wider_depths() {
    for depth in [1_i128 << 63, (1_i128 << 63) + 1, 1_i128 << 101] {
        let mut c = Constraints::new(1, &[], metric::Native);
        let mut keeping = Keeping {
            constraints: &mut c,
            area: Ordered::new(),
            fixed: Ordered::new(),
            zero: BTreeSet::new(),
            placed: Ordered::new(),
            grid: 1,
            crossed_by: Ordered::new(),
            crossed: Vec::new(),
        };
        // One nm of transverse gate edge: a 100*depth nm² total gate
        // area gives depth nm of 1% allowance, hence a -depth bound.
        keeping.area.insert("M1".into(), BigInt::from(100 * depth));
        keeping.fixed.insert("M1".into(), BigInt::zero());
        let mut covers = Ordered::new();
        covers.insert("M1".into(), 1);
        let edge = keeping.kept_beyond(
            &Expr::new("p", 0),
            &fixed(0),
            "edge",
            &covers,
            true,
            "col",
            'x',
            "group",
        );
        if depth == 1_i128 << 63 {
            edge.unwrap();
        } else {
            assert!(
                refused_text(edge)
                    .contains("past the 64 bits in which the solve holds a difference")
            );
        }
        keeping.crossed_by.insert(
            "M1".into(),
            vec![Crossed {
                name: "z".into(),
                edge: fixed(0),
                sign: 1,
                length: 1,
            }],
        );
        let budget = budgets(&mut keeping);
        if depth == 1_i128 << 63 {
            budget.unwrap();
        } else {
            assert!(refused_text(budget).contains(&format!(
                "a bound of {} grid steps, past the 64 bits in which the solve holds a row",
                -depth
            )));
        }
        // A row-relative edge can itself pass 64 bits. With edge=1-2d,
        // the same budget gives -[d+(1-2d)]=d-1: i64::MAX, then +1.
        keeping.crossed_by.get_mut("M1").unwrap()[0].edge = Expr::new("$zero", 1 - 2 * depth);
        let positive = budgets(&mut keeping);
        if depth == 1_i128 << 63 {
            positive.unwrap();
        } else {
            assert!(refused_text(positive).contains(&format!(
                "a bound of {} grid steps, past the 64 bits in which the solve holds a row",
                depth - 1
            )));
        }
    }
}

#[test]
fn a_partial_remaining_depth_rounds_down_before_the_gap_is_tested() {
    let mut c = Constraints::new(5, &[], metric::Native);
    let mut keeping = Keeping {
        constraints: &mut c,
        area: Ordered::new(),
        fixed: Ordered::new(),
        zero: BTreeSet::new(),
        placed: Ordered::new(),
        grid: 5,
        crossed_by: Ordered::new(),
        crossed: Vec::new(),
    };
    keeping.area.insert("M1".into(), BigInt::from(500_000));
    keeping.fixed.insert("M1".into(), BigInt::from(2500));
    let mut covers = Ordered::new();
    covers.insert("M1".into(), 1000);
    // (1%*500000-2500)/1000 = 2.5 nm; on the 5 nm grid it is zero.
    // Without rounding, 2 whole nm would wrongly admit a 502 nm column
    // into a 500 nm gap whose other member has no allowance left.
    assert_eq!(keeping.depth(&covers), BigInt::zero());
    keeping.fixed.insert("M1".into(), BigInt::zero());
    assert_eq!(keeping.depth(&covers), BigInt::from(5));
}

#[test]
fn no_gates_add_no_keep_off_and_a_contradiction_before_adds_none() {
    let req = pair_request(NC, None);
    let mut c = Constraints::new(5, &[], metric::Native);
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    let kept = kept_with(
        &req,
        &mut c,
        std::slice::from_ref(&column),
        &[],
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        None,
    )
    .unwrap();
    assert_eq!((kept.gates.len(), kept.crossed.len()), (0, 0));
    assert!(kept.ruled_out.is_none() && kept.unheld.is_none());
    solved(&mut c);
    // A preexisting positive cycle prevents deriving keep-off choices.
    c.add("a", "b", 10, "a below b", &[], "").unwrap();
    c.add("b", "a", 10, "b below a", &[], "").unwrap();
    let held = keep(
        &equal_request(Coverage::NONE),
        &mut c,
        [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)],
        &[column],
        None,
    )
    .unwrap();
    // The existing contradiction leaves the recognized gates intact and
    // adds no keep-off conflict; the difference solve still owns the error.
    assert_eq!(held.gates.len(), 2);
    assert!(held.ruled_out.is_none());
    assert!(matches!(
        propagated(&c, &[off("v", 260, 1260)], false),
        Err(Error::Constraint { .. })
    ));
}

#[test]
fn a_place_off_a_gate_is_a_choice_of_the_same_metal() {
    // A column v of half-width 150 off a gate from 260 to 1260, free from
    // -5000 to 5000: either side holds somewhere, neither everywhere, so
    // the solve chooses one, a choice that says it chooses a place by a
    // matched group's gates, which a failure at a limit counts among the
    // same metal's (failures.rs's `OpenChoices`), and none of the pads',
    // the frames' or the latch-up's.
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "v", -5000, 5000);
    let req = equal_request(Coverage::NONE);
    assert!(
        stated_choices(&mut c, &req, &[off("v", 260, 1260)], 100_000)
            .unwrap()
            .is_none()
    );
    let kinds: Vec<(Chooses, usize)> = c
        .choices
        .iter()
        .map(|c| (c.chooses, c.options.len()))
        .collect();
    assert_eq!(kinds, [(Chooses::SameMetal, 2)]);
}

/// `pair_request`'s M1 and M2 with M3, a third member of their group, which
/// asks for `intent`, that no shape here draws: a group split across cuts,
/// of which the request draws M1 and M2; stated of M1 and M2 alone by "e"
/// at `coverage` where given; a subcell's request, a cut's, where `cut`.
fn split_request(intent: match_group::Geometry, coverage: Option<Coverage>, cut: bool) -> Request {
    let mut req = pair_request(intent, coverage);
    let module::Body::Netlist(net) = req.circuit.module.body.as_mut().unwrap() else {
        unreachable!()
    };
    net.devices.push(mosfet("M3", "d3", "g", "s", "b"));
    net.intents = vec![group(&["M1", "M2", "M3"], &[intent])];
    req.circuit.cut = cut;
    req
}

#[test]
fn a_cuts_same_metal_of_part_of_a_group_holds_the_members_that_it_names() {
    let channels = [Rect::new(0, 0, 500, 1000), Rect::new(1000, 0, 1500, 1000)];
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", -100), Expr::new("p.x", 100)],
        [fixed(-500), fixed(1500)],
    );
    // A subcell's: M1 and M2, the members that it draws, each with all its
    // fingers, as the statement names them; M3, which no shape draws, is
    // none of its, and short of none of its fingers.
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "p.x", 200, 1800);
    c.ties.push("p.x".into());
    let req = split_request(EQ, Some(Coverage::NONE), true);
    let held = keep(&req, &mut c, channels, std::slice::from_ref(&column), None).unwrap();
    assert_eq!(held.gates.len(), 2);
    assert!(held.ruled_out.is_none());
    let x = i64::try_from(solved(&mut c)["p.x"]).expect("a coordinate");
    let at = Rect::new(x - 100, -500, x + 100, 1500);
    assert_eq!(
        channels.iter().map(|g| overlap(at, *g)).sum::<i128>(),
        0,
        "the column at {x}"
    );
    // A leaf's, not a cut's, names the group whole, so part of one is
    // refused, by `Layout.state`'s check; and a cut's at "equal" is too.
    for (coverage, cut, words) in [
        (
            Coverage::NONE,
            false,
            "names part of the matched group M1/M2/M3: a block's own layout states the same \
             metal of a group whole",
        ),
        (
            Coverage::EQUAL,
            true,
            "names part of the matched group M1/M2/M3, which a subcell states at coverage \
             \"none\" alone",
        ),
    ] {
        let mut c = Constraints::new(5, &[], metric::Native);
        let req = split_request(EQ, Some(coverage), cut);
        let text = refused_text(keep(&req, &mut c, channels, &[], None));
        assert!(text.contains(words), "{text}");
    }
}

#[test]
fn a_cuts_default_hold_counts_the_modules_members_and_holds_those_that_it_draws() {
    // The group M1/M2/M3 asks for no unrelated conductors, and the cut
    // draws M1 alone: the group is held, as its MOSFETs are the module's,
    // M1 with its gates, M2 and M3 of none, of no area.
    let req = split_request(NC, None, true);
    let IntentGroups { groups, .. } = intent_groups(&req);
    assert_eq!(
        groups,
        [(
            "no unrelated conductors over M1/M2/M3".to_string(),
            ["M1", "M2", "M3"].map(String::from).to_vec()
        )]
    );
    let shapes: Vec<Shape> = finger(Rect::new(0, 0, 500, 1000), "d1").into();
    let (area, before) = own_intent(&req, &shapes).unwrap();
    for (member, gates) in [("M1", 500_000), ("M2", 0), ("M3", 0)] {
        assert_eq!(area.get(member), Some(&BigInt::from(gates)), "{member}");
        assert_eq!(before.get(member), Some(&BigInt::zero()), "{member}");
    }
    // A column of x over the finger: kept within 1 % of M1's gate area, by
    // a crossing 5 nm deep at most; no budget row of M2's or M3's, which no
    // crossing reaches, and no refusal over them, of no gates.
    let column = footprint(
        "col",
        "m2",
        [Expr::new("p.x", 0), Expr::new("p.x", 505)],
        [fixed(-500), fixed(1500)],
    );
    let mut c = Constraints::new(5, &[], metric::Native);
    between(&mut c, "p.x", 400, 1000);
    c.ties.push("p.x".into());
    let kept = kept_with(
        &req,
        &mut c,
        std::slice::from_ref(&column),
        &shapes,
        &Ordered::new(),
        &Ordered::new(),
        &Ordered::new(),
        None,
    )
    .unwrap();
    assert!(kept.ruled_out.is_none());
    let held: Vec<(&str, usize)> = (kept.held.iter())
        .map(|h| (h.member.as_str(), h.gates.len()))
        .collect();
    assert_eq!(held, [("M1", 1), ("M2", 0), ("M3", 0)]);
    assert_eq!(solved(&mut c)["p.x"], 495);
    // The drawing's check passes the members of no gates, whose 1 % of
    // nothing is nothing, and refuses a fill over M1's gate past it.
    check_held(&kept.held, &[], &shapes).unwrap();
    let fill = Shape::new("m1", Rect::new(0, 0, 500, 20), "x");
    let text = refused_text(check_held(&kept.held, &[("fill".into(), fill)], &shapes));
    assert!(text.contains("of M1's"), "{text}");
}
