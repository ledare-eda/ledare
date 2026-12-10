// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metric's calls: cases of `IntegerMetric` itself, those of the
//! solver's verdicts and faults answered by a solver of the test's own
//! (`Answering`); its limits, which it takes from its solver, hands each
//! call of it and names where a solve meets one, past a build's with a
//! solve whose work the test bounds (`Needing`), with what each kind of
//! its calls spent, each kind's work set by the test's solver; conflicts of
//! a metric's own rows; and metric_cases.txtpb's rows that versions of
//! HiGHS got wrong.

use super::*;

use buffa::Message;
use metric_cases_rust_proto::ledare::routing::{MetricCase, MetricCases};

fn names(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

/// Values as `anchored` takes them, exact.
fn wide(terms: &[(&str, i64)]) -> Vec<(String, i128)> {
    terms
        .iter()
        .map(|&(n, k)| (n.to_string(), i128::from(k)))
        .collect()
}

fn terms(terms: &[(&str, i64)]) -> Vec<(String, i64)> {
    terms.iter().map(|&(n, k)| (n.to_string(), k)).collect()
}

fn metric(variables: &[&str], rows: Vec<Row>) -> IntegerMetric {
    IntegerMetric::new(
        &names(variables),
        rows,
        1,
        BTreeSet::new(),
        Vec::new(),
        Native,
    )
}

/// A solve of `objective` alone: no extent, ties, levels or preference,
/// the rest of the variables tied by name, and a conflict where the rows
/// can't hold.
fn solved(
    metric: &mut IntegerMetric<impl Solver>,
    objective: &[(&str, i64)],
) -> Result<Vec<(String, i64)>, Error> {
    metric.solve(&terms(objective), None, &[], true, true, &[], None)
}

/// A solver that answers each call as given, in the native solver's place,
/// and calls the native solver for the rest; and the limits that each call
/// was given, in turn.
#[derive(Default)]
struct Answering {
    minimize: Option<Result<cpsat::Solution, cpsat::Fault>>,
    solve: Option<Result<cpsat::Solved, cpsat::Fault>>,
    narrow: Option<Result<cpsat::Conflict, cpsat::Fault>>,
    given: Vec<cpsat::SolveLimits>,
}

impl Solver for Answering {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        self.given.push(limits);
        match &self.minimize {
            Some(answer) => answer.clone(),
            None => cpsat::minimize(rows, objective, hint, budget, limits),
        }
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        self.given.push(limits);
        match &self.solve {
            Some(answer) => answer.clone(),
            None => cpsat::solve(rows, levels, budget, limits),
        }
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        self.given.push(limits);
        match &self.narrow {
            Some(answer) => answer.clone(),
            None => cpsat::narrow(rows, budget, limits),
        }
    }
}

/// The native solver, but that each solve takes `needs` units, a solve
/// whose work the test bounds, without one that runs that long: a limit
/// below it stops the solve, as the native solver stops one whose search
/// takes that much, the budget's where the budget left bounds it below the
/// work limit (`Stopped` in cpsat.cc). The metrics that it serves are held
/// to `limits`.
#[derive(Clone, Copy)]
struct Needing {
    needs: f64,
    limits: Limits,
}

impl Needing {
    /// How a solve given `budget` and `limits` ends where the native solver
    /// found `outcome`, and the work that it took: stopped where they bound
    /// it below `needs`, by the budget where the budget left is the lesser.
    fn ended(
        &self,
        outcome: cpsat::Outcome,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> (cpsat::Outcome, f64) {
        let limit = limits.work.min(budget);
        if limit >= self.needs {
            (outcome, self.needs)
        } else if limit < limits.work {
            (cpsat::Outcome::Budget, limit)
        } else {
            (cpsat::Outcome::WorkLimit, limit)
        }
    }
}

impl Solver for Needing {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        let mut found = cpsat::minimize(rows, objective, hint, budget, limits)?;
        (found.outcome, found.work) = self.ended(found.outcome, budget, limits);
        Ok(found)
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        let mut found = cpsat::solve(rows, levels, budget, limits)?;
        (found.outcome, found.work) = self.ended(found.outcome, budget, limits);
        Ok(found)
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget, limits)
    }

    fn limits(&self) -> Limits {
        self.limits
    }
}

fn answered(variables: &[&str], rows: Vec<Row>, solver: Answering) -> IntegerMetric<Answering> {
    IntegerMetric::new(
        &names(variables),
        rows,
        1,
        BTreeSet::new(),
        Vec::new(),
        solver,
    )
}

fn stopped(outcome: cpsat::Outcome, level: i32) -> cpsat::Solved {
    cpsat::Solved {
        outcome,
        level,
        optima: Vec::new(),
        point: Vec::new(),
        work: 0.0,
        conflicts: 0,
        solves: 2,
    }
}

fn message(found: Result<impl std::fmt::Debug, Error>) -> String {
    found.expect_err("a failure").message().expect("a message")
}

/// What a failure at a limit holds, which `found` must be: of the variant
/// of its limit, OutOfBudget where it is the budget, else WorkLimit; and
/// with no message, as failures.py renders its words from the record.
fn limited(found: Result<impl std::fmt::Debug, Error>) -> Limited {
    let error = found.expect_err("a failure at a limit");
    assert_eq!(error.message(), None, "{error:?}");
    match error {
        Error::OutOfBudget(limited) if limited.out_of_budget() => *limited,
        Error::WorkLimit(limited) if !limited.out_of_budget() => *limited,
        other => panic!("a failure at a limit, of its limit's variant: {other:?}"),
    }
}

/// `calls` calls of `call`'s kind that took `units` in all.
fn spent(call: work::Call, calls: i64, units: f64) -> Spent {
    Spent { call, calls, units }
}

#[test]
fn a_query_that_nothing_else_bounds_has_the_boxs_minimum() {
    let mut m = metric(&["a", "b"], vec![Row::new(&[("a", -1)], 0, None, "a <= 0")]);
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(-cpsat::BOX));
    assert_eq!(
        m.minimum(&terms(&[("a", 1), ("b", -1)])),
        Ok(-2 * cpsat::BOX)
    );
    assert_eq!(m.minimum(&terms(&[("a", -1)])), Ok(0));
    // The cache answers again without a solve.
    assert_eq!(m.solves, 3);
    assert_eq!(
        m.minimum(&terms(&[("b", -1), ("a", 1)])),
        Ok(-2 * cpsat::BOX)
    );
    assert_eq!(m.solves, 3);
}

#[test]
fn an_objectives_term_of_no_variable_is_a_fault_naming_it() {
    // The metric of a and b, a <= 0, and a term of c, which none of its rows
    // names, so that it has no column: a minimum of a + 2c and a solve of c
    // each fail with the lowering's own fault, naming c, a failure of the
    // result rather than a crash, before any solver is called. A term of c
    // of 0 is left out, so a + 0c is a's minimum, the box's.
    let mut m = metric(&["a", "b"], vec![Row::new(&[("a", -1)], 0, None, "a <= 0")]);
    let fault = Error::Fault(
        "an objective's term of c, which no row of the metric's names: a fault of the \
         lowering's own"
            .into(),
    );
    assert_eq!(m.minimum(&terms(&[("a", 1), ("c", 2)])), Err(fault.clone()));
    assert_eq!(solved(&mut m, &[("c", 1)]).err(), Some(fault));
    assert_eq!(m.solves, 0);
    assert_eq!(m.minimum(&terms(&[("a", 1), ("c", 0)])), Ok(-cpsat::BOX));
}

#[test]
fn an_unanchored_error_names_each_variable_sorted() {
    let error = Error::Unanchored(names(&["$centre.pair.x", "end.C27.load+2.x", "y"]));
    assert_eq!(
        error.message().expect("a message"),
        "no lower anchor for ['$centre.pair.x', 'end.C27.load+2.x', 'y']; add a spatial \
         relation to a terminal or placed object"
    );
}

#[test]
fn a_query_bound_by_the_box_through_another_column() {
    // x=t+50000, y=75000t. In the full box, t>=ceil(-BOX/75000)
    // =-28633, hence min(x)=21367 at (t,x,y)=(-28633,21367,-2147475000).
    // This minimum bounds drawings even though the auxiliary y sets it.
    let rows = vec![
        Row::new(&[("x", 1), ("t", -1)], 50000, Some(50000), "x past t"),
        Row::new(&[("y", 1), ("t", -75000)], 0, Some(0), "y with t"),
    ];
    let mut m = metric(&["t", "x", "y"], rows);
    let t = -(cpsat::BOX / 75000);
    let x = t + 50000;
    assert_eq!(x, 21367);
    assert!(75000 * t >= -cpsat::BOX);
    assert!(75000 * (t - 1) < -cpsat::BOX);
    assert_eq!(m.minimum(&terms(&[("x", 1)])), Ok(x));
    assert_eq!(
        solved(&mut m, &[("x", 1)]),
        Err(Error::Unanchored(names(&["y"])))
    );
    let values = m
        .solve(
            &terms(&[("x", 1)]),
            None,
            &names(&["x"]),
            false,
            true,
            &[],
            None,
        )
        .expect("solved");
    assert!(values.contains(&("x".to_string(), 21367)));
    // Fixing x=21367 forces the above y outside the half-box. In
    // contrast, x=50000 has the witness (t,x,y)=(0,50000,0).
    assert_eq!(m.anchored(&wide(&[("x", 21367)])), Ok(false));
    assert_eq!(m.anchored(&wide(&[("x", 50000)])), Ok(true));
    // Include the adjacent integer thresholds for a half-box witness:
    // t=-floor((BOX/2)/75000) is legal, one lower forces |y|>BOX/2.
    let half_t = -(cpsat::BOX / 2 / 75000);
    assert_eq!(m.anchored(&wide(&[("x", half_t + 50000)])), Ok(true));
    assert_eq!(m.anchored(&wide(&[("x", half_t - 1 + 50000)])), Ok(false));
    // A requested coordinate beyond the half-box is itself refused.
    assert_eq!(m.anchored(&wide(&[("x", cpsat::BOX / 2 + 1)])), Ok(false));
    let mut x = metric(
        &["x"],
        vec![Row::new(&[("x", 1)], -20000, Some(-20000), "x")],
    );
    // The coordinate is only -20000, so the query's weighted value may
    // lie below the half-box: -20000*75000=-1500000000 is still exact.
    assert_eq!(x.minimum(&terms(&[("x", 75000)])), Ok(-1_500_000_000));
}

