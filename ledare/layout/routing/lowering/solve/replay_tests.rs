// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The replay's refusals of what it can't read, its check of each row's
//! axes and edges, which the metric's row derives from its terms, and the
//! limits at which it builds each metric again.

use super::*;
use buffa::Message;

fn temporary(name: &str) -> PathBuf {
    let root = std::env::var("TEST_TMPDIR").expect("a test's temporary directory");
    let path = Path::new(&root).join(name);
    std::fs::create_dir_all(&path).expect("made");
    path
}

#[test]
fn a_path_that_doesnt_exist_is_refused() {
    let found = temporary("found");
    std::fs::write(
        found.join("0.first.binpb"),
        trace::Trace::default().encode_to_vec(),
    )
    .expect("written");
    let missing = found.join("DOES_NOT_EXIST");
    let given = [found.display().to_string(), missing.display().to_string()];
    assert_eq!(
        selected(&given),
        Err(format!("{}: no such trace or directory", missing.display()))
    );
    assert_eq!(selected(&given[..1]).map(|p| p.len()), Ok(1));
}

#[test]
fn a_selection_without_a_trace_is_refused() {
    let empty = temporary("empty");
    std::fs::write(empty.join("notes.txt"), "not a trace").expect("written");
    let given = [empty.display().to_string()];
    assert_eq!(
        selected(&given),
        Err(format!("no trace in {}", empty.display()))
    );
}

fn model(axes: &[&str], edges: &[&str]) -> trace::Trace {
    let row = trace::Row {
        terms: vec![
            trace::Term {
                variable: "p.x".into(),
                coefficient: 1,
                ..Default::default()
            },
            trace::Term {
                variable: "$top".into(),
                coefficient: -1,
                ..Default::default()
            },
        ],
        lower: 0,
        reason: "p below the top".into(),
        axes: axes.iter().map(|a| a.to_string()).collect(),
        edges: edges.iter().map(|e| e.to_string()).collect(),
        ..Default::default()
    };
    let model = trace::Model {
        variables: vec!["$top".into(), "p.x".into()],
        rows: vec![row],
        grid: 1,
        ..Default::default()
    };
    trace::Trace {
        entry: "first".into(),
        events: vec![trace::Event {
            kind: Some(Kind::Model(Box::new(model))),
            ..Default::default()
        }],
        ..Default::default()
    }
}

#[test]
fn a_rows_axes_and_edges_are_its_terms() {
    let mut tally = Tally::default();
    replay("right", &model(&["x", ""], &["", "top"]), &mut tally);
    assert_eq!(tally.differing, 0);
    for (axes, edges) in [(["y", ""], ["", "top"]), (["x", ""], ["", "bottom"])] {
        let mut tally = Tally::default();
        replay("altered", &model(&axes, &edges), &mut tally);
        assert_eq!((tally.differing, tally.traces_differing), (1, 1));
    }
}

#[test]
fn an_anchored_value_past_64_bits_is_read_in_decimal() {
    // x at least -5: a point within the box has x at 3 or at 0, none at
    // 2^63 - 1, past half the box, nor at 2^64 - 2, past 64 bits, which the
    // trace writes in decimal (`Term.wide`), its coefficient 0; each
    // replayed as the traced answer says.
    let row = |terms: Vec<trace::Term>, lower: i64, upper: Option<i64>, reason: &str| trace::Row {
        terms,
        lower,
        upper,
        reason: reason.into(),
        axes: vec![String::new()],
        edges: vec![String::new()],
        ..Default::default()
    };
    let term = |variable: &str, coefficient: i64, wide: &str| trace::Term {
        variable: variable.into(),
        coefficient,
        wide: wide.into(),
        ..Default::default()
    };
    let model = trace::Model {
        variables: vec!["$zero".into(), "x".into()],
        rows: vec![
            row(vec![term("x", 1, "")], -5, None, "x past -5"),
            row(vec![term("$zero", 1, "")], 0, Some(0), "o"),
        ],
        grid: 1,
        ..Default::default()
    };
    let mut metric = metric_of(&model).expect("valid model");
    for (coefficient, wide, held) in [
        (3, "", true),
        (0, "", true),
        (i64::MAX, "", false),
        (0, "18446744073709551614", false),
    ] {
        let recorded = Kind::Anchored(Box::new(trace::Anchored {
            values: vec![term("x", coefficient, wide)],
            result: Some(anchored::Result::Anchored(held)),
            ..Default::default()
        }));
        assert_eq!(
            replayed(&mut metric, &recorded),
            recorded,
            "{coefficient} {wide}"
        );
    }
}

