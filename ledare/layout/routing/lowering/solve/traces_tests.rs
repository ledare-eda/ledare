// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The lowering's values as trace.proto's messages, held to the equations
//! that constructed them and to protobuf's field and ZigZag rules:
//! a Constraints' differences, rows, pinned variables,
//! objective, extent, ties and variables, and footprints' edges, at either
//! end of 64 bits and past them, which the trace writes in decimal
//! (`Expression.wide`); a metric's events and its native calls; and a
//! crossing's band past 64 bits.

use std::collections::BTreeSet;

use buffa::Message;
use metric::Native;

use super::*;

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

fn footprint(owner: &str, layer: &str, net: &str, edges: [(&str, i128); 4]) -> Footprint {
    let [x0, y0, x1, y1] = edges.map(|(v, k)| Expr::new(v, k));
    Footprint {
        owner: owner.into(),
        layer: layer.into(),
        net: net.into(),
        x0,
        y0,
        x1,
        y1,
        joins: BTreeSet::new(),
        of: Vec::new(),
    }
}

/// An expected term, written directly from the test's equation.
fn expected_term(variable: &str, coefficient: i64) -> trace::Term {
    trace::Term {
        variable: variable.into(),
        coefficient,
        ..Default::default()
    }
}

/// A dimensionless equation's expected trace row. None of these variables
/// denotes an axis or an edge, so each term contributes an empty string.
fn expected_row(
    terms: &[(&str, i64)],
    lower: i64,
    upper: Option<i64>,
    reason: &str,
    names_: &[&str],
    source: &str,
) -> trace::Row {
    trace::Row {
        terms: terms.iter().map(|&(n, k)| expected_term(n, k)).collect(),
        lower,
        upper,
        reason: reason.into(),
        names: names(names_),
        source: source.into(),
        axes: vec![String::new(); terms.len()],
        edges: vec![String::new(); terms.len()],
        ..Default::default()
    }
}