#[test]
fn an_infeasible_query_is_a_constraint_error() {
    let rows = vec![
        Row::new(&[("a", 1)], 0, None, "a at least zero"),
        Row::new(&[("a", -1)], 1, None, "a at most minus one"),
    ];
    let found = metric(&["a"], rows).minimum(&terms(&[("a", 1)]));
    assert_eq!(found, Err(Error::held(Held::Unheld, "")));
    assert_eq!(message(found), "the metric solve's rows can't all hold");
}

#[test]
fn the_budget_stops_before_a_solve() {
    // A minimum that the native solver answers, its work the metric's, and
    // then the budget's whole 110 units taken: the next minimum and solve
    // are refused before they call the solver, out of the budget at its
    // value, 110, each naming what the calls spent, the one minimum's
    // work, which a refused call adds nothing to, as it calls nothing.
    let mut m = metric(&["a"], vec![Row::new(&[("a", 1)], 0, None, "anchor")]);
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(0));
    let first = m.work;
    assert!(first > 0.0);
    m.work = BUDGET;
    let budget = Limited {
        what: String::new(),
        limit: Limit::Budget(BUDGET),
        spent: vec![spent(work::Call::Minimum, 1, first)],
    };
    assert_eq!(limited(m.minimum(&terms(&[("a", 2)]))), budget);
    assert_eq!(limited(solved(&mut m, &[("a", 1)])), budget);
    assert_eq!(m.solves, 1);
}

#[test]
fn a_solve_that_reaches_its_work_limit_proves_nothing() {
    // A minimum of a, answered as 0 in 1.5 units, then a solve of b that
    // the solver stops at its second level, the tie-break for a, after 50
    // units and fewer conflicts than the limit: the solve met its work
    // limit, 50, a build's, not its conflict limit, and the failure names
    // what the metric's calls spent, the stopped solve's 50 among them,
    // the solve before the minimum, in the kinds' order, though the
    // minimum came first. A record of the calls before the stopped one
    // would hold no solve.
    let mut stop = stopped(cpsat::Outcome::WorkLimit, 1);
    stop.work = 50.0;
    let solver = Answering {
        minimize: Some(Ok(cpsat::Solution {
            outcome: cpsat::Outcome::Optimal,
            objective: 0,
            point: vec![0, 0],
            work: 1.5,
            conflicts: 0,
        })),
        solve: Some(Ok(stop)),
        ..Answering::default()
    };
    let mut m = answered(
        &["a", "b"],
        vec![Row::new(&[("a", 1)], 0, None, "a >= 0")],
        solver,
    );
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(0));
    assert_eq!(
        limited(solved(&mut m, &[("b", 1)])),
        Limited {
            what: "the tie-break for a".into(),
            limit: Limit::Work(50.0),
            spent: vec![
                spent(work::Call::Solve, 1, 50.0),
                spent(work::Call::Minimum, 1, 1.5),
            ],
        }
    );
    assert_eq!((m.work, m.solves), (51.5, 3));
}

#[test]
fn a_metric_is_held_to_its_solvers_limits() {
    // a past 3, whose least, 3, a solve that takes 60 units finds
    // (`Needing`): past a build's work limit of 50, which stops it, the
    // failure naming 50, and within a raised one of 100, which a metric
    // that held itself to a build's limits, or to the least of its
    // solver's and a build's, would stop all the same. Each metric takes
    // its solver's limits as it is built.
    let rows = vec![Row::new(&[("a", 1)], 3, None, "a past 3")];
    let at = |limits: Limits| {
        let solver = Needing {
            needs: 60.0,
            limits,
        };
        IntegerMetric::new(
            &names(&["a"]),
            rows.clone(),
            1,
            BTreeSet::new(),
            Vec::new(),
            solver,
        )
    };
    let mut m = at(Limits::DEFAULT);
    assert_eq!(m.limits, Limits::DEFAULT);
    assert_eq!(
        limited(m.minimum(&terms(&[("a", 1)]))),
        Limited {
            what: "the minimum of a".into(),
            limit: Limit::Work(50.0),
            spent: vec![spent(work::Call::Minimum, 1, 50.0)],
        }
    );
    let raised = Limits {
        work: 100.0,
        ..Limits::DEFAULT
    };
    let mut m = at(raised);
    assert_eq!(m.limits, raised);
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(3));
    assert_eq!(solved(&mut m, &[("a", 1)]), Ok(terms(&[("a", 3)])));
    assert_eq!(m.work, 120.0);
}

#[test]
fn a_raised_budget_lets_a_metric_solve_past_a_builds() {
    // A metric that carries in a build's whole budget, 200 units, as
    // `Constraints::settle` carries a metric's work on to the next one: at
    // a build's budget none is left for a's least, a past 3, and at a
    // raised one of 400, 200 is, a solve's work limit of 50 and more. Run
    // out there too, its failure names 400, the budget that it met, not a
    // build's.
    let rows = vec![Row::new(&[("a", 1)], 3, None, "a past 3")];
    let mut m = metric(&["a"], rows.clone());
    m.work = BUDGET;
    assert_eq!(
        limited(m.minimum(&terms(&[("a", 1)]))).limit,
        Limit::Budget(200.0)
    );
    let mut m = metric(&["a"], rows);
    m.limits = Limits {
        budget: 400.0,
        ..Limits::DEFAULT
    };
    m.work = BUDGET;
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(3));
    m.work = 400.0;
    assert_eq!(
        limited(m.minimum(&terms(&[("a", 2)]))).limit,
        Limit::Budget(400.0)
    );
}

#[test]
fn each_call_hands_its_solver_the_metrics_limits_and_names_the_one_met() {
    // At limits of 20 units a level, 5,000 conflicts a search and a budget of 30,
    // none a build's, each call of the solver is given 20 and 5,000; each
    // stop reason comes directly from cpsat::Outcome (`WorkLimit`,
    // `ConflictLimit`, `Budget`) rather than comparing the raw cumulative
    // conflict counter against the cap, so `WorkLimit` and `Budget` still
    // name work/budget even if cumulative conflicts exceed 5,000, and
    // `ConflictLimit` names conflicts even if worker 0 reports fewer than
    // 5,000. Each call names what it solved, a minimum, a point within half
    // the box and a solve's tie-break, but where the budget ran out, which
    // no one solve meets alone; and what the calls spent so far, each
    // stopped call's own 1 unit among them (the solve's none), so that the
    // point's names a minimum before it.
    let limits = Limits {
        work: 20.0,
        conflicts: 5_000,
        budget: 30.0,
        workers: 4,
        ..Limits::DEFAULT
    };
    let rows = vec![Row::new(&[("a", 1)], 0, Some(0), "a at 0")];
    for (outcome, taken, limit) in [
        (cpsat::Outcome::WorkLimit, 9_999, Limit::Work(20.0)),
        (cpsat::Outcome::ConflictLimit, 2, Limit::Conflicts(5_000)),
        (cpsat::Outcome::Budget, 9_999, Limit::Budget(30.0)),
    ] {
        let what = |what: &str| {
            if matches!(limit, Limit::Budget(_)) {
                String::new()
            } else {
                what.to_string()
            }
        };
        let solution = cpsat::Solution {
            outcome,
            objective: 0,
            point: Vec::new(),
            work: 1.0,
            conflicts: taken,
        };
        let mut m = answered(
            &["a"],
            rows.clone(),
            Answering {
                minimize: Some(Ok(solution)),
                ..Answering::default()
            },
        );
        m.limits = limits;
        assert_eq!(
            limited(m.minimum(&terms(&[("a", 1)]))),
            Limited {
                what: what("the minimum of a"),
                limit,
                spent: vec![spent(work::Call::Minimum, 1, 1.0)],
            }
        );
        assert_eq!(
            limited(m.anchored(&wide(&[("a", 0)]))),
            Limited {
                what: what("a point within half the box at ['a']"),
                limit,
                spent: vec![
                    spent(work::Call::Minimum, 1, 1.0),
                    spent(work::Call::Anchored, 1, 1.0),
                ],
            }
        );
        assert_eq!(m.solver.given, [limits.solve(), limits.solve()]);
        let mut stop = stopped(outcome, 1);
        stop.conflicts = taken;
        let mut m = answered(
            &["a", "b"],
            rows.clone(),
            Answering {
                solve: Some(Ok(stop)),
                ..Answering::default()
            },
        );
        m.limits = limits;
        assert_eq!(
            limited(solved(&mut m, &[("b", 1)])),
            Limited {
                what: what("the tie-break for a"),
                limit,
                spent: vec![spent(work::Call::Solve, 1, 0.0)],
            }
        );
        assert_eq!(m.solver.given, [limits.solve()]);
    }
}

#[test]
fn a_conflicts_narrowing_keeps_its_own_work_limit() {
    // A solve that the solver calls infeasible, and the narrowing of its
    // rows: the solve is given the metric's work limit, and the narrowing
    // the least of it and the narrowing's own (`Limits::narrow`), 10 at a
    // build's 50, a tool's 0.5 where that is less, and a legacy trace's 40
    // where it narrowed at its work limit; its conflicts and workers the
    // solve's.
    let rows = vec![Row::new(&[("a", 1)], 0, Some(0), "a at 0")];
    for (limits, narrowed) in [
        (Limits::DEFAULT, 10.0),
        (
            Limits {
                work: 0.5,
                ..Limits::DEFAULT
            },
            0.5,
        ),
        (
            Limits {
                work: 40.0,
                narrow: 40.0,
                ..Limits::DEFAULT
            },
            40.0,
        ),
    ] {
        let mut m = answered(
            &["a", "b"],
            rows.clone(),
            Answering {
                solve: Some(Ok(stopped(cpsat::Outcome::Infeasible, 0))),
                narrow: Some(Ok(cpsat::Conflict {
                    outcome: cpsat::Outcome::WorkLimit,
                    rows: vec![0],
                    kept: Vec::new(),
                    needed: Vec::new(),
                    work: 0.0,
                    conflicts: 0,
                    solves: 1,
                })),
                ..Answering::default()
            },
        );
        m.limits = limits;
        let conflict = conflict_of(solved(&mut m, &[("b", 1)]));
        assert_eq!(conflict.stopped, "the solver stopped at its work limit");
        assert_eq!(
            m.solver.given,
            [
                limits.solve(),
                cpsat::SolveLimits {
                    work: narrowed,
                    ..limits.solve()
                },
            ],
            "{limits:?}"
        );
    }
    assert_eq!(NARROW_WORK_LIMIT, 10.0);
}