#[test]
fn a_metric_is_built_again_at_its_traced_limits() {
    // A model event holds its metric's limits, each double as its bits
    // (traces.rs's `model`): the replay builds the metric at them, which
    // its calls' budget and limits follow from, and one of a trace written
    // before a model held them at a build's of then, the only limits there
    // were: 10 units, 100,000 conflicts, 110 units and 1 worker, whatever a
    // build's are now, its narrowings at its work limit; and one whose limits
    // hold no narrowing's limit, written before a model held it, narrows at
    // its own work limit, as it was solved.
    let mut model = trace::Model {
        variables: vec!["a".into()],
        grid: 1,
        ..Default::default()
    };
    assert_eq!(
        metric_of(&model).expect("valid model").limits,
        Limits {
            work: 10.0,
            conflicts: 100_000,
            budget: 110.0,
            workers: 1,
            narrow: 10.0,
        }
    );
    assert_ne!(UNRECORDED_LIMITS, Limits::DEFAULT);
    // So such a metric that carried in 110 units has none left, as when it
    // was traced, though a build's budget now would leave it some; one whose
    // trace names those limits replays the same.
    let mut carried = model.clone();
    carried.work = 110.0_f64.to_bits();
    let a = [("a".to_string(), 1)];
    for limits in [
        buffa::MessageField::none(),
        buffa::MessageField::some(trace::Limits {
            work: 10.0_f64.to_bits(),
            conflicts: 100_000,
            budget: 110.0_f64.to_bits(),
            ..Default::default()
        }),
    ] {
        carried.limits = limits;
        let mut metric = metric_of(&carried).expect("valid model");
        assert!(
            matches!(metric.minimum(&a), Err(Error::OutOfBudget(_))),
            "{:?}",
            carried.limits
        );
    }
    model.limits = buffa::MessageField::some(trace::Limits {
        work: 20.0_f64.to_bits(),
        conflicts: 5_000,
        budget: 30.0_f64.to_bits(),
        ..Default::default()
    });
    assert_eq!(
        metric_of(&model).expect("valid model").limits,
        Limits {
            work: 20.0,
            conflicts: 5_000,
            budget: 30.0,
            workers: 1,
            narrow: 20.0,
        }
    );
    model.limits = buffa::MessageField::some(trace::Limits {
        work: 20.0_f64.to_bits(),
        conflicts: 5_000,
        budget: 30.0_f64.to_bits(),
        workers: 4,
        ..Default::default()
    });
    assert_eq!(
        metric_of(&model).expect("valid model").limits,
        Limits {
            work: 20.0,
            conflicts: 5_000,
            budget: 30.0,
            workers: 4,
            narrow: 20.0,
        }
    );
    // A legacy trace of a tool's raised limits narrowed at its 40 units, past
    // a build's narrowing's 10; one that records the narrowing's limit
    // narrows at it.
    for (narrow, held) in [(0, 40.0), (10.0_f64.to_bits(), 10.0)] {
        model.limits = buffa::MessageField::some(trace::Limits {
            work: 40.0_f64.to_bits(),
            conflicts: 100_000,
            budget: 440.0_f64.to_bits(),
            narrow,
            ..Default::default()
        });
        let built = metric_of(&model).expect("valid model");
        assert_eq!(built.limits.narrow, held);
        assert_eq!(built.limits.narrowing().work, held);
    }
    model.limits = buffa::MessageField::some(trace::Limits {
        work: 20.0_f64.to_bits(),
        conflicts: 5_000,
        budget: 30.0_f64.to_bits(),
        workers: -1,
        ..Default::default()
    });
    assert!(metric_of(&model).is_err());
}