#[test]
fn an_assembled_event_keeps_its_fields_and_protobuf_encoding() {
    let pinned = [("$row.r", 120), ("$frame.f", -40)];
    let mut c = Constraints::new(5, &pinned, Native);
    c.add("$zero", "a", 7, "a past 7", &names(&["a"]), "src")
        .expect("held");
    c.add("a", "b", 1 << 62, "b far", &[], "").expect("held");
    c.reflected(
        "a",
        "b",
        100,
        "a, b about",
        &names(&["a", "b"]),
        &names(&["$row.r"]),
        "pair",
    )
    .expect("held");
    c.at_least_apart("g", "a", "b", "a reaches b", &[], "reach");
    c.objective.insert("a".into(), 1);
    c.objective.insert("g".into(), 2);
    c.extent.insert("$top".into(), 1);
    c.ties = names(&["$top", "a.x", "b"]);
    let most = i128::from(i64::MAX);
    let mut w = footprint(
        "w",
        "m1",
        "n",
        [
            ("a.x", -5),
            ("a.y", 0),
            ("b.x", most + 1),
            ("b.y", -most - 2),
        ],
    );
    w.joins = BTreeSet::from(["z".to_string(), "a".to_string()]);
    w.of = names(&["p", "q"]);
    let v = footprint(
        "v",
        "",
        "",
        [
            ("$zero", -most - 1),
            ("$zero", -1),
            ("$zero", most),
            ("$zero", 2),
        ],
    );
    let pinned: Vec<(String, i64)> = pinned.iter().map(|&(n, k)| (n.to_string(), k)).collect();
    let event = assembled(&[w, v], &c, &pinned);
    let Some(Kind::Assembled(found)) = &event.kind else {
        panic!("assembled");
    };
    // Footprints keep their sequence and of-list; joins are a sorted set.
    // Offsets at -2^63 and 2^63-1 fit sint64, those just outside use decimal.
    let edge = |variable: &str, offset, wide: &str| trace::Expression {
        variable: variable.into(),
        offset,
        wide: wide.into(),
        ..Default::default()
    };
    let expected = vec![
        trace::Footprint {
            owner: "w".into(),
            layer: "m1".into(),
            net: "n".into(),
            x0: buffa::MessageField::some(edge("a.x", -5, "")),
            y0: buffa::MessageField::some(edge("a.y", 0, "")),
            x1: buffa::MessageField::some(edge("b.x", 0, "9223372036854775808")),
            y1: buffa::MessageField::some(edge("b.y", 0, "-9223372036854775809")),
            joins: names(&["a", "z"]),
            of: names(&["p", "q"]),
            ..Default::default()
        },
        trace::Footprint {
            owner: "v".into(),
            x0: buffa::MessageField::some(edge("$zero", i64::MIN, "")),
            y0: buffa::MessageField::some(edge("$zero", -1, "")),
            x1: buffa::MessageField::some(edge("$zero", i64::MAX, "")),
            y1: buffa::MessageField::some(edge("$zero", 2, "")),
            ..Default::default()
        },
    ];
    assert_eq!(found.footprints, expected);
    // A difference rounds UP to the 5 nm grid: 7 -> 10, 2^62 -> 2^62+1.
    // Reflection adds the pinned row offset: (100+120)/5 = 44 grid units.
    // g >= |a-b| expands into g-a+b>=0 and g+a-b>=0, in that order.
    let expected_constraints = trace::Constraints {
        grid: 5,
        pinned: vec![expected_term("$row.r", 120), expected_term("$frame.f", -40)],
        differences: vec![
            trace::Difference {
                before: "$zero".into(),
                after: "a".into(),
                distance: 10,
                reason: "a past 7".into(),
                names: names(&["a"]),
                source: "src".into(),
                ..Default::default()
            },
            trace::Difference {
                before: "a".into(),
                after: "b".into(),
                distance: (1 << 62) + 1,
                reason: "b far".into(),
                ..Default::default()
            },
        ],
        sums: vec![
            expected_row(
                &[("a", 1), ("b", 1)],
                44,
                Some(44),
                "a, b about",
                &["a", "b"],
                "pair",
            ),
            expected_row(
                &[("g", 1), ("a", -1), ("b", 1)],
                0,
                None,
                "a reaches b",
                &[],
                "reach",
            ),
            expected_row(
                &[("g", 1), ("a", 1), ("b", -1)],
                0,
                None,
                "a reaches b",
                &[],
                "reach",
            ),
        ],
        objective: vec![expected_term("a", 1), expected_term("g", 2)],
        extent: vec![expected_term("$top", 1)],
        ties: names(&["$top", "a.x", "b"]),
        variables: names(&["$zero", "a", "b", "g"]),
        ..Default::default()
    };
    assert_eq!(found.constraints.as_option(), Some(&expected_constraints));
    // Expression's string field 1 has wire tag (1<<3)|2=0x0a, length 3.
    // Its sint64 field 2 has tag 0x10, ZigZag(-5)=2*5-1=9.
    assert_eq!(
        found.footprints[0].x0.encode_to_vec(),
        b"\x0a\x03a.x\x10\x09"
    );
    // 2^63 is outside sint64: field 3's tag 0x1a, 19 decimal bytes (0x13),
    // and omitted zero offset, rather than truncating or wrapping its sign.
    assert_eq!(
        found.footprints[0].x1.encode_to_vec(),
        b"\x0a\x03b.x\x1a\x139223372036854775808"
    );
    // The full message, including optional bounds and nested expressions,
    // must retain those independently checked fields through its wire form.
    assert_eq!(
        trace::Event::decode_from_slice(&event.encode_to_vec()).expect("decode"),
        event
    );
}