#[test]
fn a_solve_stopped_by_a_limit_of_its_own_names_the_one_that_it_met() {
    // The second case's minimum, from no point, takes 6,240 conflicts in
    // 3.1 units (decisions/routing.md, "Budget the metric solve's
    // work in CP-SAT's deterministic time and its conflicts, ..."), which
    // the native solver finds within a build's limits
    // (`rows_that_highs_1_8_called_infeasible_are_solved`). Held to 1 unit
    // a solve, it stops short of its optimum by its work, at fewer
    // conflicts than a build's 100,000; held to 1,000 conflicts, by them,
    // at less work than a build's 50 units. Each failure names the limit
    // that it met at its value.
    let given = &cases().cases[1];
    for (limits, met) in [
        (
            Limits {
                work: 1.0,
                ..Limits::DEFAULT
            },
            Limit::Work(1.0),
        ),
        (
            Limits {
                conflicts: 1_000,
                ..Limits::DEFAULT
            },
            Limit::Conflicts(1_000),
        ),
    ] {
        let (mut m, objective, _) = case(given);
        m.limits = limits;
        let found = limited(m.minimum(&[(objective.clone(), 1)]));
        assert_eq!(
            (found.what, found.limit),
            (format!("the minimum of {objective}"), met)
        );
    }
}

#[test]
fn a_later_solve_called_infeasible_is_the_solvers_fault() {
    let rows = vec![
        Row::new(&[("a", 1)], 0, None, "a at least zero"),
        Row::new(&[("b", 1), ("a", -1)], 0, None, "b at least a"),
    ];
    for (extent, what) in [
        (None, "the tie-break for a"),
        (Some(terms(&[("b", 1)])), "the cell's extent"),
    ] {
        let solver = Answering {
            solve: Some(Ok(stopped(cpsat::Outcome::Infeasible, 1))),
            ..Answering::default()
        };
        let mut m = answered(&["a", "b"], rows.clone(), solver);
        let found = m.solve(
            &terms(&[("b", 1)]),
            extent.as_deref(),
            &[],
            true,
            true,
            &[],
            None,
        );
        assert!(matches!(found, Err(Error::Fault(_))));
        assert_eq!(
            message(found),
            format!(
                "the metric solver called {what} infeasible, though the point before it met \
                 every row: a fault of the solver, not contradictory geometry"
            )
        );
    }
}

#[test]
fn a_result_that_breaks_a_row_is_refused() {
    let rows = vec![
        Row::new(&[("a", 1)], 0, None, "a at least zero"),
        Row::new(&[("a", 1), ("b", -1)], 0, Some(2), "b within two of a"),
    ];
    for (point, reason) in [([-1, -1], "a at least zero"), ([5, 1], "b within two of a")] {
        let solver = Answering {
            minimize: Some(Ok(cpsat::Solution {
                outcome: cpsat::Outcome::Optimal,
                objective: point[0],
                point: point.to_vec(),
                work: 0.0,
                conflicts: 0,
            })),
            ..Answering::default()
        };
        let found = answered(&["a", "b"], rows.clone(), solver).minimum(&terms(&[("a", 1)]));
        assert_eq!(
            found,
            Err(Error::Fault(format!(
                "metric solver returned invalid geometry: {reason}"
            )))
        );
    }
}

#[test]
fn a_failure_of_the_solver_is_its_fault() {
    let solver = Answering {
        minimize: Some(Err(cpsat::Fault::Failed(
            "CP-SAT's optimum breaks a row".into(),
        ))),
        ..Answering::default()
    };
    let mut m = answered(
        &["a"],
        vec![Row::new(&[("a", 1)], 0, None, "anchor")],
        solver,
    );
    assert_eq!(
        message(m.minimum(&terms(&[("a", 1)]))),
        "the metric solver failed: CP-SAT's optimum breaks a row: a fault of the solver, not \
         contradictory geometry"
    );
}

#[test]
fn the_points_that_its_minima_stood_at_bound_each_query_from_above() {
    // a and b in [0, 10] with a + b = 10. b - a = 10 - 2a, least -10 at
    // (a, b) = (10, 0) alone; a - b = 2a - 10, least -10 at (0, 10)
    // alone. Each optimum is unique, so whatever solver finds them, the
    // points are these.
    let rows = vec![
        Row::new(&[("a", 1)], 0, Some(10), "a within 0 and 10"),
        Row::new(&[("b", 1)], 0, Some(10), "b within 0 and 10"),
        Row::new(&[("a", 1), ("b", 1)], 10, Some(10), "a and b about 5"),
    ];
    let mut m = metric(&["a", "b"], rows);
    // No minimum yet: no point bounds anything.
    assert_eq!(m.least_found(&terms(&[("a", 1)])), None);
    assert_eq!(m.minimum(&terms(&[("b", 1), ("a", -1)])), Ok(-10));
    // One point, (10, 0): b - a = -10, a - b = 10, a = 10; a sign turned
    // would give 10 for b - a.
    assert_eq!(m.least_found(&terms(&[("b", 1), ("a", -1)])), Some(-10));
    assert_eq!(m.least_found(&terms(&[("a", 1), ("b", -1)])), Some(10));
    assert_eq!(m.least_found(&terms(&[("a", 1)])), Some(10));
    assert_eq!(m.minimum(&terms(&[("a", 1), ("b", -1)])), Ok(-10));
    // Two points, (10, 0) and (0, 10): each query's least over both, the
    // earlier point's for b - a (the later alone, or the greater, would
    // give 10), the later's for a - b and for a, and a coefficient's
    // weight counted: b - 3a is -30 and 10, where b - a would be -10.
    assert_eq!(m.least_found(&terms(&[("b", 1), ("a", -1)])), Some(-10));
    assert_eq!(m.least_found(&terms(&[("a", 1), ("b", -1)])), Some(-10));
    assert_eq!(m.least_found(&terms(&[("a", 1)])), Some(0));
    assert_eq!(m.least_found(&terms(&[("b", 1), ("a", -3)])), Some(-30));
    // A variable that the metric doesn't hold bounds nothing: `minimum`
    // refuses it.
    assert_eq!(m.least_found(&terms(&[("a", 1), ("q", -1)])), None);
    // No solve for any of these.
    assert_eq!(m.solves, 2);
}

#[test]
fn a_point_beyond_the_box_bounds_no_query() {
    // a <= 0 alone: the box's least is -2^31. A solver that answers a
    // point below the box, which meets the row, shows nothing of the
    // minimum over the box, so no query may read it; one inside does.
    let rows = vec![Row::new(&[("a", -1)], 0, None, "a at most 0")];
    for (a, kept) in [
        (-2 * cpsat::BOX, None),
        (-cpsat::BOX, Some(-cpsat::BOX)),
        (-5, Some(-5)),
    ] {
        let solver = Answering {
            minimize: Some(Ok(cpsat::Solution {
                outcome: cpsat::Outcome::Optimal,
                objective: a,
                point: vec![a],
                work: 0.0,
                conflicts: 0,
            })),
            ..Answering::default()
        };
        let mut m = answered(&["a"], rows.clone(), solver);
        assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(a));
        assert_eq!(
            m.least_found(&terms(&[("a", 1)])),
            kept.map(i128::from),
            "{a}"
        );
    }
}

fn cases() -> MetricCases {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = runfiles
        .rlocation(std::env::var("METRIC_CASES").expect("the test supplies the runfiles path"))
        .expect("the cases are in the runfiles");
    let bytes = std::fs::read(path).expect("the cases read");
    MetricCases::decode_from_slice(&bytes).expect("the cases decode")
}

/// The case's metric, the variable that it minimizes, and its point.
fn case(case: &MetricCase) -> (IntegerMetric, String, Vec<i64>) {
    let variables: Vec<String> = (0..case.variables)
        .map(|i| {
            if i < case.binaries {
                format!("{BINARY}{i:04}")
            } else {
                format!("v{i:04}")
            }
        })
        .collect();
    let rows = case
        .rows
        .iter()
        .enumerate()
        .map(|(n, r)| Row {
            terms: r
                .variables
                .iter()
                .zip(&r.coefficients)
                .map(|(&j, &k)| (variables[j as usize].clone(), k))
                .collect(),
            lower: r.lower,
            upper: r.upper,
            reason: format!("row {n}"),
            names: Vec::new(),
            unit: String::new(),
            source: String::new(),
            enforcement: None,
        })
        .collect();
    let objective = variables[case.objective as usize].clone();
    let m = IntegerMetric::new(&variables, rows, 1, BTreeSet::new(), Vec::new(), Native);
    (m, objective, case.point.clone())
}

#[test]
fn rows_that_highs_1_8_called_infeasible_are_solved() {
    let cases = cases();
    assert_eq!(cases.cases.len(), 3);
    for given in &cases.cases {
        let (mut m, objective, point) = case(given);
        assert_eq!(m.minimum(&[(objective.clone(), 1)]), Ok(given.least));
        let column = m
            .names
            .iter()
            .position(|n| *n == objective)
            .expect("the objective");
        let found = cpsat::minimize(
            &m.arrays.rows(),
            &cpsat::Objective {
                columns: &[column as i32],
                costs: &[1],
            },
            &point,
            BUDGET,
            cpsat::SolveLimits::DEFAULT,
        )
        .expect("solved");
        assert_eq!(found.objective, given.least);
    }
}