#[test]
fn parallel_trace_replay_accepts_alternate_optimal_witnesses_and_checks_proven_results() {
    // Build a model with workers=2, two symmetric optima for x + y = 14
    // (b0=0,b1=1,x=10,y=4 vs b0=1,b1=0,x=4,y=10; ties=["$choice.b0",
    // "$choice.b1", "x", "y"] uniquely select the first), and an untied
    // variable `z` (0 <= z <= 10, rest=false), mirroring the single-cut pass's
    // first solve (assembly.rs). Two parallel runs must agree on the proven
    // optimum and all tied variables, but may choose different feasible values
    // for untied `z` (changing both `native.point` and `z` in `Kind::Solve`).
    let model = trace::Model {
        variables: vec![
            "$choice.b0".into(),
            "$choice.b1".into(),
            "x".into(),
            "y".into(),
            "z".into(),
        ],
        rows: vec![
            trace::Row {
                terms: term_messages(&[("$choice.b0".into(), 1), ("$choice.b1".into(), 1)]),
                lower: 1,
                upper: Some(1),
                reason: "b0 + b1 == 1".into(),
                axes: vec![String::new(), String::new()],
                edges: vec![String::new(), String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("x".into(), 1), ("$choice.b0".into(), 6)]),
                lower: 10,
                upper: None,
                reason: "x + 6 b0 >= 10".into(),
                axes: vec![String::new(), String::new()],
                edges: vec![String::new(), String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("y".into(), 1), ("$choice.b1".into(), 6)]),
                lower: 10,
                upper: None,
                reason: "y + 6 b1 >= 10".into(),
                axes: vec![String::new(), String::new()],
                edges: vec![String::new(), String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("z".into(), 1)]),
                lower: 0,
                upper: Some(10),
                reason: "0 <= z <= 10".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                ..Default::default()
            },
        ],
        grid: 1,
        choices: vec!["$choice.b0".into(), "$choice.b1".into()],
        limits: buffa::MessageField::some(trace::Limits {
            work: 10.0_f64.to_bits(),
            conflicts: 100_000,
            budget: 110.0_f64.to_bits(),
            workers: 2,
            ..Default::default()
        }),
        ..Default::default()
    };
    let obj = [("x".into(), 1), ("y".into(), 1)];
    let ties = [
        "$choice.b0".into(),
        "$choice.b1".into(),
        "x".into(),
        "y".into(),
    ];
    let mut live = metric_of(&model).expect("valid model");
    let values = live
        .solve(&obj, None, &ties, false, false, &[], None)
        .expect("solves");
    let live_z = values.iter().find(|(n, _)| n == "z").expect("z present").1;
    let alt_z = if live_z == 7 { 3 } else { 7 };

    let set_vals = |base: &[(String, i64)], edits: &[(&str, i64)]| -> Vec<(String, i64)> {
        let mut out = base.to_vec();
        for (name, val) in &mut out {
            if let Some((_, next)) = edits.iter().find(|(k, _)| k == name) {
                *val = *next;
            }
        }
        out
    };

    let alt_values = set_vals(&values, &[("z", alt_z)]);
    let mut recorded_native = native_message(0, &live.solver.calls[0]);
    recorded_native.work = 999.0_f64.to_bits();
    recorded_native.conflicts = 42_424;
    recorded_native.solves = 99;
    recorded_native.budget = 12.5_f64.to_bits();
    recorded_native.point = vec![0xaa; 32];

    let trace_of = |native: trace::Native, solve_event: trace::Solve| trace::Trace {
        entry: "first".into(),
        events: vec![
            trace::Event {
                kind: Some(Kind::Model(Box::new(model.clone()))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Native(Box::new(native))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Solve(Box::new(solve_event))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };

    let solve_of = |vals: &[(String, i64)], rest: bool| trace::Solve {
        metric: 0,
        objective: term_messages(&obj),
        ties: ties.to_vec(),
        rest,
        result: Some(solve::Result::Values(Box::new(trace::Terms {
            terms: term_messages(vals),
            ..Default::default()
        }))),
        ..Default::default()
    };

    // 1. Alternate feasible optimal witness on untied `z` (with different
    //    point hash and search counters) must be accepted.
    let mut tally = Tally::default();
    replay(
        "parallel_alt_witness",
        &trace_of(recorded_native.clone(), solve_of(&alt_values, false)),
        &mut tally,
    );
    assert_eq!(tally.differing, 0);

    // 2. An infeasible value for untied `z` (z = 11 > 10) must be rejected.
    let infeasible_values = set_vals(&alt_values, &[("z", 11)]);
    let mut tally = Tally::default();
    replay(
        "parallel_infeasible_witness",
        &trace_of(recorded_native.clone(), solve_of(&infeasible_values, false)),
        &mut tally,
    );
    assert!(tally.differing > 0);

    // 3. Another feasible witness attaining the same optimum (x + y = 14) but
    //    violating the tie-break order (b0=1, b1=0, x=4, y=10) must be
    //    rejected.
    let wrong_tie_same_opt = set_vals(
        &values,
        &[("$choice.b0", 1), ("$choice.b1", 0), ("x", 4), ("y", 10)],
    );
    let mut tally = Tally::default();
    replay(
        "parallel_wrong_tie_same_opt",
        &trace_of(
            recorded_native.clone(),
            solve_of(&wrong_tie_same_opt, false),
        ),
        &mut tally,
    );
    assert!(tally.differing > 0);

    // 4. A feasible suboptimal witness (x=11, y=4 -> 15 != 14) must be
    //    rejected.
    let suboptimal = set_vals(&values, &[("x", 11)]);
    let mut tally = Tally::default();
    replay(
        "parallel_suboptimal",
        &trace_of(recorded_native.clone(), solve_of(&suboptimal, false)),
        &mut tally,
    );
    assert!(tally.differing > 0);

    // 5. Perturbing the proven optima on the native call must be rejected.
    let mut wrong_native = recorded_native;
    wrong_native.optima = vec![9999];
    let mut tally = Tally::default();
    replay(
        "parallel_wrong_optima",
        &trace_of(wrong_native, solve_of(&values, false)),
        &mut tally,
    );
    assert!(tally.differing > 0);

    // 6. When `rest = true`, `z` IS tied (minimum 0), so an alternate `z`
    //    must be rejected.
    let mut live_rest = metric_of(&model).expect("valid model");
    let rest_values = live_rest
        .solve(&obj, None, &ties, true, false, &[], None)
        .expect("solves");
    let rest_native = native_message(0, &live_rest.solver.calls[0]);
    let wrong_rest = set_vals(&rest_values, &[("z", 7)]);
    let mut tally = Tally::default();
    replay(
        "parallel_wrong_rest_tie",
        &trace_of(rest_native, solve_of(&wrong_rest, true)),
        &mut tally,
    );
    assert!(tally.differing > 0);

    // 7. An untied objective variable past half the solver box (which the
    //    native solver would classify as UNANCHORED) must be rejected even
    //    when rows hold and the objective sum matches. With `x >= 0`, `-y >= 0`,
    //    `x + y >= 0` and no binaries, CP-SAT deterministically solves to
    //    (0, 0) while `limits.workers = 2` exercises the parallel replay path
    //    and both (10, -10) and (BOX, -BOX) are feasible optimal witnesses.
    let unanchored_model = trace::Model {
        variables: vec!["x".into(), "y".into()],
        rows: vec![
            trace::Row {
                terms: term_messages(&[("x".into(), 1)]),
                lower: 0,
                upper: None,
                reason: "x >= 0".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("y".into(), -1)]),
                lower: 0,
                upper: None,
                reason: "y <= 0".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("x".into(), 1), ("y".into(), 1)]),
                lower: 0,
                upper: None,
                reason: "x + y >= 0".into(),
                axes: vec![String::new(), String::new()],
                edges: vec![String::new(), String::new()],
                ..Default::default()
            },
        ],
        grid: 1,
        limits: buffa::MessageField::some(trace::Limits {
            work: 10.0_f64.to_bits(),
            conflicts: 100_000,
            budget: 110.0_f64.to_bits(),
            workers: 2,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut live_u = metric_of(&unanchored_model).expect("valid model");
    let u_values = live_u
        .solve(
            &[("x".into(), 1), ("y".into(), 1)],
            None,
            &[],
            false,
            false,
            &[],
            None,
        )
        .expect("solves");
    let u_native = native_message(0, &live_u.solver.calls[0]);
    let u_trace = |vals: Vec<(String, i64)>| trace::Trace {
        entry: "first".into(),
        events: vec![
            trace::Event {
                kind: Some(Kind::Model(Box::new(unanchored_model.clone()))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Native(Box::new(u_native.clone()))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Solve(Box::new(trace::Solve {
                    metric: 0,
                    objective: term_messages(&[("x".into(), 1), ("y".into(), 1)]),
                    rest: false,
                    result: Some(solve::Result::Values(Box::new(trace::Terms {
                        terms: term_messages(&vals),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    // An anchored alternate optimal witness (10, -10) is accepted...
    let anchored_alt = set_vals(&u_values, &[("x", 10), ("y", -10)]);
    let mut tally = Tally::default();
    replay(
        "parallel_anchored_obj_alt",
        &u_trace(anchored_alt),
        &mut tally,
    );
    assert_eq!(tally.differing, 0);
    // ...while (BOX, -BOX), which crosses half the box, must be rejected.
    let unanchored_alt = set_vals(&u_values, &[("x", cpsat::BOX), ("y", -cpsat::BOX)]);
    let mut tally = Tally::default();
    replay(
        "parallel_unanchored_obj_alt",
        &u_trace(unanchored_alt),
        &mut tally,
    );
    assert!(tally.differing > 0);
}

#[test]
fn a_rows_enforcement_literal_reads_back_as_written() {
    // Each row, with a literal, negated or not, or without one, reads back
    // from its message as it was.
    let plain = Row::new(&[("x", 1)], 5, None, "x past 5");
    for row in [
        plain.clone(),
        plain.clone().with_enforcement("$site.s.a", false),
        plain.with_enforcement("$site.s.a", true),
    ] {
        assert_eq!(row_of(&row_message(&row)), row);
    }
}

#[test]
fn a_witness_that_breaks_only_rows_that_it_doesnt_enforce_is_feasible() {
    // a => x >= 5 over a binary and x: x at 0 meets it where a is 0, and
    // breaks it where a is 1.
    let metric: Metric = IntegerMetric::new(
        &["$site.s.a".to_string(), "x".to_string()],
        vec![Row::new(&[("x", 1)], 5, None, "a's x").with_enforcement("$site.s.a", false)],
        1,
        BTreeSet::new(),
        Vec::new(),
        Traced::default(),
    );
    let at = |a: i64| HashMap::from([("$site.s.a", a), ("x", 0)]);
    assert!(feasible(&metric, &at(0)));
    assert!(!feasible(&metric, &at(1)));
}

#[test]
fn an_enforced_solve_replays_with_matching_model_and_native_hash() {
    // End-to-end replay of a traced enforced solve: one-hot ($site.s.a +
    // $site.s.b = 1) with enforced lower bounds x >= 10 (under a) and x >= 4
    // (under b), minimizing x. Replay reconstructs the model, checks native
    // input hashes, and confirms the replayed solution matches.
    let model = trace::Model {
        variables: vec!["$site.s.a".into(), "$site.s.b".into(), "x".into()],
        rows: vec![
            trace::Row {
                terms: term_messages(&[("$site.s.a".into(), 1), ("$site.s.b".into(), 1)]),
                lower: 1,
                upper: Some(1),
                reason: "one alternative".into(),
                axes: vec![String::new(), String::new()],
                edges: vec![String::new(), String::new()],
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("x".into(), 1)]),
                lower: 10,
                upper: None,
                reason: "a's x".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                enforcement_variable: "$site.s.a".into(),
                enforcement_negated: false,
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("x".into(), 1)]),
                lower: 4,
                upper: None,
                reason: "b's x".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                enforcement_variable: "$site.s.b".into(),
                enforcement_negated: false,
                ..Default::default()
            },
            trace::Row {
                terms: term_messages(&[("x".into(), 1)]),
                lower: 0,
                upper: None,
                reason: "x >= 0".into(),
                axes: vec![String::new()],
                edges: vec![String::new()],
                ..Default::default()
            },
        ],
        grid: 5,
        limits: buffa::MessageField::some(trace::Limits {
            work: 10.0_f64.to_bits(),
            conflicts: 100_000,
            budget: 110.0_f64.to_bits(),
            workers: 1,
            ..Default::default()
        }),
        ..Default::default()
    };
    let mut live = metric_of(&model).expect("valid enforced model");
    let values = live
        .solve(&[("x".into(), 1)], None, &[], false, false, &[], None)
        .expect("solves");
    assert_eq!(
        values,
        vec![
            ("$site.s.a".into(), 0),
            ("$site.s.b".into(), 1),
            ("x".into(), 4)
        ]
    );
    let native = native_message(0, &live.solver.calls[0]);
    let traced = trace::Trace {
        entry: "first".into(),
        events: vec![
            trace::Event {
                kind: Some(Kind::Model(Box::new(model))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Native(Box::new(native))),
                ..Default::default()
            },
            trace::Event {
                kind: Some(Kind::Solve(Box::new(trace::Solve {
                    metric: 0,
                    objective: term_messages(&[("x".into(), 1)]),
                    rest: false,
                    result: Some(solve::Result::Values(Box::new(trace::Terms {
                        terms: term_messages(&values),
                        ..Default::default()
                    }))),
                    ..Default::default()
                }))),
                ..Default::default()
            },
        ],
        ..Default::default()
    };
    let mut tally = Tally::default();
    replay("enforced_solve_round_trip", &traced, &mut tally);
    assert_eq!(tally.differing, 0);
}