#[test]
fn a_recorder_keeps_metric_identity_calls_and_native_events() {
    let mut events: Vec<trace::Event> = Vec::new();
    {
        let recorder = Recorder::new(Native, &mut events);
        let rows = vec![
            Row::new(&[("x", 1)], 5, None, "x past 5"),
            Row::new(&[("x", -1)], -2, None, "x before 2"),
            Row::new(&[("$zero", 1)], 0, Some(0), "o"),
        ];
        let variables = names(&["$zero", "x"]);
        let mut narrowed = metric::IntegerMetric::new(
            &variables,
            rows.clone(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        narrowed.traced();
        let objective = [("x".to_string(), 1)];
        assert!(
            narrowed
                .solve(&objective, None, &[], true, true, &[], None)
                .is_err()
        );
        let mut held = metric::IntegerMetric::new(
            &variables,
            rows[1..].to_vec(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        held.traced();
        held.minimum(&objective).expect("a least");
        held.minimum(&objective).expect("a least");
        held.anchored(&[("x".into(), 2)]).expect("anchored");
        held.anchored(&[("x".into(), 1 << 70)]).expect("anchored");
        let mut c = Constraints::new(5, &[], recorder.clone());
        c.add("$zero", "a", 0, "a from the origin", &[], "")
            .expect("held");
        c.add("$zero", "b", 0, "b from the origin", &[], "")
            .expect("held");
        c.summed(
            &[("a".into(), 1), ("b".into(), 1)],
            10,
            "a and b together",
            &[],
        )
        .expect("held");
        c.one_of(
            "apart",
            constraints::Chooses::FrameSide,
            &[
                vec![placing::Wide::new("a", "b", 5, "b right of a", &[])],
                vec![placing::Wide::new("b", "a", 5, "a right of b", &[])],
            ],
            "a and b apart",
            &[],
            100,
            None,
        )
        .expect("held");
        let solved = c.solve().expect("solved");
        c.settle(&solved).expect("settled");
        c.bound("a", "b").expect("a bound");
        // An older metric's call after newer ones, and a conflict asked of
        // a metric directly.
        held.minimum(&[("x".to_string(), 2)]).expect("a least");
        let mut asked = metric::IntegerMetric::new(
            &variables,
            rows.clone(),
            1,
            BTreeSet::new(),
            Vec::new(),
            recorder.clone(),
        );
        asked.traced();
        assert!(asked.conflict().is_ok());
    }
    // Model identities are assigned in construction order: failed solve 0,
    // held query 1, choice solve 2, settled choice 3, direct conflict 4.
    // Native calls precede their API events. The cached second minimum has
    // no native call, nor does the obviously out-of-half-box anchor.
    let mut model_id = 0;
    let identities: Vec<(&str, u32)> = events
        .iter()
        .map(|event| match event.kind.as_ref().expect("kind") {
            Kind::Model(_) => {
                let id = model_id;
                model_id += 1;
                ("model", id)
            }
            Kind::Native(n) => (n.entry.as_str(), n.metric.expect("native metric")),
            Kind::Solve(c) => ("solved", c.metric),
            Kind::Minimum(c) => ("minimum", c.metric),
            Kind::Anchored(c) => ("anchored", c.metric),
            Kind::Conflict(c) => ("conflict", c.metric),
            other => panic!("unexpected {other:?}"),
        })
        .collect();
    assert_eq!(
        identities,
        [
            ("model", 0),
            ("solve", 0),
            ("narrow", 0),
            ("solved", 0),
            ("model", 1),
            ("minimize", 1),
            ("minimum", 1),
            ("minimum", 1),
            ("minimize", 1),
            ("anchored", 1),
            ("anchored", 1),
            ("model", 2),
            ("solve", 2),
            ("solved", 2),
            ("model", 3),
            ("minimize", 3),
            ("minimum", 3),
            ("minimize", 1),
            ("minimum", 1),
            ("model", 4),
            ("narrow", 4),
            ("conflict", 4),
        ]
    );
    let mut work = [0.0; 5];
    let mut minima = 0;
    let mut native_queries = 0;
    let mut anchors = 0;
    let mut models = 0;
    for event in &events {
        match event.kind.as_ref().expect("kind") {
            Kind::Model(m) => {
                assert_eq!(m.grid, if models == 2 || models == 3 { 5 } else { 1 });
                let limits = m.limits.as_option().expect("limits");
                // Build limits: 50 work, 100000 conflicts, 200 budget and a
                // narrowing's 10. Work is stored as the IEEE bits, not an
                // integer cast of units.
                assert_eq!(
                    (limits.work, limits.conflicts, limits.budget, limits.narrow),
                    (
                        50.0f64.to_bits(),
                        100_000,
                        200.0f64.to_bits(),
                        10.0f64.to_bits()
                    )
                );
                assert!(m.determined.is_empty());
                let rows = if models == 0 || models == 4 {
                    vec![
                        expected_row(&[("x", 1)], 5, None, "x past 5", &[], ""),
                        expected_row(&[("x", -1)], -2, None, "x before 2", &[], ""),
                        expected_row(&[("$zero", 1)], 0, Some(0), "o", &[], ""),
                    ]
                } else if models == 1 {
                    vec![
                        expected_row(&[("x", -1)], -2, None, "x before 2", &[], ""),
                        expected_row(&[("$zero", 1)], 0, Some(0), "o", &[], ""),
                    ]
                } else {
                    // Grid 5: a,b>=0; a+b=10/5=2. Before settling, binary
                    // z0 chooses b-a>=1, relaxed by big/grid=100/5=20;
                    // z1 chooses its reverse, and z0+z1>=1. Settling keeps
                    // b-a>=1 and removes both binaries.
                    let mut rows = vec![
                        expected_row(
                            &[("a", 1), ("$zero", -1)],
                            0,
                            None,
                            "a from the origin",
                            &[],
                            "",
                        ),
                        expected_row(
                            &[("b", 1), ("$zero", -1)],
                            0,
                            None,
                            "b from the origin",
                            &[],
                            "",
                        ),
                    ];
                    if models == 3 {
                        rows.push(expected_row(
                            &[("b", 1), ("a", -1)],
                            1,
                            None,
                            "b right of a",
                            &[],
                            "",
                        ));
                    }
                    rows.push(expected_row(
                        &[("a", 1), ("b", 1)],
                        2,
                        Some(2),
                        "a and b together",
                        &[],
                        "",
                    ));
                    if models == 2 {
                        rows.extend([
                            expected_row(
                                &[("b", 1), ("a", -1), ("$choice.apart.0", -20)],
                                -19,
                                None,
                                "b right of a",
                                &[],
                                "",
                            ),
                            expected_row(
                                &[("a", 1), ("b", -1), ("$choice.apart.1", -20)],
                                -19,
                                None,
                                "a right of b",
                                &[],
                                "",
                            ),
                            expected_row(
                                &[("$choice.apart.0", 1), ("$choice.apart.1", 1)],
                                1,
                                None,
                                "a and b apart",
                                &[],
                                "",
                            ),
                        ]);
                    }
                    rows.push(expected_row(
                        &[("$zero", 1)],
                        0,
                        Some(0),
                        "coordinate origin",
                        &[],
                        "",
                    ));
                    rows
                };
                assert_eq!(m.rows, rows);
                let choices = if models == 2 {
                    names(&["$choice.apart.0", "$choice.apart.1"])
                } else {
                    Vec::new()
                };
                assert_eq!(m.choices, choices);
                let vars = if models == 2 {
                    names(&["$choice.apart.0", "$choice.apart.1", "$zero", "a", "b"])
                } else if models == 3 {
                    names(&["$zero", "a", "b"])
                } else {
                    names(&["$zero", "x"])
                };
                assert_eq!(m.variables, vars);
                // Only the settled metric carries work, exactly its predecessor's.
                work[models] = if models == 3 { work[2] } else { 0.0 };
                assert_eq!(f64::from_bits(m.work), work[models]);
                models += 1;
            }
            Kind::Native(n) => {
                let id = n.metric.expect("metric") as usize;
                assert_eq!(f64::from_bits(n.budget), 200.0 - work[id]);
                let units = f64::from_bits(n.work);
                assert!(units.is_finite() && (0.0..50.0).contains(&units));
                work[id] += units;
                assert!(n.error.is_empty());
                // solve: seven row arrays and eight level arrays; minimize:
                // seven row arrays, objective columns/costs and hint; narrow:
                // just the seven row arrays. metric_tests' traced-solver
                // test derives all these arrays and their order from a>=3
                // and hashes their explicit values independently of Traced.
                // Below, unequal sentinels hold the trace's copying.
                assert_eq!(
                    n.arrays.len(),
                    match n.entry.as_str() {
                        "solve" => 15,
                        "minimize" => 10,
                        "narrow" => 7,
                        _ => panic!("entry"),
                    }
                );
                assert!(n.arrays.iter().all(|a| a.len() == 32));
                assert_eq!(
                    n.outcome,
                    if id == 0 || id == 4 {
                        "INFEASIBLE"
                    } else {
                        "OPTIMAL"
                    }
                );
                if id == 1 {
                    // x<=2, lower box edge -BOX: min(x)=-BOX, min(2x)=-2BOX.
                    // An empty objective asks only for the anchor x=2, hence 0.
                    assert_eq!(
                        n.objective,
                        match native_queries {
                            0 => -cpsat::BOX,
                            1 => 0,
                            2 => -2 * cpsat::BOX,
                            _ => panic!("extra query"),
                        }
                    );
                    native_queries += 1;
                }
            }
            Kind::Minimum(m) => {
                let (terms_, least) = match minima {
                    0 | 1 => (vec![expected_term("x", 1)], -cpsat::BOX),
                    // a+b=2 and b-a>=1 force (a,b)=(0,2) in grid units:
                    // difference 2, not 1 (the sum fixes its parity).
                    2 => (vec![expected_term("b", 1), expected_term("a", -1)], 2),
                    3 => (vec![expected_term("x", 2)], -2 * cpsat::BOX),
                    _ => panic!("extra minimum"),
                };
                assert_eq!(m.terms, terms_);
                assert_eq!(m.result, Some(minimum::Result::Least(least)));
                minima += 1;
            }
            Kind::Anchored(a) => {
                if anchors == 0 {
                    assert_eq!(a.values, vec![expected_term("x", 2)]);
                    assert_eq!(a.result, Some(anchored::Result::Anchored(true)));
                } else {
                    // 2^70 is past i64 and the half box, kept as exact decimal.
                    assert_eq!(
                        a.values,
                        vec![trace::Term {
                            variable: "x".into(),
                            wide: (1i128 << 70).to_string(),
                            ..Default::default()
                        }]
                    );
                    assert_eq!(a.result, Some(anchored::Result::Anchored(false)));
                }
                anchors += 1;
            }
            Kind::Solve(s) => {
                assert!(s.rest && s.narrow && s.preference.as_option().is_none());
                // Direct solve omits extent; Constraints::solve supplies its
                // empty extent mapping, which the trace must keep present.
                assert_eq!(
                    s.extent.as_option().cloned(),
                    if s.metric == 0 {
                        None
                    } else {
                        Some(trace::Terms::default())
                    }
                );
                assert!(s.ties.is_empty() && s.levels.is_empty());
                if s.metric == 0 {
                    assert_eq!(s.objective, vec![expected_term("x", 1)]);
                    let Some(solve::Result::Failure(f)) = &s.result else {
                        panic!("failure")
                    };
                    // x>=5 and -x>=-2 sum to 0>=3: factors [1,1], two
                    // contradictory rows out of three; $zero=0 is irrelevant.
                    assert_eq!(f.kind, failure::Kind::CONSTRAINT);
                    assert!(f.message.is_empty());
                    // Error::of carries the conflict alone. Its trace uses
                    // the default lead and no held rule, reason or notes.
                    assert_eq!(f.lead, "conflict");
                    assert!(
                        f.held.is_empty()
                            && f.reason.is_empty()
                            && f.notes.is_empty()
                            && f.names.is_empty()
                    );
                    let c = f.conflict.as_option().expect("conflict");
                    assert_eq!(
                        c.rows,
                        vec![
                            expected_row(&[("x", 1)], 5, None, "x past 5", &[], ""),
                            expected_row(&[("x", -1)], -2, None, "x before 2", &[], "")
                        ]
                    );
                    assert_eq!(
                        c.factors.as_option().expect("factors").factors,
                        names(&["1", "1"])
                    );
                    assert_eq!((c.grid, c.of, c.off_grid, c.chooses), (1, 3, false, false));
                    assert!(c.stopped.is_empty());
                } else {
                    assert!(s.objective.is_empty());
                    let Some(solve::Result::Values(v)) = &s.result else {
                        panic!("values")
                    };
                    // First binary wins the tie, then a=0 minimizes the cell;
                    // a+b=2 fixes b=2. This is the metric call's trace,
                    // before Constraints rescales coordinates to nanometers.
                    assert_eq!(
                        v.terms,
                        vec![
                            expected_term("$choice.apart.0", 1),
                            expected_term("$choice.apart.1", 0),
                            expected_term("$zero", 0),
                            expected_term("a", 0),
                            expected_term("b", 2)
                        ]
                    );
                }
            }
            Kind::Conflict(c) => {
                let Some(conflict_call::Result::Conflict(found)) = &c.result else {
                    panic!("conflict")
                };
                let Some(Kind::Solve(s)) = &events[3].kind else {
                    panic!("solve")
                };
                let Some(solve::Result::Failure(f)) = &s.result else {
                    panic!("failure")
                };
                // The same contradictory pair is found when asked directly.
                assert_eq!(Some(found.as_ref()), f.conflict.as_option());
            }
            other => panic!("unexpected {other:?}"),
        }
        assert_eq!(
            trace::Event::decode_from_slice(&event.encode_to_vec()).expect("decode"),
            *event
        );
    }
    assert_eq!((models, minima, anchors), (5, 4, 2));
    // Native trace is a field-for-field copy, not a hash computation. Unequal
    // sentinel arrays catch omission, reversal and accidental point/array swaps;
    // distinct scalar values catch miswired result fields without solver goldens.
    let call = Call {
        entry: "solve",
        arrays: vec![[3; 32], [5; 32]],
        budget: 7.5,
        error: "sentinel".into(),
        outcome: Some(cpsat::Outcome::Optimal),
        level: 2,
        objective: -3,
        optima: vec![4, -5],
        point: Some([7; 32]),
        rows: vec![2, 0],
        kept: vec![vec![1, 0], Vec::new(), vec![6]],
        needed: vec![true, false, true],
        work: 0.25,
        conflicts: 11,
        solves: 13,
    };
    assert_eq!(
        native(Some(1), &call),
        trace::Native {
            metric: Some(1),
            entry: "solve".into(),
            arrays: vec![vec![3; 32], vec![5; 32]],
            budget: 7.5f64.to_bits(),
            error: "sentinel".into(),
            outcome: "OPTIMAL".into(),
            level: 2,
            objective: -3,
            optima: vec![4, -5],
            point: vec![7; 32],
            rows: vec![2, 0],
            kept_starts: vec![0, 2, 2, 3],
            kept: vec![1, 0, 6],
            needed: vec![true, false, true],
            work: 0.25f64.to_bits(),
            conflicts: 11,
            solves: 13,
            ..Default::default()
        }
    );
}

#[test]
fn a_crossings_band_past_64_bits_is_written_in_decimal() {
    // The crossings' recorded bytes: a band's bottom or top in its sint64
    // where it fits 64 bits, else in decimal in `wide_y0` or `wide_y1`, the
    // sint64 then 0.
    let crossing = |y0: i128, y1: i128| Crossing {
        owner: "col".into(),
        layer: "m2".into(),
        band: results::Band {
            statement: "e".into(),
            row: "$row.r".into(),
            y0,
            y1,
            frame: "$zero".into(),
        },
    };
    for (c, expected) in [
        (
            crossing(9_223_372_036_854_775_000, 9_223_372_036_854_776_000),
            "0a03636f6c12026d321a0165220624726f772e7228b0f3ffffffffffffff013a05247a65726f4a13\
             39323233333732303336383534373736303030",
        ),
        (
            crossing(9_223_372_036_854_775_000, 9_223_372_036_854_775_800),
            "0a03636f6c12026d321a0165220624726f772e7228b0f3ffffffffffffff0130f0ffffffffffffff\
             ff013a05247a65726f",
        ),
        (
            crossing(-9_223_372_036_854_775_809, 5),
            "0a03636f6c12026d321a0165220624726f772e72300a3a05247a65726f42142d3932323333373230\
             3336383534373735383039",
        ),
    ] {
        let event = discovered(
            &[],
            &BTreeSet::from([c]),
            &Found::of(Pass::Decide),
            &[],
            &[],
        );
        let Some(Kind::Discovered(found)) = event.kind else {
            panic!("a discovered event");
        };
        let bytes = found.crossings[0].encode_to_vec();
        let hex: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, expected);
    }
}

/// A solver that answers every call as optimal at no point, each spending
/// the next of the deterministic times that its clones share, in turn.
#[derive(Clone)]
struct Spending(std::rc::Rc<RefCell<std::collections::VecDeque<f64>>>);

impl Spending {
    fn next(&self) -> f64 {
        self.0
            .borrow_mut()
            .pop_front()
            .expect("a work for each call")
    }
}

impl Solver for Spending {
    fn minimize(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _objective: &cpsat::Objective<'_>,
        _hint: &[i64],
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        Ok(cpsat::Solution {
            outcome: cpsat::Outcome::Optimal,
            objective: 0,
            point: Vec::new(),
            work: self.next(),
            conflicts: 0,
        })
    }

    fn solve(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _levels: &cpsat::Levels<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        Ok(cpsat::Solved {
            outcome: cpsat::Outcome::Optimal,
            level: 0,
            optima: Vec::new(),
            point: Vec::new(),
            work: self.next(),
            conflicts: 0,
            solves: 1,
        })
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        Ok(cpsat::Conflict {
            outcome: cpsat::Outcome::Infeasible,
            rows: Vec::new(),
            kept: Vec::new(),
            needed: Vec::new(),
            work: self.next(),
            conflicts: 0,
            solves: 1,
        })
    }
}

#[test]
fn a_recorder_adds_up_each_passs_native_calls_by_kind_in_their_order() {
    let works = [64.0, 1.0, 1e16, 1.0, 0.5, 0.25, 0.125];
    let solver = Spending(std::rc::Rc::new(RefCell::new(works.into())));
    let mut events: Vec<trace::Event> = Vec::new();
    let work = {
        let mut recorder = Recorder::new(solver, &mut events);
        let (empty, column) = ([], [0]);
        let rows = cpsat::Rows {
            starts: &[0],
            columns: &empty,
            coefficients: &[],
            lower: &[],
            upper: &[],
            column_lower: &[0],
            column_upper: &[0],
            enforcement_column: &[],
            enforcement_negated: &[],
        };
        let levels = cpsat::Levels {
            lead_starts: &[0],
            lead_columns: &empty,
            lead_costs: &[],
            ties: &empty,
            before_starts: &[0],
            before: &empty,
            after_starts: &[0],
            after: &empty,
        };
        let least = cpsat::Objective {
            columns: &column,
            costs: &[1],
        };
        let point = cpsat::Objective {
            columns: &empty,
            costs: &[],
        };
        let limits = metric::Limits::DEFAULT.solve();
        // A call before any pass, 64 units, counts in none.
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        // The single-cut pass: a solve, a least of a term and a solve, 1,
        // 1e16 and 1 units. In their order, (1 + 1e16) + 1 rounds each 1
        // away (1e16 + 1 is halfway between two doubles, whose step is 2
        // there, and rounds to the even one, 1e16), so the pass spent
        // 1e16, where its kinds' sums added, 2 + 1e16, give 1e16 + 2.
        recorder.pass(Pass::SingleCut);
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        recorder
            .minimize(&rows, &least, &[], 110.0, limits)
            .expect("a least");
        recorder
            .solve(&rows, &levels, 110.0, limits)
            .expect("solved");
        // The decide pass, which calls nothing, listed all the same.
        recorder.pass(Pass::Decide);
        // The draw pass, through a clone, as every metric's solver is one:
        // a narrowing, a point (a least of no terms) and a least of a
        // term, which its work lists in `Call`'s order, not the calls'.
        recorder.pass(Pass::Draw);
        let mut clone = recorder.clone();
        clone.narrow(&rows, 110.0, limits).expect("narrowed");
        clone
            .minimize(&rows, &point, &[], 110.0, limits)
            .expect("a point");
        clone
            .minimize(&rows, &least, &[], 110.0, limits)
            .expect("a least");
        recorder.work()
    };
    let spent = |call, calls, units| work::Spent { call, calls, units };
    let single_cut = PassWork {
        pass: Pass::SingleCut,
        spent: vec![
            spent(NativeCall::Solve, 2, 2.0),
            spent(NativeCall::Minimum, 1, 1e16),
        ],
        units: 1e16,
    };
    let decide = PassWork {
        pass: Pass::Decide,
        spent: Vec::new(),
        units: 0.0,
    };
    let draw = PassWork {
        pass: Pass::Draw,
        spent: vec![
            spent(NativeCall::Minimum, 1, 0.125),
            spent(NativeCall::Anchored, 1, 0.25),
            spent(NativeCall::Narrow, 1, 0.5),
        ],
        units: 0.875,
    };
    // In all, the passes' units in their order: (1e16 + 0) + 0.875, which
    // rounds to 1e16 again.
    assert_eq!(
        work,
        Work {
            passes: vec![single_cut, decide, draw],
            units: 1e16,
        }
    );
    // Every call is written as its event all the same, the first among
    // them.
    let natives = events
        .iter()
        .filter(|e| matches!(e.kind, Some(Kind::Native(_))))
        .count();
    assert_eq!(natives, works.len());
}

#[test]
fn a_rows_enforcement_literal_is_written_and_none_is_empty() {
    // A row with a literal writes its variable and its negation; one
    // without writes an empty variable, as a trace written before rows had
    // them holds every row.
    let plain = Row::new(&[("x", 1)], 5, None, "x past 5");
    let written = row(&plain);
    assert_eq!(
        written,
        expected_row(&[("x", 1)], 5, None, "x past 5", &[], "")
    );
    assert_eq!(
        (
            written.enforcement_variable.as_str(),
            written.enforcement_negated
        ),
        ("", false)
    );
    let enforced = row(&plain.with_enforcement("$site.s.a", true));
    assert_eq!(
        (
            enforced.enforcement_variable.as_str(),
            enforced.enforcement_negated
        ),
        ("$site.s.a", true)
    );
    let decoded = trace::Row::decode_from_slice(&enforced.encode_to_vec()).expect("a row decodes");
    assert_eq!(decoded, enforced);
}