#[test]
fn a_rooms_solve_finds_the_least_that_a_known_point_holds() {
    let cases = cases();
    assert_eq!(cases.worse.len(), 2);
    for given in &cases.worse {
        let (mut m, objective, point) = case(given);
        assert_eq!(
            point[m.names.iter().position(|n| *n == objective).expect("named")],
            given.least
        );
        let values = m
            .solve(&[(objective.clone(), 1)], None, &[], false, true, &[], None)
            .expect("solved");
        let at = values
            .iter()
            .find(|(n, _)| *n == objective)
            .expect("solved for");
        assert_eq!(at.1, given.least);
    }
}

#[test]
fn a_tie_in_the_objective_goes_to_the_smaller_cell() {
    // Use signed coordinates E=s*edge,V=s*v,T=100,B=s*b. The rows give
    // V>=101, B=E+1, V>=E+21 and E<=90. Thus V-T-E>=-79, with
    // equality exactly along 80<=E<=90,V=E+21. Extent -E chooses E=90,
    // V=111. Without extent the left edge's coordinate is E, choosing
    // E=80,V=101; the right edge's coordinate is -E, choosing E=90,V=111.
    for (side, s) in [("$left", 1), ("$right", -1)] {
        let rows = vec![
            Row::new(&[("$zero", 1)], 0, Some(0), "origin"),
            Row::new(&[("t", s), ("$zero", -s)], 100, Some(100), "terminal"),
            Row::new(&[("v", s), ("t", -s)], 1, None, "escape"),
            Row::new(&[("v", s), ("b", -s)], 20, None, "pin's minimum area"),
            Row::new(&[(side, s), ("b", -s)], -1, Some(-1), "pin's end"),
            Row::new(&[("$zero", s), (side, -s)], -90, None, "rest of the cell"),
        ];
        let objective = terms(&[("v", s), ("t", -s), (side, -s)]);
        let alone = if side == "$left" {
            (80, 101)
        } else {
            (90, 111)
        };
        for (extent, expected) in [(Some(terms(&[(side, -s)])), (90, 111)), (None, alone)] {
            let mut m = metric(&["$zero", side, "b", "t", "v"], rows.clone());
            let values = m
                .solve(&objective, extent.as_deref(), &[], true, true, &[], None)
                .expect("solved");
            let at = |n: &str| values.iter().find(|(m, _)| m == n).expect("solved").1;
            assert_eq!((s * at(side), s * at("v")), expected);
        }
    }
}

#[test]
fn a_variable_that_an_equality_adds_up_to_nothing_isnt_fixed_by_it() {
    // -a+0*z+b=10 is just b=a+10: its zero coefficient cannot fix z.
    // Minimize a>=0, giving a=0,b=10, then the graph tie takes z=3
    // from its independent [3,100] interval. All three values are feasible.
    let rows = vec![
        Row::new(&[("a", 1)], 0, None, "a at least zero"),
        Row::new(
            &[("a", -1), ("z", 0), ("b", 1)],
            10,
            Some(10),
            "wire length",
        ),
        Row::new(&[("z", 1)], 3, Some(100), "z from 3 to 100"),
    ];
    let values = metric(&["a", "b", "z"], rows)
        .solve(
            &terms(&[("a", 1)]),
            None,
            &names(&["a"]),
            true,
            true,
            &[],
            None,
        )
        .expect("solved");
    assert_eq!(values, terms(&[("a", 0), ("b", 10), ("z", 3)]));
}

#[test]
fn a_tie_that_a_path_of_differences_settles_takes_no_solve() {
    let rows = vec![
        Row::new(&[("$zero", 1)], 0, Some(0), "origin"),
        Row::new(&[("y", 1), ("$zero", -1)], 1, None, "y past the origin"),
        Row::new(&[("x", 1), ("y", -1)], 2, None, "x past y"),
    ];
    let mut m = metric(&["$zero", "x", "y"], rows);
    let values = m
        .solve(
            &terms(&[("x", 1), ("y", 1)]),
            None,
            &names(&["y", "x"]),
            true,
            true,
            &[],
            None,
        )
        .expect("solved");
    assert_eq!(values, terms(&[("$zero", 0), ("x", 3), ("y", 1)]));
    assert_eq!(m.solves, 1);
}

#[test]
fn a_tie_break_is_given_what_its_fixed_coordinates_determine() {
    // Minimize z>=0, then tie x and w. x=0 is feasible with binary=0,
    // whereas binary=1 forces x>=5. Once x=0, that binary is determined;
    // w's independent lower bound gives w=0, and z's optimum is also 0.
    let b = format!("{BINARY}b");
    let rows = vec![
        Row::new(&[("x", 1)], 0, Some(10), "x from 0 to 10"),
        Row::new(&[("x", 1), (&b, -5)], 0, None, "x at least 5 where b"),
        Row::new(&[("x", -1), (&b, 6)], -4, None, "x at most 4 elsewhere"),
        Row::new(&[("w", 1)], 0, None, "w at least 0"),
        Row::new(&[("z", 1)], 0, None, "z at least 0"),
    ];
    let mut m = IntegerMetric::new(
        &names(&["w", "x", "z", &b]),
        rows,
        1,
        BTreeSet::from([b.clone()]),
        vec![(names(&["x"]), vec![b.clone()])],
        Native,
    );
    let values = m
        .solve(
            &terms(&[("z", 1)]),
            None,
            &names(&["x", "w"]),
            true,
            true,
            &[],
            None,
        )
        .expect("solved");
    let at = |n: &str| values.iter().find(|(m, _)| m == n).expect("solved").1;
    assert_eq!((at("x"), at("w"), at(&b)), (0, 0, 0));
    assert_eq!(at("z"), 0);
}

fn conflict_of(found: Result<Vec<(String, i64)>, Error>) -> Conflict {
    match found {
        Err(Error::Constraint {
            held: None,
            conflict: Some(conflict),
            ..
        }) => *conflict,
        other => panic!("not a conflict: {other:?}"),
    }
}

#[test]
fn a_row_beyond_the_box_needs_the_boxs_bound() {
    // x past the box's top, which holds in integers but not within the box;
    // the conflict adds the box's bound to it.
    let mut m = metric(
        &["x"],
        vec![Row::new(
            &[("x", 1)],
            cpsat::BOX + 1,
            None,
            "x past the box",
        )],
    );
    let conflict = conflict_of(solved(&mut m, &[("x", 1)]));
    assert_eq!(
        conflict.rows,
        [
            Row::new(&[("x", 1)], cpsat::BOX + 1, None, "x past the box"),
            Row::new(&[("x", 1)], -cpsat::BOX, Some(cpsat::BOX), BOX_REASON),
        ]
    );
    assert_eq!(
        conflict.factors,
        Some(vec![BigInt::from(1), BigInt::from(-1)])
    );
    assert!(!conflict.off_grid);
    assert_eq!(conflict.of, 1);
}

#[test]
fn rows_that_could_hold_within_the_box_off_the_grid_say_so() {
    let mut m = IntegerMetric::new(
        &names(&["x"]),
        vec![Row::new(&[("x", 2)], 1, Some(1), "x a half")],
        5,
        BTreeSet::new(),
        Vec::new(),
        Native,
    );
    let conflict = conflict_of(solved(&mut m, &[("x", 1)]));
    assert!(conflict.off_grid);
    assert_eq!((conflict.factors, conflict.grid), (None, 5));
}

#[test]
fn an_elimination_too_long_says_neither() {
    // With x_j = shift + u_j these five independent equalities have
    // u = (3, -5/2, 0, 2, 3/2): substitution checks each row's right
    // side (0,0,0,0,1). The rational solution fits the box, but isn't
    // integral. Full rank precludes a sum cancelling the variables;
    // the grid classification stays undecided because elimination hits
    // its cap, as the following coefficient count shows.
    //
    // Start with 20 inequalities: both signs of each row and each of the
    // five box bounds. Opposite coefficient vectors stay equally numerous.
    // With p occurrences of either sign and z without the pivot, a step
    // builds z+p^2 rows: pair positive a with negative b as -b_j*a+a_j*b.
    // Counting these vectors gives the minimum-pair pivots below; drop
    // constant tautologies after each step, retaining z+p^2-dropped rows:
    //
    // pivot     p       z    dropped    retained
    // x0        3      14          3          20
    // x4        5      10          5          30
    // x1       12       6         18         132
    // x3       61      10        523        3208
    //
    // Cancellation pairs have proportional opposite vectors. At x1 the
    // positive groups have multiplicities nine 1s and one 3, so 18 drop.
    // At x3 they have nineteen 1s, four 3s, one 12 and one 18, giving
    // 19+4*3^2+12^2+18^2 = 523. Only x2 remains, with 3208/2 = 1604
    // occurrences of each sign and no absent rows. Its step would build
    // 1604^2 = 2,572,816 inequalities, beyond the 4,096 cap.
    let a: [[i64; 5]; 5] = [
        [0, 5, 1, 7, -1],
        [0, 4, 2, 5, 0],
        [0, 0, 1, 0, 0],
        [-1, 3, 1, 3, 3],
        [-1, 8, 3, 9, 4],
    ];
    let shift = cpsat::BOX - 10;
    let variables: Vec<String> = (0..5).map(|j| format!("x{j}")).collect();
    let rows = a
        .iter()
        .enumerate()
        .map(|(i, coefficients)| {
            let total = coefficients.iter().sum::<i64>() * shift + i64::from(i == 4);
            let terms: Vec<(&str, i64)> = coefficients
                .iter()
                .zip(&variables)
                .filter(|(k, _)| **k != 0)
                .map(|(&k, n)| (n.as_str(), k))
                .collect();
            Row::new(&terms, total, Some(total), &format!("row {i}"))
        })
        .collect();
    let mut m = IntegerMetric::new(&variables, rows, 1, BTreeSet::new(), Vec::new(), Native);
    let conflict = conflict_of(m.solve(&[], None, &[], true, true, &[], None));
    assert_eq!(conflict.rows.len(), 5);
    assert!(!conflict.off_grid);
    assert_eq!(conflict.factors, None);
}

#[test]
fn a_three_row_conflict_among_600_related_rows_needs_fewer_than_25_native_solves() {
    let mut rows = vec![
        Row::new(&[("a", 1)], 10, None, "a past 10"),
        Row::new(&[("b", 1), ("a", -1)], 10, None, "b past a"),
        Row::new(&[("a", 1), ("b", 1)], 20, Some(20), "a and b about 10"),
    ];
    // All 600 additional rows share the conflict's component: a chain
    // x_i >= x_(i-1)+1 (starting at a), x_i <= 1000, x_i+y_i=2000.
    // At a=10, x_i=11+i and y_i=1989-i meet them all, so they
    // supply no new contradiction. No row is pasted from a solver run.
    for i in 0..200 {
        let x = format!("x{i}");
        let y = format!("y{i}");
        let before = if i == 0 {
            "a".into()
        } else {
            format!("x{}", i - 1)
        };
        rows.push(Row::new(&[(&x, 1), (&before, -1)], 1, None, "chain"));
        rows.push(Row::new(&[(&x, -1)], -1000, None, "upper window"));
        rows.push(Row::new(
            &[(&x, 1), (&y, 1)],
            2000,
            Some(2000),
            "reflected pair",
        ));
    }
    let variables: Vec<_> = rows
        .iter()
        .flat_map(|row| row.terms.iter().map(|(name, _)| name.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut m = IntegerMetric::new(&variables, rows, 1, BTreeSet::new(), Vec::new(), Native);
    // The first three already prove infeasibility:
    // 2a + (b-a) - (a+b) >= 20+10-20 = 10.
    let conflict = m.conflict().expect("an irreducible conflict");
    assert_eq!(
        conflict
            .rows
            .iter()
            .map(|row| row.reason.as_str())
            .collect::<Vec<_>>(),
        ["a past 10", "b past a", "a and b about 10"]
    );
    assert_eq!(
        conflict.factors,
        Some(vec![2.into(), 1.into(), (-1).into()])
    );
    assert_eq!(conflict.excess(), BigInt::from(10));
    assert!(conflict.stopped.is_empty());
    // `solves` counts solves inside the native narrowing, not wrapper
    // invocations. Filtering the entire input row by row loses this bound.
    assert!(m.solves > 0 && m.solves < 25, "{} native solves", m.solves);
}

#[test]
fn the_budget_running_out_reports_the_rows_so_far() {
    let mut rows = vec![
        Row::new(&[("$zero", 1)], 0, Some(0), "coordinate origin"),
        Row::new(&[("a", 1), ("$zero", -1)], 10, None, "a past 10"),
        Row::new(&[("a", 1), ("b", 1)], 0, Some(0), "a and b about 0"),
        Row::new(&[("b", 1)], 0, None, "b past 0"),
    ];
    for i in 0..40 {
        rows.push(Row::new(
            &[(&format!("x{i}"), 1), (&format!("x{}", i + 1), -1)],
            0,
            None,
            &format!("x{i} past x{}", i + 1),
        ));
    }
    let variables: Vec<String> = rows
        .iter()
        .flat_map(|r| r.terms.iter().map(|(n, _)| n.clone()))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let mut m = IntegerMetric::new(&variables, rows, 5, BTreeSet::new(), Vec::new(), Native);
    m.work = BUDGET;
    let conflict = m.conflict().expect("a conflict");
    assert_eq!(conflict.stopped, "the metric solve's budget ran out");
    assert_eq!((conflict.rows.len(), conflict.of), (43, 44));
    assert_eq!(conflict.factors, None);
}

#[test]
fn a_conflict_keeps_an_equality_whole_and_reads_along_its_chain() {
    // a >= 10 (2 at a grid of 5), b - a >= 10 and a + b = 20, the last as
    // its two halves of one reason, which the conflict shows as one: its
    // sum takes a's bound twice and the equality's upper bound once, in the
    // order that reads along them.
    let rows = vec![
        Row::new(&[("a", 1), ("b", 1)], 4, None, "a and b about 2"),
        Row::new(&[("b", 1), ("a", -1)], 2, None, "b past a"),
        Row::new(&[("a", -1), ("b", -1)], -4, None, "a and b about 2"),
        Row::new(&[("a", 1), ("$zero", -1)], 2, None, "a past 2"),
        Row::new(&[("$zero", 1)], 0, Some(0), "coordinate origin"),
    ];
    let mut m = IntegerMetric::new(
        &names(&["$zero", "a", "b"]),
        rows,
        5,
        BTreeSet::new(),
        Vec::new(),
        Native,
    );
    let conflict = conflict_of(solved(&mut m, &[("a", 1)]));
    let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(reasons, ["a past 2", "a and b about 2", "b past a"]);
    assert_eq!(conflict.rows[0].terms, terms(&[("a", 1)]));
    assert_eq!(conflict.rows[1].upper, Some(4));
    assert_eq!(
        conflict.factors,
        Some(vec![BigInt::from(2), BigInt::from(-1), BigInt::from(1)])
    );
}

#[test]
fn a_traced_solver_records_each_call_as_the_trace_holds_it() {
    let mut m = IntegerMetric::new(
        &names(&["a"]),
        vec![Row::new(&[("a", 1)], 3, None, "a past 3")],
        1,
        BTreeSet::new(),
        Vec::new(),
        Traced {
            inner: Native,
            calls: Vec::new(),
        },
    );
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(3));
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(3));
    assert_eq!(m.anchored(&wide(&[("a", 3)])), Ok(true));
    assert_eq!(solved(&mut m, &[("a", 1)]), Ok(terms(&[("a", 3)])));
    m.solver
        .narrow(&m.arrays.rows(), BUDGET, Limits::DEFAULT.solve())
        .expect("a feasible narrowing");
    let calls = &m.solver.calls;
    assert_eq!(calls.len(), 4);
    assert_eq!((calls[0].entry, calls[0].arrays.len()), ("minimize", 10));
    assert_eq!(calls[0].budget, BUDGET);
    assert_eq!(calls[0].outcome, Some(cpsat::Outcome::Optimal));
    assert_eq!(calls[0].objective, 3);
    assert_eq!(calls[1].budget, BUDGET - calls[0].work);

    // Derive the native inputs from a >= 3, independently of Arrays::of,
    // row_hashes and the production hash helpers. The trace schema hashes
    // each array's concatenated little-endian integers with SHA-256. Column
    // IDs are i32; offsets, coefficients, bounds and coordinates are i64.
    let h64 = |v: &[i64]| -> [u8; 32] {
        Sha256::digest(v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>()).into()
    };
    let h32 = |v: &[i32]| -> [u8; 32] {
        Sha256::digest(v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>()).into()
    };
    // One row with one nonzero: CSR offsets [0,1], column a=0, coefficient
    // 1, lower 3 and no upper. a is not binary, so both column bounds are
    // absent (MIN/MAX sentinels, before the native solver applies its box).
    // Keep this order explicit: in particular, offsets and columns differ
    // in both values and integer widths, so interchanging them must fail.
    let rows = vec![
        h64(&[0, 1]),
        h32(&[0]),
        h64(&[1]),
        h64(&[3]),
        h64(&[i64::MAX]),
        h64(&[i64::MIN]),
        h64(&[i64::MAX]),
    ];
    // Minimize a: column 0 costs 1, with no hint. Its least point is [3].
    let mut minimum = rows.clone();
    minimum.extend([h32(&[0]), h64(&[1]), h64(&[])]);
    assert_eq!(calls[0].arrays, minimum);
    assert_eq!(calls[0].point, Some(h64(&[3])));
    // Anchoring fixes a's two column bounds at 3; the objective and hint
    // are empty. The five arrays describing the row itself stay the same.
    let mut anchor = rows[..5].to_vec();
    anchor.extend([h64(&[3]), h64(&[3]), h32(&[]), h64(&[]), h64(&[])]);
    assert_eq!(calls[1].arrays, anchor);
    assert_eq!(calls[1].point, Some(h64(&[3])));
    // Solve has one lead (min a), then tie-break a, and no determined
    // groups: each empty group list has CSR offsets [0] and no columns.
    let mut solve = rows.clone();
    solve.extend([
        h64(&[0, 1]),
        h32(&[0]),
        h64(&[1]),
        h32(&[0]),
        h64(&[0]),
        h32(&[]),
        h64(&[0]),
        h32(&[]),
    ]);
    assert_eq!(calls[2].entry, "solve");
    assert_eq!(calls[2].arrays, solve);
    assert_eq!(calls[2].point, Some(h64(&[3])));
    // Narrowing hashes only the seven row arrays, in the same order.
    assert_eq!(calls[3].entry, "narrow");
    assert_eq!(calls[3].arrays, rows);
}

/// 2^63 - 1, a coefficient that passes 64 bits plus 1.
const M: i64 = i64::MAX;

#[test]
fn coefficients_that_pass_64_bits_before_they_cancel_are_one_row() {
    // A row's coefficients of a name add up in 128 bits: M + 1 - M is 1,
    // so a >= 0, whose least is 0.
    let mut m = metric(
        &["a"],
        vec![Row::new(
            &[("a", M), ("a", 1), ("a", -M)],
            0,
            None,
            "a past 0",
        )],
    );
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(0));
    // And so does the conflict, which keeps the row as it was given.
    let rows = vec![
        Row::new(&[("a", M), ("a", 1), ("a", -M)], 1, None, "a past 1"),
        Row::new(&[("a", -1)], 0, None, "a at most 0"),
    ];
    let conflict = conflict_of(solved(&mut metric(&["a"], rows.clone()), &[("a", 1)]));
    assert_eq!(conflict.rows, [rows[1].clone(), rows[0].clone()]);
    assert_eq!(
        conflict.factors,
        Some(vec![BigInt::from(1), BigInt::from(1)])
    );
    assert_eq!(conflict.of, 2);
}

#[test]
#[should_panic(expected = "a row's summed coefficient must fit in 64 bits")]
fn coefficients_that_add_up_past_64_bits_are_a_fault() {
    // The sum, M + 1, passes 64 bits: a fault, which panics.
    metric(
        &["a"],
        vec![Row::new(&[("a", M), ("a", 1)], 0, None, "past 64 bits")],
    );
}

fn added_up() -> Vec<Row> {
    vec![
        Row::new(&[("a", 1)], 0, Some(10), "a from 0 to 10"),
        Row::new(&[("b", 1)], 0, Some(10), "b from 0 to 10"),
        Row::new(&[("a", 1), ("b", 1)], 10, Some(10), "a and b add up to 10"),
        Row::new(&[("c", 1), ("a", -1)], 0, None, "c past a"),
    ]
}

#[test]
fn levels_come_before_the_objective_and_a_preference_after_it() {
    // b as high as it can be first, then c as low; an empty level is none.
    let mut m = metric(&["a", "b", "c"], added_up());
    let levels = vec![
        ("first".to_string(), terms(&[("b", -1)])),
        ("empty".to_string(), Vec::new()),
    ];
    let preference = terms(&[("a", -1)]);
    let values = m
        .solve(
            &terms(&[("c", 1)]),
            None,
            &[],
            true,
            true,
            &levels,
            Some(&preference),
        )
        .expect("solved");
    assert_eq!(values, terms(&[("a", 0), ("b", 10), ("c", 0)]));
    // Lead 0 (-b) locks b = 10, which settles a = 0 and c >= 0; with Lead 0's
    // point already at c = 0, cross-lead Settled skips both the objective and
    // preference CP-SAT calls (1 solve total).
    assert_eq!(m.solves, 1);
    // A preference alone, a as high as it can be, after an empty objective.
    let mut m = metric(&["a", "b", "c"], added_up());
    let values = m
        .solve(
            &[],
            None,
            &names(&["b"]),
            true,
            true,
            &[],
            Some(&preference),
        )
        .expect("solved");
    assert_eq!(values, terms(&[("a", 10), ("b", 0), ("c", 10)]));
    assert_eq!(m.solves, 2);
}

#[test]
fn the_ties_order_decides_which_is_least() {
    let rows = vec![
        Row::new(&[("a", 1)], 0, Some(10), "a"),
        Row::new(&[("b", 1)], 0, Some(10), "b"),
        Row::new(&[("a", 1), ("b", 1)], 10, Some(10), "a + b"),
    ];
    for (ties, expected) in [(["b", "a"], [10, 0]), (["a", "b"], [0, 10])] {
        let values = metric(&["a", "b"], rows.clone())
            .solve(&[], None, &names(&ties), true, true, &[], None)
            .expect("solved");
        assert_eq!(
            values,
            terms(&[("a", expected[0]), ("b", expected[1])]),
            "{ties:?}"
        );
    }
}

#[test]
fn work_from_minimum_solve_and_witness_queries_shares_one_budget() {
    // a=0 is a feasible optimum and half-box witness for every call.
    // Synthetic charges isolate accounting from CP-SAT's implementation,
    // against a budget of 110 units, whatever a build's:
    // 9 + 8 + 7 + 10*8 = 104 < 110; a solve that the solver calls
    // infeasible, 0.5, and the narrowing of its rows, which the solver
    // stops at its work limit, 1.5, give 106; a minimum stopped by the 4
    // units of the budget left gives 110, past which every call is refused
    // before it calls the solver. These are exactly representable work
    // units, never recorded bits.
    let solver = Answering {
        minimize: Some(Ok(cpsat::Solution {
            outcome: cpsat::Outcome::Optimal,
            objective: 0,
            point: vec![0],
            work: 9.0,
            conflicts: 0,
        })),
        solve: Some(Ok(cpsat::Solved {
            outcome: cpsat::Outcome::Optimal,
            level: 0,
            optima: vec![0],
            point: vec![0],
            work: 8.0,
            conflicts: 0,
            solves: 1,
        })),
        ..Answering::default()
    };
    let mut m = answered(
        &["a"],
        vec![Row::new(&[("a", 1)], 0, Some(0), "origin")],
        solver,
    );
    m.limits = Limits {
        budget: 110.0,
        ..Limits::DEFAULT
    };
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(0));
    assert_eq!(m.work, 9.0);
    assert_eq!(solved(&mut m, &[("a", 1)]), Ok(terms(&[("a", 0)])));
    assert_eq!(m.work, 9.0 + 8.0);
    m.solver.minimize.as_mut().unwrap().as_mut().unwrap().work = 7.0;
    assert_eq!(m.anchored(&wide(&[("a", 0)])), Ok(true));
    assert_eq!(m.work, 9.0 + 8.0 + 7.0);
    m.solver.minimize.as_mut().unwrap().as_mut().unwrap().work = 8.0;
    for n in 1..=10 {
        assert_eq!(m.anchored(&wide(&[("a", 0)])), Ok(true));
        assert_eq!(m.work, 9.0 + 8.0 + 7.0 + f64::from(n) * 8.0);
    }
    // A minimum of a again is the cache's, which calls no solver and
    // spends nothing.
    assert_eq!(m.minimum(&terms(&[("a", 1)])), Ok(0));
    assert_eq!(m.work, 104.0);
    let mut infeasible = stopped(cpsat::Outcome::Infeasible, 0);
    infeasible.work = 0.5;
    m.solver.solve = Some(Ok(infeasible));
    m.solver.narrow = Some(Ok(cpsat::Conflict {
        outcome: cpsat::Outcome::WorkLimit,
        rows: vec![0],
        kept: Vec::new(),
        needed: Vec::new(),
        work: 1.5,
        conflicts: 0,
        solves: 1,
    }));
    // A narrowing stopped at its work limit gives the rows so far, as a
    // conflict that says so, not a failure at a limit.
    let conflict = conflict_of(solved(&mut m, &[("a", 1)]));
    assert_eq!(conflict.stopped, "the solver stopped at its work limit");
    assert_eq!(m.work, 106.0);
    // A budget outcome's work still counts, and the next uncached query
    // must refuse before the injected solver can return an optimum.
    let answer = m.solver.minimize.as_mut().unwrap().as_mut().unwrap();
    answer.work = 4.0;
    answer.outcome = cpsat::Outcome::Budget;
    // What each kind spent, in the kinds' order, whatever the calls'
    // order: the two solves 8 + 0.5, the minima 9 + 4, the cached one
    // nothing, the eleven points 7 + 10*8 and the narrowing 1.5, 110 in
    // all. A record that left out the stopped minimum would hold one
    // minimum of 9; one that counted a point within half the box as the
    // minimum that it calls the solver with would hold 13 minima and no
    // point; one that counted the cached minimum, three minima.
    let budget = Limited {
        what: String::new(),
        limit: Limit::Budget(110.0),
        spent: vec![
            spent(work::Call::Solve, 2, 8.5),
            spent(work::Call::Minimum, 2, 13.0),
            spent(work::Call::Anchored, 11, 87.0),
            spent(work::Call::Narrow, 1, 1.5),
        ],
    };
    assert_eq!(limited(m.minimum(&terms(&[("a", 2)]))), budget);
    assert_eq!(m.work, 110.0);
    m.solver.minimize = Some(Err(cpsat::Fault::Failed("must not be called".into())));
    assert_eq!(limited(m.minimum(&terms(&[("a", 3)]))), budget);
    assert_eq!(limited(m.anchored(&wide(&[("a", 0)]))), budget);
    assert_eq!(limited(solved(&mut m, &[("a", 1)])), budget);
    assert_eq!(m.work, 110.0);
}

#[test]
fn rows_without_terms_are_their_own_conflict() {
    // A row of no terms past 1, a row whose terms cancel, and one below -1,
    // which its upper bound shows, by -1: each its own conflict.
    for (row, factor) in [
        (Row::new(&[], 1, None, "nothing past 1"), 1),
        (
            Row::new(&[("a", 1), ("a", -1)], 2, None, "a past a by 2"),
            1,
        ),
        (Row::new(&[], -3, Some(-1), "nothing below -1"), -1),
    ] {
        let rows = vec![row.clone(), Row::new(&[("a", 1)], 0, None, "a past 0")];
        let conflict = conflict_of(solved(&mut metric(&["a"], rows), &[("a", 1)]));
        assert_eq!(conflict.rows, [row]);
        assert_eq!(conflict.factors, Some(vec![BigInt::from(factor)]));
        assert_eq!(conflict.of, 2);
    }
}

#[test]
fn a_conflict_of_binaries_chooses_and_sums_nothing() {
    let b = format!("{BINARY}b");
    let past = Row::new(&[(&b, 1)], 2, None, "b past 2");
    let conflict = conflict_of(solved(
        &mut metric(
            &["x", &b],
            vec![past.clone(), Row::new(&[("x", 1)], 0, None, "x past 0")],
        ),
        &[("x", 1)],
    ));
    assert_eq!(
        (conflict.rows, conflict.factors, conflict.chooses),
        (vec![past], None, true)
    );
    let rows = vec![
        Row::new(&[("x", 1), (&b, -10)], 5, None, "x past 5 where b"),
        Row::new(&[("x", -1)], 0, None, "x at most 0"),
        Row::new(&[(&b, 1)], 1, None, "b"),
    ];
    let conflict = conflict_of(solved(&mut metric(&["x", &b], rows.clone()), &[("x", 1)]));
    assert_eq!(conflict.rows, [rows[1].clone(), rows[0].clone()]);
    assert_eq!(
        (conflict.factors, conflict.chooses, conflict.of),
        (None, true, 3)
    );
}

#[test]
fn narrowing_reports_budget_limits_solver_faults_and_unexpected_feasibility() {
    // A narrowing stopped by its work limit, conflict limit, or budget names
    // the stop reason carried in `cpsat::Outcome` directly, independent of
    // the raw cumulative conflict count.
    // 2a + 4b == 1 (as two opposite-sign inequalities) has no integer solution
    // (GCD 2 does not divide 1) and is not a 2-variable unit equality, so the
    // initial native `Solve` invokes CP-SAT (1 solve, positive work) before
    // handing off to the stubbed narrowing.
    let rows = vec![
        Row::new(&[("a", 2), ("b", 4)], 1, None, "2a + 4b past 1"),
        Row::new(&[("a", -2), ("b", -4)], -1, None, "2a + 4b at most 1"),
    ];
    for (outcome, conflicts, stopped) in [
        (
            cpsat::Outcome::Budget,
            9_999,
            "the metric solve's budget ran out",
        ),
        (
            cpsat::Outcome::WorkLimit,
            9_999,
            "the solver stopped at its work limit",
        ),
        (
            cpsat::Outcome::ConflictLimit,
            2,
            "the solver stopped at its conflict limit",
        ),
    ] {
        let solver = Answering {
            narrow: Some(Ok(cpsat::Conflict {
                outcome,
                rows: vec![0, 1],
                kept: Vec::new(),
                needed: Vec::new(),
                work: 1.5,
                conflicts,
                solves: 3,
            })),
            ..Answering::default()
        };
        let mut m = answered(&["a", "b"], rows.clone(), solver);
        m.limits.conflicts = 5_000;
        let conflict = conflict_of(solved(&mut m, &[("a", 1)]));
        assert_eq!(
            (conflict.rows.clone(), conflict.factors.clone()),
            (rows.clone(), None)
        );
        assert_eq!(conflict.stopped, stopped);
        // One initial native solve, followed by the stub's three narrowing
        // solves: 1+3=4. Native deterministic work is a solver detail, not
        // a metric promise: it is finite, nonnegative and below the solve's
        // limit here. Accounting must add that exact contribution once to
        // the stub's 1.5, rather than replace it or charge the narrowing twice.
        assert_eq!(m.solves, 4);
        assert_eq!(m.spent.len(), 2);
        assert_eq!((m.spent[0].call, m.spent[0].calls), (work::Call::Solve, 1));
        let initial = m.spent[0].units;
        assert!(initial.is_finite() && (0.0..m.limits.work).contains(&initial));
        assert_eq!(m.spent[0].units + 1.5, m.work);
        assert_eq!(m.spent[1], spent(work::Call::Narrow, 1, 1.5));
    }
    let failing = Answering {
        narrow: Some(Err(cpsat::Fault::Failed("a narrowing fault".into()))),
        ..Answering::default()
    };
    assert_eq!(
        message(solved(
            &mut answered(&["a", "b"], rows.clone(), failing),
            &[("a", 1)]
        )),
        "the metric solver failed: a narrowing fault: a fault of the solver, not \
         contradictory geometry"
    );
    let holding = Answering {
        narrow: Some(Ok(cpsat::Conflict {
            outcome: cpsat::Outcome::Optimal,
            rows: Vec::new(),
            kept: Vec::new(),
            needed: Vec::new(),
            work: 0.5,
            conflicts: 0,
            solves: 1,
        })),
        ..Answering::default()
    };
    assert_eq!(
        message(solved(
            &mut answered(&["a", "b"], rows, holding),
            &[("a", 1)]
        )),
        "the metric solver called the rows infeasible, but each group of them that shares \
         variables holds when asked again: a fault of the solver, not contradictory \
         geometry"
    );
}

#[test]
fn a_conflict_whose_text_cant_be_written_is_refused_where_its_error_is_made() {
    // `Error::of`'s answers: a refusal of the request, a LayoutError that
    // ends the lowering, where the conflict's text can't be written, in
    // `Conflict::unwritable`'s words, and the error of the conflict where
    // it can.
    let conflict = |factor: BigInt| Conflict {
        rows: vec![Row::new(&[("a", 1)], 1, None, "r")],
        grid: 1,
        factors: Some(vec![factor]),
        of: 1,
        stopped: String::new(),
        off_grid: false,
        chooses: false,
        parts: Vec::new(),
        sites: None,
    };
    let past = conflicts::past_float();
    assert_eq!(
        Error::of(conflict(past.clone())),
        Error::Refused(
            "a conflict's factors add up to an excess past a float's range in um, in which its \
             text says it"
                .into()
        )
    );
    let held = conflict(past - 1);
    assert_eq!(
        Error::of(held.clone()),
        Error::Constraint {
            held: None,
            reason: String::new(),
            conflict: Some(Box::new(held)),
        }
    );
}

/// A solver that answers a solve as infeasible and a narrowing as given,
/// keeping the parts' arrays that the narrowing was given; its metrics
/// narrow by `parts`.
struct Parted {
    parts: Arc<Parts>,
    narrowed: cpsat::Conflict,
    given: Option<PartArrays>,
}

impl Solver for Parted {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        cpsat::minimize(rows, objective, hint, budget, limits)
    }

    fn solve(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _levels: &cpsat::Levels<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        Ok(stopped(cpsat::Outcome::Infeasible, 0))
    }

    fn narrow(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        panic!("a metric with parts narrows by them")
    }

    fn narrow_by(
        &mut self,
        _rows: &cpsat::Rows<'_>,
        parts: &cpsat::Parts<'_>,
        _budget: f64,
        _limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        self.given = Some(PartArrays {
            starts: parts.starts.to_vec(),
            parts: parts.parts.to_vec(),
            counts: parts.counts.to_vec(),
        });
        Ok(self.narrowed.clone())
    }

    fn parts(&self) -> Option<Arc<Parts>> {
        Some(Arc::clone(&self.parts))
    }
}

/// Two levels of parts: frames `a` and `b`, the second of `$frame.b` too,
/// and items, a track of `p` and a column of `q` and `r`.
fn two_levels() -> Parts {
    let part = |name: &str, members: &[&str]| Part {
        name: name.into(),
        members: names(members),
    };
    Parts {
        levels: vec![
            vec![
                part("frame a", &["p", "$row.ra"]),
                part("frame b", &["q", "$frame.b"]),
            ],
            vec![part("track t", &["p"]), part("column c", &["q", "r"])],
        ],
    }
}

#[test]
fn a_rows_parts_are_those_of_the_objects_that_it_names_and_its_variables_points() {
    // A row is of each part that lists an object among its names or the
    // point of one of its terms' variables: p.x's row of p's frame and
    // track; a row that names q, with a term of p, of both frames and both
    // items, each once, ascending; a row of $row.ra of frame a alone, as no
    // item lists it; one of $frame.b of frame b; one of s of none; a pad's
    // variable, a point of its own, of none either.
    let named = |terms: &[(&str, i64)], names_: &[&str]| Row {
        names: names(names_),
        ..Row::new(terms, 0, None, "r")
    };
    let rows = vec![
        named(&[("p.x", 1)], &[]),
        named(&[("p.x", 1), ("r.y", -1)], &["q"]),
        named(&[("$row.ra", 1)], &[]),
        named(&[("$frame.b", 1)], &[]),
        named(&[("s.x", 1)], &[]),
        named(&[("$pad.p.m1.x0", 1)], &[]),
    ];
    let found = PartArrays::of(&two_levels(), &rows);
    assert_eq!(found.counts, [2, 2]);
    assert_eq!(
        found.starts,
        // Frames: [0], [0, 1], [0], [1], [], []; then items, running on
        // from 5: [0], [0, 1], [], [], [], [].
        [0, 1, 3, 4, 5, 5, 5, 5, 6, 8, 8, 8, 8, 8]
    );
    assert_eq!(found.parts, [0, 0, 1, 0, 1, 0, 0, 1]);
    // No parts, no levels: the narrowing's by rows alone.
    assert_eq!(
        PartArrays::of(&Parts::default(), &rows),
        PartArrays::default()
    );
}

#[test]
fn a_conflict_names_the_parts_that_its_narrowing_kept() {
    // The narrowing is given the rows' parts, and its kept parts come back
    // by name, level by level, with whether each level's solves all ended.
    let rows = vec![
        Row::new(&[("p.x", 1)], 1, None, "p right of 1"),
        Row::new(&[("q.x", 1), ("p.x", -1)], 0, None, "q right of p"),
        Row::new(&[("q.x", 1)], -5, Some(-1), "q at most -1"),
    ];
    let solver = Parted {
        parts: Arc::new(two_levels()),
        narrowed: cpsat::Conflict {
            outcome: cpsat::Outcome::WorkLimit,
            rows: vec![1, 2],
            kept: vec![vec![1], vec![0, 1]],
            needed: vec![true, false],
            work: 0.25,
            conflicts: 0,
            solves: 3,
        },
        given: None,
    };
    let mut m = IntegerMetric::new(
        &names(&["p.x", "q.x"]),
        rows,
        1,
        BTreeSet::new(),
        Vec::new(),
        solver,
    );
    let conflict = conflict_of(solved(&mut m, &[("p.x", 1)]));
    assert_eq!(conflict.stopped, "the solver stopped at its work limit");
    assert_eq!(
        conflict.parts,
        [
            KeptParts {
                kept: names(&["frame b"]),
                needed: true,
            },
            KeptParts {
                kept: names(&["track t", "column c"]),
                needed: false,
            },
        ]
    );
    let given = m.solver.given.expect("the parts' arrays");
    assert_eq!(given.counts, [2, 2]);
    // Rows p, q - p, q: frames [0], [0, 1], [1]; items [0], [0, 1], [1].
    assert_eq!(given.parts, [0, 0, 1, 1, 0, 0, 1, 1]);
}

#[test]
fn a_narrowings_limit_is_a_fifth_of_the_work_limit_at_every_double() {
    // A build's 10 of its 50, and a tool's fifth of what it asks, the
    // ratio taken first: the largest work limits stay finite, and one whose
    // fifth rounds to nothing gives the least positive double, which the
    // native narrowing takes, rather than 0, which it refuses.
    assert_eq!(Limits::narrow_of(cpsat::WORK_LIMIT), NARROW_WORK_LIMIT);
    assert_eq!(Limits::narrow_of(1000.0), 200.0);
    assert_eq!(Limits::narrow_of(0.5), 0.1);
    for work in [1e308, f64::MAX] {
        let narrow = Limits::narrow_of(work);
        assert!(narrow.is_finite() && narrow < work, "{work}: {narrow}");
    }
    let least = f64::from_bits(1);
    assert_eq!(Limits::narrow_of(least), least);
    assert_eq!(Limits::narrow_of(4.0 * least), least);
    let limits = Limits {
        work: least,
        narrow: Limits::narrow_of(least),
        ..Limits::DEFAULT
    };
    assert!(limits.narrowing().work > 0.0);
}

// ---------------------------------------------------------------------------
// Rows with enforcement literals (conflicts.rs's `Row::enforcement`).

/// The native solver, each metric that it serves narrowing by `0`.
#[derive(Clone)]
struct NativeBy(Arc<Parts>);

impl Solver for NativeBy {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        cpsat::minimize(rows, objective, hint, budget, limits)
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        cpsat::solve(rows, levels, budget, limits)
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow(rows, budget, limits)
    }

    fn narrow_by(
        &mut self,
        rows: &cpsat::Rows<'_>,
        parts: &cpsat::Parts<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        cpsat::narrow_by(rows, parts, budget, limits)
    }

    fn parts(&self) -> Option<Arc<Parts>> {
        Some(self.0.clone())
    }
}

const SITE_A: &str = "$site.s.a";
const SITE_B: &str = "$site.s.b";

/// A site's two alternatives' rows: one of them; a's x at most 5 and b's
/// at least 20, each where its binary is 1; x at most 6 where a isn't
/// chosen, its binary 0; x from `x_least` to 30, which holds always; and y
/// past 0, of none of them.
fn alternatives(x_least: i64) -> Vec<Row> {
    vec![
        Row::new(&[(SITE_A, 1), (SITE_B, 1)], 1, Some(1), "one alternative"),
        Row::new(&[("x", -1)], -5, None, "a's x at most 5").with_enforcement(SITE_A, false),
        Row::new(&[("x", 1)], 20, None, "b's x past 20").with_enforcement(SITE_B, false),
        Row::new(&[("x", -1)], -6, None, "x at most 6 off a").with_enforcement(SITE_A, true),
        Row::new(&[("x", 1)], x_least, Some(30), "x's range"),
        Row::new(&[("y", 1)], 0, None, "y past 0"),
    ]
}

#[test]
fn a_site_binary_is_a_binary() {
    assert!(binary(SITE_A));
    assert!(binary("$choice.c.0") && binary("$binary.order.0"));
    assert!(!binary("x") && !binary("$row.a"));
}

#[test]
fn a_metric_holds_each_row_where_its_literal_does() {
    // b's x past 20 contradicts x at most 6 off a, so a is chosen, x 0: a
    // point at which b's row's terms break, b at 0, meets every row.
    let mut m = metric(&[SITE_A, SITE_B, "x", "y"], alternatives(0));
    assert_eq!(m.minimum(&terms(&[("x", 1)])), Ok(0));
    assert_eq!(
        solved(&mut m, &[("x", 1)]),
        Ok(terms(&[(SITE_A, 1), (SITE_B, 0), ("x", 0), ("y", 0)]))
    );
    // x past 8 leaves a no room either: no alternative holds.
    let mut m = metric(&[SITE_A, SITE_B, "x", "y"], alternatives(8));
    assert_eq!(
        m.minimum(&terms(&[("x", 1)])),
        Err(Error::held(Held::Unheld, ""))
    );
}

#[test]
fn a_row_enforced_by_a_variable_that_isnt_a_binary_is_the_lowerings_fault() {
    let rows = vec![Row::new(&[("x", 1)], 1, None, "x past 1").with_enforcement("b", false)];
    let mut m = metric(&["b", "x"], rows);
    let found = message(solved(&mut m, &[("x", 1)]));
    assert!(
        found.contains("is enforced by column 0, whose bounds don't lie within [0, 1]"),
        "{found}"
    );
}

#[test]
fn a_conflict_of_alternatives_chooses_and_keeps_its_rows_literals() {
    // Neither alternative holds with x past 8: x is at most 5 where a is
    // 1, and at most 6 where it is 0, whatever b is, so the conflict keeps
    // those two rows with their literals and x's range, and, choosing, no
    // factors; the one-hot row and b's go, as does y's, of another group.
    let mut m = metric(&[SITE_A, SITE_B, "x", "y"], alternatives(8));
    let conflict = conflict_of(solved(&mut m, &[("x", 1)]));
    let mut reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    reasons.sort_unstable();
    assert_eq!(
        reasons,
        ["a's x at most 5", "x at most 6 off a", "x's range"]
    );
    let literal = |reason: &str| {
        conflict
            .rows
            .iter()
            .find(|r| r.reason == reason)
            .and_then(|r| r.enforcement.clone())
    };
    assert_eq!(
        literal("a's x at most 5"),
        Some((SITE_A.to_string(), false))
    );
    assert_eq!(
        literal("x at most 6 off a"),
        Some((SITE_A.to_string(), true))
    );
    assert_eq!(literal("x's range"), None);
    assert!(conflict.chooses);
    assert_eq!(conflict.factors, None);
    assert!(conflict.stopped.is_empty());
}

#[test]
fn a_conflict_keeps_an_enforced_row_whose_terms_cancel_and_break_it() {
    // a = 1, and where a is 1, x - x >= 1: a row of no terms to the native
    // solver, which holds only where a is 0. Without its literal the row
    // is a conflict by itself, with its factor.
    let rows = |literal: bool| {
        let cancelled = Row::new(&[("x", 1), ("x", -1)], 1, None, "x past itself");
        vec![
            Row::new(&[(SITE_A, 1)], 1, Some(1), "a chosen"),
            if literal {
                cancelled.with_enforcement(SITE_A, false)
            } else {
                cancelled
            },
            Row::new(&[("x", 1)], 0, None, "x past 0"),
        ]
    };
    let mut m = metric(&[SITE_A, "x"], rows(true));
    let conflict = conflict_of(solved(&mut m, &[("x", 1)]));
    let reasons: Vec<&str> = conflict.rows.iter().map(|r| r.reason.as_str()).collect();
    assert_eq!(reasons.len(), 2);
    assert!(reasons.contains(&"a chosen") && reasons.contains(&"x past itself"));
    assert!(conflict.chooses);
    let mut plain = metric(&[SITE_A, "x"], rows(false));
    let conflict = conflict_of(solved(&mut plain, &[("x", 1)]));
    assert_eq!(conflict.rows, [rows(false)[1].clone()]);
    assert_eq!(conflict.factors, Some(vec![BigInt::from(1)]));
}

#[test]
fn opposite_halves_are_one_equality_only_where_their_literals_are_one() {
    let half = |terms_: &[(&str, i64)]| Row::new(terms_, 0, None, "x at y");
    let forward = half(&[("x", 1), ("y", -1)]).with_enforcement(SITE_A, false);
    let merged = constraints(&[
        forward.clone(),
        half(&[("y", 1), ("x", -1)]).with_enforcement(SITE_A, false),
    ]);
    assert_eq!(
        merged,
        [Row {
            upper: Some(0),
            ..forward.clone()
        }]
    );
    for other in [
        half(&[("y", 1), ("x", -1)]),
        half(&[("y", 1), ("x", -1)]).with_enforcement(SITE_A, true),
        half(&[("y", 1), ("x", -1)]).with_enforcement(SITE_B, false),
    ] {
        let kept = constraints(&[forward.clone(), other.clone()]);
        assert_eq!(kept, [forward.clone(), other]);
    }
}

#[test]
fn a_conflicts_parts_are_those_of_its_rows_literals_too() {
    // A site's part lists its binaries; x's and y's parts their own. The
    // alternatives' rows are of the site's part through their literals, so
    // the narrowing keeps it with x's, each needed, and drops y's: the
    // conflict's three rows.
    let part = |name: &str, members: &[&str]| Part {
        name: name.into(),
        members: names(members),
    };
    let parts = Parts {
        levels: vec![vec![
            part("site s", &[SITE_A, SITE_B]),
            part("x", &["x"]),
            part("y", &["y"]),
        ]],
    };
    let rows = alternatives(8);
    let found = PartArrays::of(&parts, &rows);
    // Rows: one-hot [0]; a's x [0, 1]; b's x [0, 1]; off a [0, 1]; x's
    // range [1]; y's [2].
    assert_eq!(found.parts, [0, 0, 1, 0, 1, 0, 1, 1, 2]);
    let mut m = IntegerMetric::new(
        &names(&[SITE_A, SITE_B, "x", "y"]),
        rows,
        1,
        BTreeSet::new(),
        Vec::new(),
        NativeBy(Arc::new(parts)),
    );
    let conflict = conflict_of(solved(&mut m, &[("x", 1)]));
    assert_eq!(
        conflict.parts,
        [KeptParts {
            kept: names(&["site s", "x"]),
            needed: true,
        }]
    );
    assert_eq!(conflict.rows.len(), 3);
}

#[test]
fn a_traced_call_hashes_its_rows_literals_after_their_other_arrays() {
    // a => x >= 3 over a (0) and x (1): the seven row arrays, then each
    // row's literal's column and negation, then the objective's and the
    // hint's.
    let mut m = IntegerMetric::new(
        &names(&[SITE_A, "x"]),
        vec![
            Row::new(&[("x", 1)], 3, None, "a's x").with_enforcement(SITE_A, false),
            Row::new(&[(SITE_A, 1)], 1, Some(1), "a chosen"),
        ],
        1,
        BTreeSet::new(),
        Vec::new(),
        Traced {
            inner: Native,
            calls: Vec::new(),
        },
    );
    assert_eq!(m.minimum(&terms(&[("x", 1)])), Ok(3));
    let h32 = |v: &[i32]| -> [u8; 32] {
        Sha256::digest(v.iter().flat_map(|n| n.to_le_bytes()).collect::<Vec<_>>()).into()
    };
    let call = &m.solver.calls[0];
    assert_eq!(call.arrays.len(), 12);
    assert_eq!(call.arrays[7..9], [h32(&[0, -1]), h32(&[0, 0])]);
}
