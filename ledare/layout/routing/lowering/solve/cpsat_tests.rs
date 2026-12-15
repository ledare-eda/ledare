// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The solver through the C ABI: its optima, verdicts and work, its levels
//! and their tie-breaks, and its narrowing of a conflict; each call's own
//! work limit, and the budget left, which stops a solve below it; each
//! call's failures, limits that bound no solve among them, and the
//! exceptions of its C++, which none lets unwind; the constants copied from
//! cpsat.h; and metric_corpus.binpb's solves, their verdicts, optima and
//! conflicts as recorded, and the crate's calls on them as
//! metric_expectations_update recorded them, to the bits of their work
//! (metric_expectations.txtpb).

use buffa::Message;
use metric_corpus_rust_proto::ledare::routing::metric_model::Verdict;
use metric_corpus_rust_proto::ledare::routing::{MetricCorpus, MetricModel};
use metric_expectations_rust_proto::ledare::routing::{MetricExpectation, MetricExpectations};
use sha2::{Digest, Sha256};

use super::*;

/// A row: its terms, (column, coefficient), and its bounds, None for none.
type Row<'a> = (&'a [(i32, i64)], Option<i64>, Option<i64>);

/// A [`Row`] that owns its terms.
type OwnedRow = (Vec<(i32, i64)>, Option<i64>, Option<i64>);

/// The arrays of [`Rows`], owned.
struct Arrays {
    starts: Vec<i64>,
    columns: Vec<i32>,
    coefficients: Vec<i64>,
    lower: Vec<i64>,
    upper: Vec<i64>,
    column_lower: Vec<i64>,
    column_upper: Vec<i64>,
    enforcement_column: Vec<i32>,
    enforcement_negated: Vec<i32>,
}

impl Arrays {
    fn rows(&self) -> Rows<'_> {
        Rows {
            starts: &self.starts,
            columns: &self.columns,
            coefficients: &self.coefficients,
            lower: &self.lower,
            upper: &self.upper,
            column_lower: &self.column_lower,
            column_upper: &self.column_upper,
            enforcement_column: &self.enforcement_column,
            enforcement_negated: &self.enforcement_negated,
        }
    }
}

/// `rows` over `columns` columns, the last `binaries` of them from 0 to 1,
/// the rest free.
fn rows(rows: &[Row<'_>], columns: usize, binaries: usize) -> Arrays {
    let mut starts = vec![0];
    for (terms, _, _) in rows {
        starts.push(starts.last().unwrap() + terms.len() as i64);
    }
    let binary = |c: usize| c >= columns - binaries;
    Arrays {
        starts,
        columns: rows
            .iter()
            .flat_map(|(t, _, _)| t.iter().map(|&(c, _)| c))
            .collect(),
        coefficients: rows
            .iter()
            .flat_map(|(t, _, _)| t.iter().map(|&(_, k)| k))
            .collect(),
        lower: rows
            .iter()
            .map(|&(_, lo, _)| lo.unwrap_or(NO_LOWER))
            .collect(),
        upper: rows
            .iter()
            .map(|&(_, _, hi)| hi.unwrap_or(NO_UPPER))
            .collect(),
        column_lower: (0..columns)
            .map(|c| if binary(c) { 0 } else { NO_LOWER })
            .collect(),
        column_upper: (0..columns)
            .map(|c| if binary(c) { 1 } else { NO_UPPER })
            .collect(),
        enforcement_column: Vec::new(),
        enforcement_negated: Vec::new(),
    }
}

fn minimized(
    arrays: &Arrays,
    objective: &[(i32, i64)],
    hint: &[i64],
    budget: f64,
) -> Result<Solution, Fault> {
    minimized_at(arrays, objective, hint, budget, SolveLimits::DEFAULT)
}

/// As `minimized`, each solve within `limits`.
fn minimized_at(
    arrays: &Arrays,
    objective: &[(i32, i64)],
    hint: &[i64],
    budget: f64,
    limits: SolveLimits,
) -> Result<Solution, Fault> {
    let columns: Vec<i32> = objective.iter().map(|&(c, _)| c).collect();
    let costs: Vec<i64> = objective.iter().map(|&(_, k)| k).collect();
    minimize(
        &arrays.rows(),
        &Objective {
            columns: &columns,
            costs: &costs,
        },
        hint,
        budget,
        limits,
    )
}

/// `groups` in compressed sparse rows: their starts, and their members.
fn groups(groups: &[&[i32]]) -> (Vec<i64>, Vec<i32>) {
    let mut starts = vec![0];
    for group in groups {
        starts.push(starts.last().unwrap() + group.len() as i64);
    }
    (
        starts,
        groups.iter().flat_map(|g| g.iter().copied()).collect(),
    )
}

fn solved(
    arrays: &Arrays,
    leads: &[&[(i32, i64)]],
    ties: &[i32],
    determined: &[(&[i32], &[i32])],
    budget: f64,
) -> Result<Solved, Fault> {
    solved_at(
        arrays,
        leads,
        ties,
        determined,
        budget,
        SolveLimits::DEFAULT,
    )
}

/// As `solved`, each solve within `limits`.
fn solved_at(
    arrays: &Arrays,
    leads: &[&[(i32, i64)]],
    ties: &[i32],
    determined: &[(&[i32], &[i32])],
    budget: f64,
    limits: SolveLimits,
) -> Result<Solved, Fault> {
    let mut lead_starts = vec![0];
    for lead in leads {
        lead_starts.push(lead_starts.last().unwrap() + lead.len() as i64);
    }
    let lead_columns: Vec<i32> = leads
        .iter()
        .flat_map(|l| l.iter().map(|&(c, _)| c))
        .collect();
    let lead_costs: Vec<i64> = leads
        .iter()
        .flat_map(|l| l.iter().map(|&(_, k)| k))
        .collect();
    let befores: Vec<&[i32]> = determined.iter().map(|&(b, _)| b).collect();
    let afters: Vec<&[i32]> = determined.iter().map(|&(_, a)| a).collect();
    let (before_starts, before) = groups(&befores);
    let (after_starts, after) = groups(&afters);
    solve(
        &arrays.rows(),
        &Levels {
            lead_starts: &lead_starts,
            lead_columns: &lead_columns,
            lead_costs: &lead_costs,
            ties,
            before_starts: &before_starts,
            before: &before,
            after_starts: &after_starts,
            after: &after,
        },
        budget,
        limits,
    )
}

/// x - y >= 1 and y - x >= 1, over two free columns.
fn apart() -> Arrays {
    rows(
        &[
            (&[(0, 1), (1, -1)], Some(1), None),
            (&[(0, -1), (1, 1)], Some(1), None),
        ],
        2,
        0,
    )
}

#[test]
fn the_constants_are_cpsat_hs() {
    assert_eq!(
        native_constants(),
        (BOX, NO_LOWER, NO_UPPER, WORK_LIMIT, CONFLICT_LIMIT, WORKERS)
    );
}

#[test]
fn an_optimum_and_its_point() {
    // x >= 3, y >= x + 2: x + y is least at 3 and 5.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(3), None),
            (&[(1, 1), (0, -1)], Some(2), None),
        ],
        2,
        0,
    );
    let solution = minimized(&arrays, &[(0, 1), (1, 1)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert_eq!(solution.objective, 8);
    assert_eq!(solution.point, [3, 5]);
    assert!(solution.work > 0.0);
}

#[test]
fn a_minimum_that_nothing_else_bounds_is_the_boxs() {
    // x <= 0 alone leaves x at the box's bottom.
    let arrays = rows(&[(&[(0, 1)], None, Some(0))], 1, 0);
    let solution = minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert_eq!(solution.objective, -BOX);
}

#[test]
fn a_box_on_an_auxiliary_column_bounds_the_minimum() {
    // x - t = 50000 and y = 75000 t: the box holds t to 28633 at most, so
    // x's minimum is 21367; a level that the box binds so puts y beyond
    // half the box.
    let arrays = rows(
        &[
            (&[(0, 1), (1, -1)], Some(50000), Some(50000)),
            (&[(2, 1), (1, -75000)], Some(0), Some(0)),
        ],
        3,
        0,
    );
    let solution = minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert_eq!(solution.objective, 21367);
    let solved = solved(&arrays, &[&[(0, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Unanchored);
    assert!(solved.point[2] < -BOX / 2);
}

#[test]
fn a_minimum_below_half_the_box_is_a_minimum() {
    // x = -20000: 75000 x's minimum lies beyond half the box, but no column
    // does.
    let arrays = rows(&[(&[(0, 1)], Some(-20000), Some(-20000))], 1, 0);
    let solution = minimized(&arrays, &[(0, 75000)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert_eq!(solution.objective, -1_500_000_000);
}

#[test]
fn an_optimum_counts_only_where_the_bound_proves_it_exactly() {
    // x = 2^28 and y from 0 to 1, minimizing 2^28 x + y from (2^28, 1):
    // 2^56 + 1 and 2^56 are one double.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(1 << 28), Some(1 << 28)),
            (&[(1, 1)], Some(0), Some(1)),
        ],
        2,
        0,
    );
    let objective = [(0, 1 << 28), (1, 1)];
    let solution = minimized(&arrays, &objective, &[1 << 28, 1], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert_eq!(solution.objective, 1 << 56);
    // A solve's second level, from the first's point.
    let first = solved(&arrays, &[&[(1, -1)], &objective], &[], &[], 20.0).unwrap();
    assert_eq!(first.outcome, Outcome::Optimal);
    let second = solved(&arrays, &[&[(0, 1)], &objective], &[], &[], 20.0).unwrap();
    assert_eq!(second.optima, [1 << 28, 1 << 56]);
    assert_eq!(second.point, [1 << 28, 0]);
}

#[test]
fn rows_that_cant_hold_are_infeasible() {
    let solution = minimized(&apart(), &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Infeasible);
}

#[test]
fn a_row_without_terms_that_cant_hold_is_infeasible() {
    // 0 >= 1: a row whose terms add up to nothing.
    let arrays = rows(&[(&[(0, 1)], Some(0), None), (&[], Some(1), None)], 1, 0);
    let solution = minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Infeasible);
    let solved = solved(&arrays, &[&[(0, 1)]], &[0], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Infeasible);
}

#[test]
fn a_budget_that_is_gone_solves_nothing() {
    let solution = minimized(&apart(), &[(0, 1)], &[], 0.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Budget);
    assert_eq!(solution.work, 0.0);
}

#[test]
fn each_call_stops_at_its_own_work_limit() {
    // `apart`'s rows can't hold, which each call finds within a build's
    // limits (`rows_that_cant_hold_are_infeasible`,
    // `the_first_level_that_cant_hold_is_infeasible`,
    // `assumptions_hold_where_the_lp_solution_is_integral`). A work limit of
    // 1e-9 units, a nanosecond of CP-SAT's reckoning of its work, is less
    // than loading any model takes: CP-SAT stops at its first check of the
    // limit. With 20 units of the budget left, the call's own limit bounds
    // the solve, so it met its work limit, not the budget; a solve that
    // read a build's work limit, 50, in place of the call's would find the
    // rows infeasible.
    let tiny = SolveLimits {
        work: 1e-9,
        ..SolveLimits::DEFAULT
    };
    let solution = minimized_at(&apart(), &[(0, 1)], &[], 20.0, tiny).unwrap();
    assert_eq!(solution.outcome, Outcome::WorkLimit);
    // `apart()` is proven infeasible by exact row merging before CP-SAT is
    // invoked, so verify `solved_at` on a small model that actually calls
    // CP-SAT (x >= 0, y >= 0, x + y >= 1).
    let needs_solver = rows(
        &[
            (&[(0, 1)], Some(0), None),
            (&[(1, 1)], Some(0), None),
            (&[(0, 1), (1, 1)], Some(1), None),
        ],
        2,
        0,
    );
    let stopped = solved_at(
        &needs_solver,
        &[&[(0, 1), (1, 1)]],
        &[0, 1],
        &[],
        20.0,
        tiny,
    )
    .unwrap();
    assert_eq!((stopped.outcome, stopped.level), (Outcome::WorkLimit, 0));
    let completed = solved_at(
        &needs_solver,
        &[&[(0, 1), (1, 1)]],
        &[0, 1],
        &[],
        20.0,
        SolveLimits::DEFAULT,
    )
    .unwrap();
    assert_eq!(completed.outcome, Outcome::Optimal);
    assert_eq!(completed.optima, [1]);
    // The narrowing stopped at its first solve keeps every row.
    let conflict = narrow(&apart().rows(), 20.0, tiny).unwrap();
    assert_eq!(conflict.outcome, Outcome::WorkLimit);
    assert_eq!(conflict.rows, [0, 1]);
}

#[test]
fn the_budget_left_stops_a_solve_only_below_the_work_limit() {
    // The same stop at 1e-9 units (`each_call_stops_at_its_own_work_limit`)
    // is the budget's where the budget left, 1e-9, bounds the solve below
    // the call's work limit, a build's 50, and the work limit's where the
    // two are equal: the budget bounds a solve only below its limit, so a
    // comparison of the two by `<=`, or with a build's 50 in place of the
    // call's limit, calls the last the budget's.
    let at = |work: f64| {
        let limits = SolveLimits {
            work,
            ..SolveLimits::DEFAULT
        };
        minimized_at(&apart(), &[(0, 1)], &[], 1e-9, limits)
            .unwrap()
            .outcome
    };
    assert_eq!(at(WORK_LIMIT), Outcome::Budget);
    assert_eq!(at(1e-9), Outcome::WorkLimit);
}

#[test]
fn a_calls_limits_are_cpsats_parameters_above_a_builds_too() {
    // What CP-SAT's parameters give a solve, read back from them: at a
    // tool's limits above a build's, 100 units, 200,000 conflicts and 4
    // workers, with 400 units of the budget left, those, where a bound by a
    // build's, 50, 100,000 and 1, would give those; with 5 left, the
    // budget's 5, below the call's 100; at limits below a build's, 0.5 and
    // 7, those; and with the budget gone, none, as no solve runs.
    let raised = SolveLimits {
        work: 100.0,
        conflicts: 200_000,
        workers: 4,
    };
    assert_eq!(solve_parameters_of(400.0, 0.0, raised), Ok(Some(raised)));
    assert_eq!(
        solve_parameters_of(400.0, 395.0, raised),
        Ok(Some(SolveLimits {
            work: 5.0,
            conflicts: 200_000,
            workers: 4,
        }))
    );
    let lowered = SolveLimits {
        work: 0.5,
        conflicts: 7,
        workers: WORKERS,
    };
    assert_eq!(solve_parameters_of(400.0, 0.0, lowered), Ok(Some(lowered)));
    assert_eq!(solve_parameters_of(400.0, 400.0, raised), Ok(None));
}

#[test]
fn probing_is_disabled_in_single_and_multi_worker_parameters() {
    let multi = SolveLimits {
        workers: 4,
        ..SolveLimits::DEFAULT
    };
    for limits in [SolveLimits::DEFAULT, multi] {
        for parallel in [false, true] {
            assert_eq!(
                solve_probing_level_of(limits, parallel),
                Ok(0),
                "limits={limits:?} parallel={parallel}"
            );
        }
    }
}

#[test]
fn deterministic_work_is_invariant_across_prior_solves_without_probing() {
    // Big-M and difference rows resembling a metric solve: solving across
    // different prior call histories on the same thread (which advance
    // abseil's per-thread hash-table seed) must produce bit-identical
    // deterministic work, optima, points, and conflict cores.
    let mut spec: Vec<OwnedRow> = Vec::new();
    // Columns 0..24 are free coordinates, 24..36 are binaries.
    let big_m = 10_000_i64;
    for i in 0..23_i32 {
        if i % 2 == 0 {
            let b = 24 + i / 2;
            spec.push((
                vec![(0, 1), (i + 1, -1), (b, -big_m)],
                Some(i64::from(i + 1) - big_m),
                None,
            ));
            spec.push((vec![(b, 1)], Some(1), Some(1)));
        } else {
            spec.push((vec![(0, 1), (i + 1, -1)], Some(i64::from(i + 1)), None));
        }
        spec.push((vec![(i + 1, 1)], Some(0), Some(100)));
    }
    let refs: Vec<Row<'_>> = spec
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let arrays = rows(&refs, 36, 12);

    let baseline = solved(&arrays, &[&[(0, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(baseline.outcome, Outcome::Optimal);
    let baseline_min = minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(baseline_min.outcome, Outcome::Optimal);

    // Add x0 <= 0 to make an infeasible sibling for `narrow`.
    let mut bad_spec = spec.clone();
    bad_spec.push((vec![(0, 1)], None, Some(0)));
    let bad_refs: Vec<Row<'_>> = bad_spec
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let bad_arrays = rows(&bad_refs, 36, 12);
    let baseline_narrow = narrow(&bad_arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(baseline_narrow.outcome, Outcome::Infeasible);

    // Interleave distinct solves of varying sizes on fresh threads to exercise
    // different abseil hash-table seed states.
    for extra_calls in 0..8 {
        let a_rows = rows(&refs, 36, 12);
        let b_rows = rows(&bad_refs, 36, 12);
        let (s, m, n) = std::thread::spawn(move || {
            for k in 0..extra_calls {
                let small = rows(
                    &[
                        (&[(0, 1)], Some(k), None),
                        (&[(1, 1), (0, -1)], Some(1), None),
                    ],
                    2,
                    0,
                );
                let _ = minimized(&small, &[(0, 1), (1, 1)], &[], 20.0).unwrap();
            }
            let s = solved(&a_rows, &[&[(0, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
            let m = minimized(&a_rows, &[(0, 1)], &[], 20.0).unwrap();
            let n = narrow(&b_rows.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
            (s, m, n)
        })
        .join()
        .unwrap();
        assert_eq!(s.outcome, baseline.outcome);
        assert_eq!(s.optima, baseline.optima);
        assert_eq!(s.point, baseline.point);
        assert_eq!(s.work.to_bits(), baseline.work.to_bits());
        assert_eq!(m.outcome, baseline_min.outcome);
        assert_eq!(m.objective, baseline_min.objective);
        assert_eq!(m.point, baseline_min.point);
        assert_eq!(m.work.to_bits(), baseline_min.work.to_bits());
        assert_eq!(n.outcome, baseline_narrow.outcome);
        assert_eq!(n.rows, baseline_narrow.rows);
        assert_eq!(n.work.to_bits(), baseline_narrow.work.to_bits());
    }
}

#[test]
fn limits_that_bound_no_solve_are_refused() {
    // A work limit that isn't positive and finite, which CP-SAT would
    // refuse as a parameter, or read as no limit (inf), conflicts that
    // aren't positive, and a worker count that isn't positive: refused by
    // each call before it solves, in absl's words of the value.
    let arrays = apart();
    for (work, conflicts, workers, words) in [
        (
            0.0,
            CONFLICT_LIMIT,
            WORKERS,
            "the work limit 0 isn't positive and finite",
        ),
        (
            -1.0,
            CONFLICT_LIMIT,
            WORKERS,
            "the work limit -1 isn't positive and finite",
        ),
        (
            f64::NAN,
            CONFLICT_LIMIT,
            WORKERS,
            "the work limit nan isn't positive and finite",
        ),
        (
            f64::INFINITY,
            CONFLICT_LIMIT,
            WORKERS,
            "the work limit inf isn't positive and finite",
        ),
        (
            WORK_LIMIT,
            0,
            WORKERS,
            "the conflict limit 0 isn't positive",
        ),
        (
            WORK_LIMIT,
            -1,
            WORKERS,
            "the conflict limit -1 isn't positive",
        ),
        (
            WORK_LIMIT,
            CONFLICT_LIMIT,
            0,
            "the worker count 0 isn't positive",
        ),
        (
            WORK_LIMIT,
            CONFLICT_LIMIT,
            -1,
            "the worker count -1 isn't positive",
        ),
    ] {
        let limits = SolveLimits {
            work,
            conflicts,
            workers,
        };
        assert_eq!(
            failed(minimized_at(&arrays, &[(0, 1)], &[], 20.0, limits)),
            words
        );
        assert_eq!(
            failed(solved_at(&arrays, &[&[(0, 1)]], &[], &[], 20.0, limits)),
            words
        );
        assert_eq!(failed(narrow(&arrays.rows(), 20.0, limits)), words);
    }
}

#[test]
fn multi_worker_solve_matches_single_worker_and_keeps_narrow_valid() {
    // Columns 0, 1 are coordinates (x, y) and 2, 3 are binaries (b0, b1):
    // b0 + b1 == 1, x >= 10 - 6*b0, y >= 10 - 6*b1 (so minimizing x + y
    // gives 14 with either (4, 10, 1, 0) or (10, 4, 0, 1), and breaking ties
    // on binaries [2, 3] then coordinates [0, 1] uniquely picks b0=0, b1=1,
    // x=10, y=4). Multi-worker Solve must produce the exact same optima and
    // point as single-worker Solve, and Narrow with workers > 1 must still
    // stay single-worker so assumptions extract the minimal conflict.
    let arrays = rows(
        &[
            (&[(2, 1), (3, 1)], Some(1), Some(1)),
            (&[(0, 1), (2, 6)], Some(10), None),
            (&[(1, 1), (3, 6)], Some(10), None),
        ],
        4,
        2,
    );
    let parallel = SolveLimits {
        workers: 4,
        ..SolveLimits::DEFAULT
    };
    let one = solved_at(
        &arrays,
        &[&[(0, 1), (1, 1)]],
        &[2, 3, 0, 1],
        &[],
        20.0,
        SolveLimits::DEFAULT,
    )
    .unwrap();
    let many = solved_at(
        &arrays,
        &[&[(0, 1), (1, 1)]],
        &[2, 3, 0, 1],
        &[],
        20.0,
        parallel,
    )
    .unwrap();
    assert_eq!(one.outcome, Outcome::Optimal);
    assert_eq!(many.outcome, Outcome::Optimal);
    assert_eq!(many.optima, one.optima);
    assert_eq!(many.point, one.point);
    assert_eq!(many.point, [10, 4, 0, 1]);

    // Minimize (empty objective and real objective) and Narrow stay valid
    // under workers > 1.
    let min_one = minimized_at(&arrays, &[(0, 1), (1, 1)], &[], 20.0, parallel).unwrap();
    assert_eq!((min_one.outcome, min_one.objective), (Outcome::Optimal, 14));
    let empty = minimized_at(&arrays, &[], &[], 20.0, parallel).unwrap();
    assert_eq!(empty.outcome, Outcome::Optimal);

    let conflict = narrow(&apart().rows(), 20.0, parallel).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1]);
}

#[test]
fn multi_worker_solve_classifies_work_budget_and_conflict_limits() {
    // 10 squares of size 10x10 packed into [0, 30) x [0, 30) with pairwise
    // 4-way big-M non-overlap binaries (mirroring the lowering's 2D
    // disjunctive rows): the LP relaxation is trivially feasible at (0, 0)
    // with each binary at 0.25, while total area 1000 > 900 makes every
    // integer assignment infeasible and forces branching on both 1 and 4
    // workers.
    let n = 10usize;
    let size = 10i64;
    let max_coord = 20i64;
    let big_m = 1000i64;
    let pairs = n * (n - 1) / 2;
    let binaries = 4 * pairs;
    let cols = 2 * n + binaries;
    let mut spec = Vec::new();
    for i in 0..n {
        let x = (2 * i) as i32;
        let y = (2 * i + 1) as i32;
        spec.push((vec![(x, 1)], Some(0), Some(max_coord)));
        spec.push((vec![(y, 1)], Some(0), Some(max_coord)));
    }
    let mut b = (2 * n) as i32;
    for i in 0..n {
        let xi = (2 * i) as i32;
        let yi = (2 * i + 1) as i32;
        for j in (i + 1)..n {
            let xj = (2 * j) as i32;
            let yj = (2 * j + 1) as i32;
            let (bl, br, bb, ba) = (b, b + 1, b + 2, b + 3);
            spec.push((vec![(bl, 1), (br, 1), (bb, 1), (ba, 1)], Some(1), None));
            spec.push((
                vec![(xj, 1), (xi, -1), (bl, -big_m)],
                Some(size - big_m),
                None,
            ));
            spec.push((
                vec![(xi, 1), (xj, -1), (br, -big_m)],
                Some(size - big_m),
                None,
            ));
            spec.push((
                vec![(yj, 1), (yi, -1), (bb, -big_m)],
                Some(size - big_m),
                None,
            ));
            spec.push((
                vec![(yi, 1), (yj, -1), (ba, -big_m)],
                Some(size - big_m),
                None,
            ));
            b += 4;
        }
    }
    let refs: Vec<Row<'_>> = spec
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let arrays = rows(&refs, cols, binaries);
    let obj: Vec<(i32, i64)> = (0..(2 * n)).map(|i| (i as i32, 1i64)).collect();

    // 1. Tight work limit below budget with a small conflict cap: in
    //    multi-worker mode OR-Tools enforces `max_number_of_conflicts` per
    //    internal search while other portfolio subsolvers keep running until
    //    `max_deterministic_time` expires. Classification compares elapsed
    //    work against `limit.work`, so exhausting work reports `WorkLimit`
    //    (not `ConflictLimit`) even when worker 0's conflicts reach the cap.
    let work_tight = SolveLimits {
        work: 0.05,
        conflicts: 5,
        workers: 4,
    };
    let res = solved_at(&arrays, &[&obj], &[], &[], 20.0, work_tight).unwrap();
    assert_eq!(res.outcome, Outcome::WorkLimit, "{res:?}");
    assert!(res.work >= work_tight.work, "{res:?}");

    // 2. Tight budget below work limit with the same small conflict cap ->
    //    `Budget` (not `ConflictLimit` or `WorkLimit`).
    let budget_tight = SolveLimits {
        work: WORK_LIMIT,
        conflicts: 5,
        workers: 4,
    };
    let res = solved_at(&arrays, &[&obj], &[], &[], 0.05, budget_tight).unwrap();
    assert_eq!(res.outcome, Outcome::Budget, "{res:?}");
    assert!(res.work >= 0.05, "{res:?}");

    // 3. Single-worker tight conflict cap with ample work and budget (< work)
    //    stops short of `limit.work` -> `ConflictLimit` (not `Budget`).
    let conflict_tight = SolveLimits {
        work: 10.0,
        conflicts: 5,
        workers: 1,
    };
    let res = solved_at(&arrays, &[&obj], &[], &[], 5.0, conflict_tight).unwrap();
    assert_eq!(res.outcome, Outcome::ConflictLimit, "{res:?}");
    assert!(res.work < 5.0, "{res:?}");
}

#[test]
fn a_hint_gives_the_same_optimum() {
    // 3<=x<=10 and y>=x+2 imply y>=5. The witness (3,5) attains
    // that lower bound. Hints (10,20) and (3,5) are both feasible;
    // even the worse one must leave the optimum unchanged.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(3), Some(10)),
            (&[(1, 1), (0, -1)], Some(2), None),
        ],
        2,
        0,
    );
    for hint in [&[][..], &[10, 20], &[3, 5]] {
        let solution = minimized(&arrays, &[(1, 1)], hint, 20.0).unwrap();
        assert_eq!(solution.outcome, Outcome::Optimal, "{hint:?}");
        assert_eq!(solution.objective, 5, "{hint:?}");
        assert_eq!(solution.point, [3, 5], "{hint:?}");
    }
}

#[test]
fn arrays_that_disagree_are_refused() {
    let arrays = apart();
    let rows = Rows {
        lower: &arrays.lower[..1],
        ..arrays.rows()
    };
    let objective = Objective {
        columns: &[],
        costs: &[],
    };
    let message = failed(minimize(&rows, &objective, &[], 20.0, SolveLimits::DEFAULT));
    assert!(message.contains("different numbers of rows"), "{message}");
    let message = failed(minimized(&arrays, &[(5, 1)], &[], 20.0));
    assert!(message.contains("has no column 5"), "{message}");
}

/// The solver's message where `found` failed, and a panic where it didn't.
fn failed<T: fmt::Debug>(found: Result<T, Fault>) -> String {
    match found {
        Err(Fault::Failed(message)) => message,
        other => panic!("not a failure of the solver's: {other:?}"),
    }
}

#[test]
fn levels_that_disagree_are_refused() {
    // An objective's starts that don't cover its columns.
    let arrays = apart();
    let levels = Levels {
        lead_starts: &[0, 2],
        lead_columns: &[0],
        lead_costs: &[1],
        ties: &[],
        before_starts: &[0],
        before: &[],
        after_starts: &[0],
        after: &[],
    };
    let message = failed(solve(&arrays.rows(), &levels, 20.0, SolveLimits::DEFAULT));
    assert!(!message.is_empty());
}

#[test]
fn a_narrowing_of_a_row_without_terms_is_refused() {
    let arrays = rows(&[(&[(0, 1)], Some(0), None), (&[], Some(1), None)], 1, 0);
    let message = failed(narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT));
    assert!(!message.is_empty());
}

unsafe extern "C" {
    /// cpsat_c_testing.cc's: whether every allocation of the C++ through
    /// operator new fails, its throwing forms raising std::bad_alloc.
    fn LedareCpsatTestingFailAllocations(fail: bool);
}

/// What `call` gives while every allocation of the solver's C++ through
/// operator new fails.
fn without_memory<T>(call: impl FnOnce() -> T) -> T {
    // SAFETY: the flag is the test allocator's alone, and the tests run on
    // one thread.
    unsafe { LedareCpsatTestingFailAllocations(true) };
    let found = call();
    // SAFETY: as above.
    unsafe { LedareCpsatTestingFailAllocations(false) };
    found
}

const OUT_OF_MEMORY: &str = "the solver's C++ ran out of memory";

#[test]
fn no_exception_of_the_cs_leaves_a_call() {
    // Each call's C++ raises std::bad_alloc at its first allocation, in
    // building the rows, and in a failure, in writing its message: each
    // answers that it raised, and the solver answers as before after it.
    let arrays = apart();
    let raised = Fault::Raised(OUT_OF_MEMORY.to_string());
    assert_eq!(
        without_memory(|| minimized(&arrays, &[(0, 1)], &[], 20.0)).err(),
        Some(raised.clone())
    );
    assert_eq!(
        without_memory(|| minimized(&arrays, &[(5, 1)], &[], 20.0)).err(),
        Some(raised.clone())
    );
    assert_eq!(
        without_memory(|| solved(&arrays, &[&[(0, 1)]], &[0, 1], &[], 20.0)).err(),
        Some(raised.clone())
    );
    assert_eq!(
        without_memory(|| narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT)).err(),
        Some(raised)
    );
    assert_eq!(
        minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap().outcome,
        Outcome::Infeasible
    );
    assert_eq!(
        narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT)
            .unwrap()
            .rows,
        [0, 1]
    );
}

#[test]
fn an_answer_that_holds_nothing_allocates_nothing() {
    // No rows, no columns and no budget: minimize and narrow answer without
    // allocating, the answer an empty result with no owner, minimize's that
    // its budget is gone and narrow's that rows hold, as no rows do. Solve's C++
    // allocates its levels' work before it reads the budget, so it raises
    // there, and answers once allocations succeed again.
    let arrays = rows(&[], 0, 0);
    let solution = without_memory(|| minimized(&arrays, &[], &[], 0.0)).unwrap();
    assert_eq!(
        (solution.outcome, solution.point.len()),
        (Outcome::Budget, 0)
    );
    let conflict = without_memory(|| narrow(&arrays.rows(), 0.0, SolveLimits::DEFAULT)).unwrap();
    assert_eq!(
        (conflict.outcome, conflict.rows.len()),
        (Outcome::Optimal, 0)
    );
    assert_eq!(
        without_memory(|| solved(&arrays, &[&[]], &[], &[], 0.0)).err(),
        Some(Fault::Raised(OUT_OF_MEMORY.to_string()))
    );
    let solved = solved(&arrays, &[&[]], &[], &[], 0.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Budget);
}

#[test]
fn a_row_that_could_overflow_at_the_box_is_refused() {
    let arrays = rows(&[(&[(0, 1 << 40)], Some(0), None)], 1, 0);
    let message = failed(minimized(&arrays, &[(0, 1)], &[], 20.0));
    assert!(message.contains("overflow"), "{message}");
}

#[test]
fn a_model_whose_search_climbed_a_domain_solves_at_once() {
    // x0 - x1 >= 118 and x0 + x1 = 0 among five free columns, which
    // presolve's affine relations solve at once, as a solve and as a
    // narrowing's (third_party/ortools/README.md).
    let arrays = rows(
        &[
            (&[(0, 1), (1, -1)], Some(118), None),
            (&[(1, 1), (0, 1)], Some(0), Some(0)),
        ],
        5,
        0,
    );
    let solution = minimized(&arrays, &[], &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    assert!(solution.work < 0.01);
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Optimal);
    assert!(conflict.work < 0.01);
}

#[test]
fn the_same_model_gives_the_same_point_and_work() {
    // One worker and a fixed seed: the point among the optima is the same
    // every time, as is its work.
    let arrays = rows(
        &[
            (&[(0, 1), (1, 1)], Some(10), None),
            (&[(0, 1)], Some(0), Some(10)),
        ],
        2,
        0,
    );
    let found: Vec<Solution> = (0..3)
        .map(|_| minimized(&arrays, &[(0, 1), (1, 1)], &[], 20.0).unwrap())
        .collect();
    for solution in &found {
        assert_eq!(solution.point, [0, 10]);
        assert_eq!(solution.work.to_bits(), found[0].work.to_bits());
    }
}

#[test]
fn each_level_holds_the_optima_before_it() {
    // x + y >= 10, both from 0 to 10: x + y's least is 10 (at (0, 10)),
    // then breaking y's tie first moves (0, 10) to (10, 0), and the locked
    // optimum x + y = 10 fixes x = 10 with no third solve.
    let arrays = rows(
        &[
            (&[(0, 1), (1, 1)], Some(10), None),
            (&[(0, 1)], Some(0), Some(10)),
            (&[(1, 1)], Some(0), Some(10)),
        ],
        2,
        0,
    );
    let solved = solved(&arrays, &[&[(0, 1), (1, 1)]], &[1, 0], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Optimal);
    assert_eq!(solved.optima, [10]);
    assert_eq!(solved.point, [10, 0]);
    // The lead, then y's tie: y = 0 and x + y = 10 settle x = 10.
    assert_eq!(solved.solves, 2);
}

#[test]
fn the_first_level_that_cant_hold_is_infeasible() {
    let solved = solved(&apart(), &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!((solved.outcome, solved.level), (Outcome::Infeasible, 0));
}

#[test]
fn a_row_bound_less_the_fixed_columns_doesnt_wrap() {
    // x = 5, y from 0 to 10, x + y >= INT64_MIN + 1.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(5), Some(5)),
            (&[(1, 1)], Some(0), Some(10)),
            (&[(0, 1), (1, 1)], Some(i64::MIN + 1), None),
        ],
        2,
        0,
    );
    let solved = solved(&arrays, &[&[]], &[1], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Optimal);
    assert_eq!(solved.point, [5, 0]);
}

#[test]
fn a_row_without_bounds_settles_no_tie() {
    // Columns x, z, y: x = 0, z and y from 0 to 10, z + y >= 10, and x - y
    // and y - x each without bounds.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(0), Some(0)),
            (&[(1, 1)], Some(0), Some(10)),
            (&[(2, 1)], Some(0), Some(10)),
            (&[(1, 1), (2, 1)], Some(10), None),
            (&[(0, 1), (2, -1)], None, None),
            (&[(0, -1), (2, 1)], None, None),
        ],
        3,
        0,
    );
    let solved = solved(&arrays, &[&[]], &[2, 1], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Optimal);
    assert_eq!(solved.point, [0, 10, 0]);
}

#[test]
fn a_columns_coefficients_add_up_in_128_bits() {
    // x + 2^62 c four times = 5, c fixed at 0 by its column bounds: summing
    // c's duplicate coefficients in int128 avoids signed int64 overflow, and
    // c in [0, 0] propagates x = 5 before Lead 0 (0 CP-SAT solves when all
    // roots are singleton-fixed, and 1 solve with no tie solve when another
    // column remains open).
    let terms = [
        (0, 1),
        (1, 1 << 62),
        (1, 1 << 62),
        (1, 1 << 62),
        (1, 1 << 62),
    ];
    let mut arrays = rows(&[(&terms, Some(5), Some(5))], 2, 0);
    arrays.column_lower[1] = 0;
    arrays.column_upper[1] = 0;
    let found = solved(&arrays, &[&[]], &[0], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.point, [5, 0]);
    assert_eq!(found.solves, 0);

    let mut with_open = rows(
        &[(&terms, Some(5), Some(5)), (&[(2, 1)], Some(0), Some(10))],
        3,
        0,
    );
    with_open.column_lower[1] = 0;
    with_open.column_upper[1] = 0;
    let found = solved(&with_open, &[&[]], &[0], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.point[..2], [5, 0]);
    assert_eq!(found.solves, 1);
}

#[test]
fn an_unanchored_tie_is_a_fault_of_the_model() {
    // z appears in no row: its tie-break takes it to the box's bottom.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(0), None),
            (&[(1, 1), (0, -1)], Some(0), None),
        ],
        3,
        0,
    );
    let found = solved(&arrays, &[&[(1, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Unanchored);
    assert_eq!(found.point[..2], [0, 0]);
    assert!(found.point[2] < -BOX / 2);
    let found = solved(&arrays, &[&[(1, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
}

#[test]
fn a_determined_group_is_fixed_with_its_columns() {
    // x = 0, y, z, w in [1, 10], with y + z - w - x = 5, y - z + w - x = 5,
    // and -y + z + w - x = 5: the 3-term equalities uniquely determine
    // (y, z, w) = (5, 5, 5) once x = 0, so [0] genuinely determines [1, 2, 3]
    // per the contract, yet neither interval propagation nor 2-variable unit
    // affine elimination tightens [1, 10] and without the determined group a
    // tie-break solve must run for y. Because y = z = w = 5 > 0, this also
    // verifies that the determined group does not fire on an uninitialized
    // all-zeros point before Lead 0.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(0), Some(0)),
            (&[(1, 1)], Some(1), Some(10)),
            (&[(2, 1)], Some(1), Some(10)),
            (&[(3, 1)], Some(1), Some(10)),
            (&[(1, 1), (2, 1), (3, -1), (0, -1)], Some(5), Some(5)),
            (&[(1, 1), (2, -1), (3, 1), (0, -1)], Some(5), Some(5)),
            (&[(1, -1), (2, 1), (3, 1), (0, -1)], Some(5), Some(5)),
        ],
        4,
        0,
    );
    let without = solved(&arrays, &[&[]], &[1, 2, 3], &[], 20.0).unwrap();
    let with = solved(&arrays, &[&[]], &[1, 2, 3], &[(&[0], &[1, 2, 3])], 20.0).unwrap();
    assert_eq!(without.outcome, Outcome::Optimal);
    assert_eq!(without.point, [0, 5, 5, 5]);
    assert_eq!(without.solves, 2);
    assert_eq!(with.outcome, Outcome::Optimal);
    assert_eq!(with.point, [0, 5, 5, 5]);
    assert_eq!(with.solves, 1);
}

#[test]
fn big_m_rows_settle_coordinates_once_binaries_fix() {
    // x = 0, y and z in [0, 10], binaries b and c with b + c = 1, and big-M
    // rows y - x + 1000 b >= 10 and z - x + 1000 c >= 10. With an empty lead,
    // the lead witness sets one of (b, c) to 1 and the other to 0. Breaking
    // [b, y] vs [c, z] guarantees that one run actually executes a binary tie
    // solve that flips its binary from 1 to 0 and changes the witness; once
    // that binary fixes to 0, propagation through the 3-term big-M row settles
    // its coordinate at 10 and skips the coordinate tie solve (2 solves instead
    // of 3 on the flipped run, 1 instead of 2 on the other).
    let arrays = rows(
        &[
            (&[(0, 1)], Some(0), Some(0)),
            (&[(1, 1)], Some(0), Some(10)),
            (&[(2, 1)], Some(0), Some(10)),
            (&[(3, 1), (4, 1)], Some(1), Some(1)),
            (&[(1, 1), (0, -1), (3, 1000)], Some(10), None),
            (&[(2, 1), (0, -1), (4, 1000)], Some(10), None),
        ],
        5,
        2,
    );
    let run_b = solved(&arrays, &[&[]], &[3, 1], &[], 20.0).unwrap();
    let run_c = solved(&arrays, &[&[]], &[4, 2], &[], 20.0).unwrap();
    assert_eq!(run_b.outcome, Outcome::Optimal);
    assert_eq!(run_b.point[0], 0);
    assert_eq!(run_b.point[1], 10);
    assert_eq!(run_b.point[3], 0);
    assert_eq!(run_b.point[4], 1);
    assert_eq!(run_c.outcome, Outcome::Optimal);
    assert_eq!(run_c.point[0], 0);
    assert_eq!(run_c.point[2], 10);
    assert_eq!(run_c.point[3], 1);
    assert_eq!(run_c.point[4], 0);
    assert_eq!(run_b.solves.min(run_c.solves), 1);
    assert_eq!(run_b.solves.max(run_c.solves), 2);
}

#[test]
fn non_unit_coefficients_round_inward_for_both_signs() {
    // Exercise all eight (bound side x coefficient sign x numerator sign)
    // cases with non-unit coefficients, with every rounded bound strictly
    // necessary to skip its tie-break solve (all columns in [-10, 10]):
    //   0:  2a >=  5  -> a >=  3   (lower, coeff > 0, rem > 0)
    //   1:  2b >= -5  -> b >= -2   (lower, coeff > 0, rem < 0)
    //   2: -2c <= -5  -> c >=  3   (upper, coeff < 0, rem > 0)
    //   3: -2d <=  5  -> d >= -2   (upper, coeff < 0, rem < 0)
    //   4: -2e >= -5  -> e <=  2   (lower, coeff < 0, rem > 0) -> ne >= -2
    //   5: -2f >=  5  -> f <= -3   (lower, coeff < 0, rem < 0) -> nf >=  3
    //   6:  2g <=  5  -> g <=  2   (upper, coeff > 0, rem > 0) -> ng >= -2
    //   7:  2h <= -5  -> h <= -3   (upper, coeff > 0, rem < 0) -> nh >=  3
    // Columns 8..12 negate 4..8 so each upper bound on 4..8 is the sole source
    // of the lower bound on its tie column.
    let mut arrays = rows(
        &[
            (&[(0, 2)], Some(5), None),
            (&[(1, 2)], Some(-5), None),
            (&[(2, -2)], None, Some(-5)),
            (&[(3, -2)], None, Some(5)),
            (&[(4, -2)], Some(-5), None),
            (&[(5, -2)], Some(5), None),
            (&[(6, 2)], None, Some(5)),
            (&[(7, 2)], None, Some(-5)),
            (&[(4, 1), (8, 1)], Some(0), Some(0)),
            (&[(5, 1), (9, 1)], Some(0), Some(0)),
            (&[(6, 1), (10, 1)], Some(0), Some(0)),
            (&[(7, 1), (11, 1)], Some(0), Some(0)),
        ],
        12,
        0,
    );
    for c in 0..12 {
        arrays.column_lower[c] = -10;
        arrays.column_upper[c] = 10;
    }
    let lead = [
        (0, 1),
        (1, 1),
        (2, 1),
        (3, 1),
        (4, -1),
        (5, -1),
        (6, -1),
        (7, -1),
    ];
    let expected = [3, -2, 3, -2, 2, -3, 2, -3, -2, 3, -2, 3];
    // Run each tie on its own so the locked lead equality can't fix a later
    // tie once the earlier seven are fixed; every single rounded bound is
    // strictly necessary to skip its own tie solve.
    for tie in [0, 1, 2, 3, 8, 9, 10, 11] {
        let exact = solved(&arrays, &[&lead], &[tie], &[], 20.0).unwrap();
        assert_eq!(exact.outcome, Outcome::Optimal);
        assert_eq!(exact.point, expected);
        assert_eq!(exact.solves, 1, "tie {tie} was not settled by propagation");
    }
    let all = solved(&arrays, &[&lead], &[0, 1, 2, 3, 8, 9, 10, 11], &[], 20.0).unwrap();
    assert_eq!(all.outcome, Outcome::Optimal);
    assert_eq!(all.point, expected);
    assert_eq!(all.solves, 1);

    // Soundness check for negative-numerator ceiling and positive-numerator
    // floor: neither 2x >= -5 nor -2y >= -5 may over-tighten past -2 or 2.
    let mut sound = rows(
        &[
            (&[(0, 2)], Some(-5), None),
            (&[(0, 1), (1, 1)], Some(-3), Some(-3)),
            (&[(2, -2)], Some(-5), None),
            (&[(2, 1), (3, 1)], Some(3), Some(3)),
            (&[(2, 1), (4, 1)], Some(0), Some(0)),
        ],
        5,
        0,
    );
    sound.column_lower = vec![-10, -2, -10, 1, -10];
    sound.column_upper = vec![10, -1, 10, 2, 10];
    let check_x = solved(&sound, &[&[]], &[0, 4], &[], 20.0).unwrap();
    assert_eq!(check_x.outcome, Outcome::Optimal);
    assert_eq!(check_x.point, [-2, -1, 2, 1, -2]);
    let check_y = solved(&sound, &[&[]], &[1, 2], &[], 20.0).unwrap();
    assert_eq!(check_y.outcome, Outcome::Optimal);
    assert_eq!(check_y.point, [-1, -2, 1, 2, -1]);
}

#[test]
fn creeping_parallel_bounds_terminate_and_stay_exact() {
    // 10^9 x - (10^9 - 1) y >= 0 and 10^9 y - (10^9 - 1) x >= 0 tighten
    // across [-2^31, 2^31] by ~2 units per pass; the global propagation step
    // budget stops propagation promptly while CP-SAT still finds the exact
    // minimum.
    let arrays = rows(
        &[
            (&[(0, 1_000_000_000), (1, -999_999_999)], Some(0), None),
            (&[(1, 1_000_000_000), (0, -999_999_999)], Some(0), None),
            (&[(0, 1)], Some(0), Some(100)),
            (&[(1, 1)], Some(0), Some(100)),
        ],
        2,
        0,
    );
    let top = solved(&arrays, &[&[(0, -1), (1, -1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(top.outcome, Outcome::Optimal);
    assert_eq!(top.point, [100, 100]);
    // Now start from an interior-free tie where x and y are bounded below only
    // by the creeping pair over the full box: propagation stops at the budget
    // and CP-SAT still proves x = 0, y = 0.
    let unbounded_below = rows(
        &[
            (&[(0, 1_000_000_000), (1, -999_999_999)], Some(0), None),
            (&[(1, 1_000_000_000), (0, -999_999_999)], Some(0), None),
            (&[(0, 1)], None, Some(100)),
            (&[(1, 1)], None, Some(100)),
        ],
        2,
        0,
    );
    let max_x = solved(&unbounded_below, &[&[(0, -1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(max_x.outcome, Outcome::Optimal);
    assert_eq!(max_x.point, [100, 100]);
    let min_zero = solved(&unbounded_below, &[&[]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(min_zero.outcome, Outcome::Optimal);
    assert_eq!(min_zero.point, [0, 0]);
}

#[test]
fn repeated_tightening_on_a_high_degree_column_stays_bounded() {
    // n two-term rows x - y >= 1 through x - y >= n in ascending order with
    // x in [0, n] and y in [0, 1]: each row tightens x and scans its n-entry
    // adjacency list (with step_limit = 1024 * (3n + 1) < n^2 for n = 4,000),
    // so charging adjacency scans to the propagation step budget stops
    // propagation before reaching n and falls back to CP-SAT for the tie solve
    // (2 solves, since deduplication leaves the single 2-term inequality
    // x - y >= n open in BuildForSolve). Without adjacency charging,
    // propagation would scan all n^2 entries, reach x = n and y = 0, and
    // settle both before CP-SAT (0 solves).
    let n: i64 = 4_000;
    let mut owned: Vec<OwnedRow> = Vec::with_capacity(n as usize);
    for k in 1..=n {
        owned.push((vec![(0, 1), (1, -1)], Some(k), None));
    }
    let refs: Vec<Row<'_>> = owned
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let mut arrays = rows(&refs, 2, 1);
    arrays.column_lower[0] = 0;
    arrays.column_upper[0] = n;
    let result = solved(&arrays, &[&[]], &[0], &[], 20.0).unwrap();
    assert_eq!(result.outcome, Outcome::Optimal);
    assert_eq!(result.point, [n, 0]);
    assert_eq!(result.solves, 2);
}

#[test]
fn propagation_cutoff_allows_later_locked_lead_to_settle_queued_chain() {
    // Exhaust pre-lead propagation on 4,000 high-degree rows `x - y >= 1..=n`
    // while an independent 7-row binary chain `y0 >= y1 >= ... >= y6 >= z` is
    // still queued behind them. Clearing `in_queue_` when discarding rows at
    // the cutoff ensures that locking Lead 0 (`min -z`, setting `z = 1`) under
    // `AddRow`'s renewed budget propagates all the way to `y0 = 1`, skipping
    // Lead 1 (`min y0`) in 0 extra CP-SAT solves (longer than BuildForSolve's
    // 4 substitution passes, so the chain cannot fold inside BuildForSolve).
    let n: i64 = 4_000;
    let mut owned: Vec<OwnedRow> = Vec::with_capacity(n as usize + 7);
    for k in 1..=n {
        owned.push((vec![(0, 1), (1, -1)], Some(k), None));
    }
    // Columns: 0 = x in [0, n], 1 = y in [0, 1], 2..=8 = y0..=y6, 9 = z.
    for col in 2..9_i32 {
        owned.push((vec![(col, 1), (col + 1, -1)], Some(0), None));
    }
    let refs: Vec<Row<'_>> = owned
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let mut arrays = rows(&refs, 10, 9);
    arrays.column_lower[0] = 0;
    arrays.column_upper[0] = n;
    let result = solved(&arrays, &[&[(9, -1)], &[(2, 1)]], &[], &[], 20.0).unwrap();
    assert_eq!(result.outcome, Outcome::Optimal);
    assert_eq!(result.optima, [-1, 1]);
    assert_eq!(result.solves, 1);
    assert_eq!(result.point, [n, 0, 1, 1, 1, 1, 1, 1, 1, 1]);
}

#[test]
fn opposite_sign_inequalities_merge_into_equality_or_infeasibility() {
    // Contradiction: x - y >= 5 and y - x >= -3 (i.e. x - y <= 3) merge to
    // 5 <= x - y <= 3, proven infeasible before invoking CP-SAT.
    let conflict = rows(
        &[
            (&[(0, 1), (1, -1)], Some(5), None),
            (&[(1, 1), (0, -1)], Some(-3), None),
        ],
        2,
        0,
    );
    let found = solved(&conflict, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    // Opposite-sign inequalities x - y >= 5 and y - x >= -5 merge into the
    // exact equality x - y == 5, which combines with x + y == 25 via 2-var
    // elimination to fix x = 15, y = 10 without invoking CP-SAT.
    let merged = rows(
        &[
            (&[(0, 1), (1, -1)], Some(5), None),
            (&[(1, 1), (0, -1)], Some(-5), None),
            (&[(0, 1), (1, 1)], Some(25), Some(25)),
        ],
        2,
        0,
    );
    let found = solved(&merged, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [15]);
    assert_eq!(found.point, [15, 10]);
    assert_eq!((found.solves, found.work), (0, 0.0));
}

#[test]
fn duplicate_rows_intersect_bounds_and_prune_redundant_rows() {
    // Overlapping duplicates on x + y (including negated form) intersect to
    // [7, 9], while redundant rows over x, y in [3, 10] drop cleanly.
    let arrays = rows(
        &[
            (&[(0, 1)], Some(3), Some(10)),
            (&[(1, 1)], Some(3), Some(10)),
            (&[(0, 1), (1, 1)], Some(4), None),
            (&[(0, 1), (1, 1)], Some(7), Some(12)),
            (&[(0, -1), (1, -1)], Some(-9), None),
            // Redundant over x, y in [3, 10]: x + y in [6, 20], x - y in [-7, 7].
            (&[(0, 1), (1, -1)], Some(-10), Some(10)),
            (&[(0, 2), (1, 3)], Some(10), Some(60)),
        ],
        2,
        0,
    );
    let found = solved(&arrays, &[&[(0, 1), (1, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [7]);
    assert_eq!(found.point, [3, 4]);

    // Contradictory duplicate bounds on the same term vector: 10 <= x + y <= 9.
    let empty = rows(
        &[
            (&[(0, 1), (1, 1)], Some(10), None),
            (&[(0, -1), (1, -1)], Some(-9), None),
        ],
        2,
        0,
    );
    let found = solved(&empty, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );
}

#[test]
fn two_variable_unit_affine_elimination_handles_signs_chains_domains_and_infeasibility() {
    // Multi-hop chain mixing +1 shifts and -1 reflections:
    // x1 = x0 + 5, x2 = -x1 + 30 = -x0 + 25, x3 = x2 - 3 = -x0 + 22,
    // x0 in [0, 20], x3 >= 10 => x0 <= 12; minimizing -x0 gives (12, 17, 13, 10).
    let chain = rows(
        &[
            (&[(0, 1)], Some(0), Some(20)),
            (&[(1, 1), (0, -1)], Some(5), Some(5)),
            (&[(2, 1), (1, 1)], Some(30), Some(30)),
            (&[(3, 1), (2, -1)], Some(-3), Some(-3)),
            (&[(3, 1)], Some(10), None),
        ],
        4,
        0,
    );
    let found = solved(&chain, &[&[(0, -1)]], &[0, 1, 2, 3], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [-12]);
    assert_eq!(found.point, [12, 17, 13, 10]);

    // Binary b in [0, 1] coupled with free coordinate x via x - b = 7:
    // domain intersection restricts x to [7, 8].
    let coupled = rows(&[(&[(0, 1), (1, -1)], Some(7), Some(7))], 2, 1);
    let lo = solved(&coupled, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(lo.outcome, Outcome::Optimal);
    assert_eq!(lo.point, [7, 0]);
    let hi = solved(&coupled, &[&[(0, -1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(hi.outcome, Outcome::Optimal);
    assert_eq!(hi.point, [8, 1]);

    // Infeasible domain intersections (+1 shift and -1 reflection).
    let bad_shift = rows(
        &[
            (&[(0, 1)], Some(0), Some(5)),
            (&[(1, 1)], Some(0), Some(5)),
            (&[(0, 1), (1, -1)], Some(6), Some(6)),
        ],
        2,
        0,
    );
    let found = solved(&bad_shift, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.solves, found.work),
        (Outcome::Infeasible, 0, 0.0)
    );

    let bad_reflect = rows(
        &[
            (&[(0, 1)], Some(0), Some(5)),
            (&[(1, 1)], Some(0), Some(5)),
            (&[(0, 1), (1, 1)], Some(11), Some(11)),
        ],
        2,
        0,
    );
    let found = solved(&bad_reflect, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.solves, found.work),
        (Outcome::Infeasible, 0, 0.0)
    );

    // Odd parity infeasibility: x + y = 1 and x - y = 0 (and negative rhs -1).
    for rhs in [1, -1] {
        let odd = rows(
            &[
                (&[(0, 1), (1, 1)], Some(rhs), Some(rhs)),
                (&[(0, 1), (1, -1)], Some(0), Some(0)),
            ],
            2,
            0,
        );
        let found = solved(&odd, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
        assert_eq!(
            (found.outcome, found.solves, found.work),
            (Outcome::Infeasible, 0, 0.0),
            "rhs={rhs}"
        );
    }

    // Non-divisible scaled 2-variable unit equalities: 2x + 2y = 3 and 2x - 2y = -3.
    for (sign, rhs) in [(2, 3), (-2, -3)] {
        let indiv = rows(&[(&[(0, 2), (1, sign)], Some(rhs), Some(rhs))], 2, 0);
        let found = solved(&indiv, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
        assert_eq!(
            (found.outcome, found.solves, found.work),
            (Outcome::Infeasible, 0, 0.0),
            "sign={sign}, rhs={rhs}"
        );
    }

    // Same-root cycle contradiction: x - y = 1, y - z = 1, x - z = 3.
    let cycle = rows(
        &[
            (&[(0, 1), (1, -1)], Some(1), Some(1)),
            (&[(1, 1), (2, -1)], Some(1), Some(1)),
            (&[(0, 1), (2, -1)], Some(3), Some(3)),
        ],
        3,
        0,
    );
    let found = solved(&cycle, &[&[(0, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.solves, found.work),
        (Outcome::Infeasible, 0, 0.0)
    );
}

#[test]
fn affine_elimination_objective_cancellation_overflow_fallback_and_unanchored_alias() {
    // Objective cancellation on Lead 0 (!hinted): x - y == 5 makes Lead 0
    // (x - y) constant 5 while x + z >= 10 still requires CP-SAT to prove
    // feasibility and produce a valid witness.
    let cancel_lead0 = rows(
        &[
            (&[(0, 1), (1, -1)], Some(5), Some(5)),
            (&[(0, 1), (2, 1)], Some(10), None),
            (&[(1, 1)], Some(0), Some(10)),
            (&[(2, 1)], Some(0), Some(10)),
        ],
        3,
        0,
    );
    let found = solved(&cancel_lead0, &[&[(0, 1), (1, -1)]], &[1, 2], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [5]);
    assert_eq!(found.point, [5, 0, 5]);

    // Objective cancellation on Lead 1 (hinted): Lead 0 minimizes z (giving
    // z = 0, y = 4, x = 9), then Lead 1 (x - y) cancels to constant 5 in
    // BuildForSolve and is accepted directly with 0 additional CP-SAT solves.
    let cancel_lead1 = rows(
        &[
            (&[(0, 1), (1, -1)], Some(5), Some(5)),
            (&[(1, 1), (2, 1)], Some(4), None),
            (&[(1, 1)], Some(0), Some(10)),
            (&[(2, 1)], Some(0), Some(10)),
        ],
        3,
        0,
    );
    let found = solved(
        &cancel_lead1,
        &[&[(2, 1)], &[(0, 1), (1, -1)]],
        &[],
        &[],
        20.0,
    )
    .unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [0, 5]);
    assert_eq!(found.point[0] - found.point[1], 5);
    assert_eq!(found.point[2], 0);
    assert_eq!(found.solves, 1);

    // Huge-coefficient overflow fallback: x0 in [2^40, 2^40 + 1], binaries x1,
    // x2 in [0, 1], x0 - x1 = 2^40, and 2^60 * x1 + x2 >= 1. The raw rows pass
    // ExceedsMostActivity (2^60 * 1 + 1 <= 2^62), but substituting
    // x1 = x0 - 2^40 produces activity 2^60 * 2^40 = 2^100 >> kMostActivity.
    // The safety guard falls back cleanly without elimination, never overflows
    // or fails ValidateCpModel, and returns the exact optimum.
    let base: i64 = 1_i64 << 40;
    let big: i64 = 1_i64 << 60;
    let mut overflow_row = rows(
        &[
            (&[(0, 1), (1, -1)], Some(base), Some(base)),
            (&[(1, big), (2, 1)], Some(1), None),
        ],
        3,
        2,
    );
    overflow_row.column_lower[0] = base;
    overflow_row.column_upper[0] = base + 1;
    let found = solved(&overflow_row, &[&[(1, 1), (2, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [1]);
    assert_eq!(found.point, [base, 0, 1]);

    // Same overflow fallback triggered by the substituted objective itself.
    let found_obj = solved(&overflow_row, &[&[(1, big), (2, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(found_obj.outcome, Outcome::Optimal);
    assert_eq!(found_obj.optima, [1]);
    assert_eq!(found_obj.point, [base, 0, 1]);

    // Exact OR-Tools validator boundary (2^62 vs 2^62 - 1): x in [3, 4],
    // b in [0, 1], x - b = 3, minimize 2^60 * b. The original objective has
    // activity 2^60 <= 2^62 - 1, while eliminating b produces 2^60 * x whose
    // positive activity reaches exactly 4 * 2^60 = 2^62 and fails CP-SAT
    // validation. The validator-compatible activity guard falls back cleanly.
    let mut exact_obj_boundary = rows(&[(&[(0, 1), (1, -1)], Some(3), Some(3))], 2, 1);
    exact_obj_boundary.column_lower[0] = 3;
    exact_obj_boundary.column_upper[0] = 4;
    let found_exact_obj = solved(&exact_obj_boundary, &[&[(1, big)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(found_exact_obj.outcome, Outcome::Optimal);
    assert_eq!(found_exact_obj.optima, [0]);
    assert_eq!(found_exact_obj.point, [3, 0]);

    // Same exact 2^62 boundary on a surviving row: x in [3, 4], b, c in [0, 1],
    // x - b = 3, (2^60 - 1) * b + 4 * c >= 4. Substituting b = x - 3 yields
    // (2^60 - 1) * x + 4 * c >= 3 * 2^60 + 1 with positive activity exactly
    // 4 * (2^60 - 1) + 4 = 2^62, which must also fall back without elimination.
    let mut exact_row_boundary = rows(
        &[
            (&[(0, 1), (1, -1)], Some(3), Some(3)),
            (&[(1, big - 1), (2, 4)], Some(4), None),
        ],
        3,
        2,
    );
    exact_row_boundary.column_lower[0] = 3;
    exact_row_boundary.column_upper[0] = 4;
    let found_exact_row = solved(
        &exact_row_boundary,
        &[&[(1, 1), (2, 1)]],
        &[0, 1, 2],
        &[],
        20.0,
    )
    .unwrap();
    assert_eq!(found_exact_row.outcome, Outcome::Optimal);
    assert_eq!(found_exact_row.optima, [1]);
    assert_eq!(found_exact_row.point, [3, 0, 1]);

    // Opposite-sign terms with combined unsigned magnitude 2^62 (2^61 * x -
    // 2^61 * y on binaries) stay within OR-Tools's separate [-2^62 + 1,
    // 2^62 - 1] positive/negative activity limits and must remain accepted.
    let half_max: i64 = 1_i64 << 61;
    let balanced_signs = rows(
        &[
            (&[(0, 1), (1, 1)], Some(1), None),
            (&[(0, half_max), (1, -half_max)], Some(0), None),
        ],
        2,
        2,
    );
    let found_balanced = solved(
        &balanced_signs,
        &[&[(0, half_max), (1, -half_max)]],
        &[0, 1],
        &[],
        20.0,
    )
    .unwrap();
    assert_eq!(found_balanced.outcome, Outcome::Optimal);
    assert_eq!(found_balanced.optima, [0]);
    assert_eq!(found_balanced.point, [1, 1]);

    // Unanchored detection on an eliminated alias (both +1 shift and -1
    // reflection): only the eliminated column y (col 1) is in ties.
    for (sign, rhs) in [(-1, 5), (1, 5)] {
        let alias = rows(&[(&[(1, 1), (0, sign)], Some(rhs), Some(rhs))], 2, 0);
        let found = solved(&alias, &[&[]], &[1], &[], 20.0).unwrap();
        assert_eq!(found.outcome, Outcome::Unanchored, "sign={sign}");
        assert!(found.point[1] < -BOX / 2, "sign={sign}, {:?}", found.point);
    }
}

#[test]
fn pre_lead_and_cross_lead_settled_propagation() {
    // Empty row 0 >= 1 and 0 <= -1, crossed column bounds, crossed row bounds,
    // and propagated contradiction are all caught before Lead 0 in 0 solves.
    let empty_lo = rows(&[(&[(0, 1)], Some(0), None), (&[], Some(1), None)], 1, 0);
    let found = solved(&empty_lo, &[&[(0, 1)]], &[0], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    let empty_hi = rows(&[(&[(0, 1)], Some(0), None), (&[], None, Some(-1))], 1, 0);
    let found = solved(&empty_hi, &[&[(0, 1)]], &[0], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    let mut crossed_col = rows(&[(&[(0, 1)], Some(0), None)], 1, 0);
    crossed_col.column_lower[0] = 5;
    crossed_col.column_upper[0] = 2;
    let found = solved(&crossed_col, &[&[(0, 1)]], &[0], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    let crossed_row = rows(&[(&[(0, 1)], Some(5), Some(2))], 1, 0);
    let found = solved(&crossed_row, &[&[(0, 1)]], &[0], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    let propagated_bad = rows(
        &[
            (&[(0, 1)], Some(5), None),
            (&[(1, 1), (0, -1)], Some(3), None),
            (&[(1, 1)], None, Some(7)),
        ],
        2,
        0,
    );
    let found = solved(&propagated_bad, &[&[(0, 1)]], &[0, 1], &[], 20.0).unwrap();
    assert_eq!(
        (found.outcome, found.level, found.solves, found.work),
        (Outcome::Infeasible, 0, 0, 0.0)
    );

    // An initially-ready determined group (empty `before`) must NOT fire on
    // the uninitialized all-zeros point before Lead 0 (y = z = w = 5 in [1, 10]).
    let empty_before = rows(
        &[
            (&[(0, 1)], Some(1), Some(10)),
            (&[(1, 1)], Some(1), Some(10)),
            (&[(2, 1)], Some(1), Some(10)),
            (&[(0, 1), (1, 1), (2, -1)], Some(5), Some(5)),
            (&[(0, 1), (1, -1), (2, 1)], Some(5), Some(5)),
            (&[(0, -1), (1, 1), (2, 1)], Some(5), Some(5)),
        ],
        3,
        0,
    );
    let found = solved(
        &empty_before,
        &[&[]],
        &[0, 1, 2],
        &[(&[], &[0, 1, 2])],
        20.0,
    )
    .unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.point, [5, 5, 5]);
    assert_eq!(found.solves, 1);

    // Cross-lead locking: Lead 0 minimizes b0 + b1 (optimum 0, fixing b0 = b1
    // = 0 via Settled::AddRow), which propagates b2 = 1 via b0 + b2 >= 1 and
    // skips Lead 1 (b2 + b0) completely because its proven lower bound equals
    // its value at Lead 0's point.
    let cross_lead = rows(
        &[
            (&[(0, 1)], Some(0), Some(10)),
            (&[(0, 1), (1, 10)], Some(2), None),
            (&[(1, 1), (3, 1)], Some(1), None),
        ],
        4,
        3,
    );
    let found = solved(
        &cross_lead,
        &[&[(1, 1), (2, 1)], &[(3, 1), (1, 1)]],
        &[1, 2, 3, 0],
        &[],
        20.0,
    )
    .unwrap();
    assert_eq!(found.outcome, Outcome::Optimal);
    assert_eq!(found.optima, [0, 1]);
    assert_eq!(found.point, [2, 0, 0, 1]);
    // Lead 0 runs CP-SAT (1 solve); Lead 1 is skipped by cross-lead Settled
    // (0 solves); b0, b1, b2 are fixed; coordinate tie 0 runs at most 1 solve
    // if Lead 0 returned x > 2.
    assert!(found.solves <= 2, "unexpected solves: {}", found.solves);
    // Verify Lead 1 itself took 0 solves by omitting ties.
    let leads_only = solved(
        &cross_lead,
        &[&[(1, 1), (2, 1)], &[(3, 1), (1, 1)]],
        &[],
        &[],
        20.0,
    )
    .unwrap();
    assert_eq!(leads_only.outcome, Outcome::Optimal);
    assert_eq!(leads_only.optima, [0, 1]);
    assert_eq!(leads_only.solves, 1);
}

#[test]
fn compact_binary_tie_batching_matches_sequential_lexicographic_order() {
    // 32 binaries total:
    // - b0..b7: constrained to 0 (settled/at lower bound before batching)
    // - b8..b10: b8 + b9 + b10 == 1 (tests that when an earlier open binary
    //   drops 1 -> 0, a later unfixed binary currently at 0 stays in the batch
    //   and is minimized lexicographically instead of flipping 0 -> 1 freely)
    // - b11..b14: fixed to 1 (must not consume weight slots in the 24-slot batch)
    // - b15..b31: 8 pairs (b_{15+2k} + b_{16+2k} == 1) plus b31 free >= 0.
    // Interleave duplicates of earlier binaries inside the tie list so the raw
    // tie run exceeds kTieRun = 24 while unique unfixed binaries fit in a
    // single compacted batch (<= 20 unique unfixed binaries).
    let mut spec: Vec<OwnedRow> = Vec::new();
    for b in 0..8 {
        spec.push((vec![(b, 1)], Some(0), Some(0)));
    }
    spec.push((vec![(8, 1), (9, 1), (10, 1)], Some(1), Some(1)));
    for b in 11..15 {
        spec.push((vec![(b, 1)], Some(1), Some(1)));
    }
    for k in 0..8 {
        let a = 15 + 2 * k;
        spec.push((vec![(a, 1), (a + 1, 1)], Some(1), Some(1)));
    }
    let refs: Vec<Row<'_>> = spec
        .iter()
        .map(|(t, lo, hi)| (t.as_slice(), *lo, *hi))
        .collect();
    let arrays = rows(&refs, 32, 32);

    // Test all three choices of leading binary for the 3-way group (8, 9, 10)
    // and verify that Lead 0's witness starts at [1, 0, 0] for one ordering,
    // guaranteeing the case where dropping the leading binary 1 -> 0 forces
    // lexicographic choice between two later open binaries starting at 0.
    let triples = [[8, 9, 10], [9, 10, 8], [10, 8, 9]];
    let lead0 = solved(&arrays, &[&[]], &[], &[], 20.0).unwrap();
    assert_eq!(lead0.outcome, Outcome::Optimal);
    assert!(
        triples.iter().any(|t| {
            [
                lead0.point[t[0] as usize],
                lead0.point[t[1] as usize],
                lead0.point[t[2] as usize],
            ] == [1, 0, 0]
        }),
        "Lead 0 witness {:?} did not start at [1, 0, 0] for any triple ordering",
        &lead0.point[8..=10]
    );

    for triple in triples {
        let mut ties: Vec<i32> = (0..8).collect();
        ties.extend_from_slice(&triple);
        // Fixed binaries and duplicates of `triple` interleaved before the pairs.
        ties.extend_from_slice(&[11, 12, triple[0], 13, 14, triple[1]]);
        for b in 15..32 {
            ties.push(b);
            if b % 3 == 0 {
                ties.push(b); // duplicate entry
            }
        }
        assert!(ties.len() > 35);

        let batched = solved(&arrays, &[&[]], &ties, &[], 20.0).unwrap();
        assert_eq!(batched.outcome, Outcome::Optimal);

        // Reference: solve every tie strictly one-by-one as sequential leads.
        let mut seq_owned: Vec<Vec<(i32, i64)>> = vec![vec![]];
        for &c in &ties {
            seq_owned.push(vec![(c, 1)]);
        }
        let seq_leads: Vec<&[(i32, i64)]> = seq_owned.iter().map(Vec::as_slice).collect();
        let sequential = solved(&arrays, &seq_leads, &[], &[], 20.0).unwrap();
        assert_eq!(sequential.outcome, Outcome::Optimal);
        assert_eq!(
            batched.point, sequential.point,
            "triple={triple:?}: batched tie order disagreed with sequential ties"
        );
        // Verify the 3-way group took (0, 0, 1) in `triple`'s order.
        assert_eq!(
            [
                batched.point[triple[0] as usize],
                batched.point[triple[1] as usize],
                batched.point[triple[2] as usize],
            ],
            [0, 0, 1],
            "triple={triple:?}"
        );
        // Compact batching fits all remaining unique unfixed binaries (at most
        // 20) into a single binary tie solve after Lead 0 (total solves <= 2).
        assert!(
            batched.solves <= 2,
            "triple={triple:?}: expected <= 2 solves with compact batching, got {}",
            batched.solves
        );
    }
}

#[test]
fn extreme_row_activity_is_rejected_without_int128_overflow() {
    // Five terms of magnitude 2^63 on a column with reach 2^62 - 2 would wrap
    // signed 128-bit arithmetic if accumulated before checking kMostActivity.
    // Assert Ledare's own row-validation error rather than a downstream CP-SAT
    // model-validation failure.
    let reach: i64 = (1_i64 << 62) - 2;
    let terms = [
        (0, i64::MIN),
        (0, i64::MIN),
        (0, i64::MIN),
        (0, i64::MIN),
        (0, i64::MIN),
    ];
    let mut arrays = rows(&[(&terms, Some(0), None)], 1, 0);
    arrays.column_lower[0] = -reach;
    arrays.column_upper[0] = reach;
    let message = failed(solved(&arrays, &[&[]], &[0], &[], 20.0));
    assert!(
        message.contains("row 0's terms could overflow at the box's corners"),
        "unexpected error: {message}"
    );
}

#[test]
fn the_budget_stops_at_a_level() {
    let arrays = rows(
        &[
            (&[(0, 1)], Some(0), Some(10)),
            (&[(1, 1)], Some(0), Some(10)),
        ],
        2,
        0,
    );
    let solved = solved(&arrays, &[&[(0, 1)]], &[1], &[], 0.0).unwrap();
    assert_eq!((solved.outcome, solved.level), (Outcome::Budget, 0));
}

#[test]
fn a_conflict_is_the_rows_each_needed() {
    // Apart from a group that holds: x >= 10, y >= x + 10, x + y = 20, and
    // a row that isn't needed.
    let arrays = rows(
        &[
            (&[(3, 1), (4, -1)], Some(0), None),
            (&[(0, 1)], Some(10), None),
            (&[(1, 1), (0, -1)], Some(10), None),
            (&[(1, 1)], Some(-100), None),
            (&[(0, 1), (1, 1)], Some(20), Some(20)),
        ],
        5,
        0,
    );
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [1, 2, 4]);
}

#[test]
fn a_narrowing_whose_trials_could_climb_a_domain_finishes() {
    let arrays = rows(
        &[
            (&[(0, 1), (1, -1)], Some(118), None),
            (&[(1, 1), (0, 1)], Some(0), Some(0)),
            (&[(0, 1), (2, 1)], Some(0), Some(0)),
            (&[(2, 1), (3, -1)], Some(0), None),
            (&[(3, 1), (4, -1)], Some(0), None),
            (&[(4, 1)], Some(0), None),
        ],
        5,
        0,
    );
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1, 2, 3, 4, 5]);
    assert!(conflict.work < 1.0);
}

#[test]
fn rows_that_hold_are_no_conflict() {
    let arrays = rows(&[(&[(0, 1)], Some(0), None)], 1, 0);
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Optimal);
}

#[test]
fn a_budget_that_is_gone_keeps_every_row() {
    let conflict = narrow(&apart().rows(), 0.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Budget);
    assert_eq!(conflict.rows, [0, 1]);
}

/// The parts' arrays (cpsat.h's `Parts`) of `levels`, each a level's
/// rows' parts, row by row, and its count of parts.
fn parts_arrays(levels: &[(&[&[i32]], i32)]) -> (Vec<i64>, Vec<i32>, Vec<i32>) {
    let (mut starts, mut parts, mut counts) = (Vec::new(), Vec::new(), Vec::new());
    for (rows, count) in levels {
        counts.push(*count);
        starts.push(parts.len() as i64);
        for row in *rows {
            parts.extend_from_slice(row);
            starts.push(parts.len() as i64);
        }
    }
    (starts, parts, counts)
}

/// Rows of three frames, 0, 1 and 2, and a row of none, whose two rows of
/// frame 2 can't hold with frame 0's: x >= 0 (0); y >= 0 and y <= 10 (1);
/// x - z >= 5 (0 and 2, as it reads both); z - x >= -2 (2); w >= 1 (none).
fn three_frames() -> Arrays {
    rows(
        &[
            (&[(0, 1)], Some(0), None),
            (&[(1, 1)], Some(0), None),
            (&[(1, 1)], None, Some(10)),
            (&[(0, 1), (2, -1)], Some(5), None),
            (&[(2, 1), (0, -1)], Some(-2), None),
            (&[(3, 1)], Some(1), None),
        ],
        4,
        0,
    )
}

const THREE_FRAMES: &[&[i32]] = &[&[0], &[1], &[1], &[0, 2], &[2], &[]];

#[test]
fn a_narrowing_by_parts_drops_the_frames_that_it_doesnt_need_first() {
    // The deletion filter over the frames drops frame 1, whose rows the
    // contradiction needs none of, and keeps 0 and 2, each needed: without
    // either, the rest hold. The rows' narrowing then runs on theirs, and
    // the row of no frame, and keeps the two rows that can't hold.
    let arrays = three_frames();
    let (starts, parts, counts) = parts_arrays(&[(THREE_FRAMES, 3)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&arrays.rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.kept, [vec![0, 2]]);
    assert_eq!(conflict.needed, [true]);
    assert_eq!(conflict.rows, [3, 4]);
    // The same call gives the same conflict, to the bits of its work.
    let again = narrow_by(&arrays.rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(again, conflict);
    assert_eq!(again.work.to_bits(), conflict.work.to_bits());
}

#[test]
fn a_narrowing_by_frames_and_items_narrows_each_level_in_turn() {
    // Items within the frames: the two rows of the contradiction are items
    // 0 and 1, frame 0's own row item 2, frame 1's two rows item 3. The
    // items' level reads the rows that the frames kept, so item 3 is of
    // none of them, and keeps 0 and 1, each needed; item 2 goes.
    let arrays = three_frames();
    let items: &[&[i32]] = &[&[2], &[3], &[3], &[0], &[1], &[]];
    let (starts, parts, counts) = parts_arrays(&[(THREE_FRAMES, 3), (items, 4)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&arrays.rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.kept, [vec![0, 2], vec![0, 1]]);
    assert_eq!(conflict.needed, [true, true]);
    assert_eq!(conflict.rows, [3, 4]);
}

#[test]
fn a_narrowing_by_parts_whose_budget_runs_out_keeps_the_parts_so_far() {
    // The budget gone before the first trial: every part kept, none shown
    // needed, and every row of them, the row of no part among them.
    let arrays = three_frames();
    let (starts, parts, counts) = parts_arrays(&[(THREE_FRAMES, 3)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&arrays.rows(), &given, 0.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Budget);
    assert_eq!(conflict.kept, [vec![0, 1, 2]]);
    assert_eq!(conflict.needed, [false]);
    assert_eq!(conflict.rows, [0, 1, 2, 3, 4, 5]);
}

#[test]
fn a_narrowing_whose_part_trials_all_stop_ends_their_level_and_narrows_rows() {
    // Forty parts of a row each, x_i >= 0, and `apart`'s two rows, which
    // can't hold, as part 40, at a work limit of 1e-9 units, at which every
    // solve stops (`each_call_stops_at_its_own_work_limit`; Sol's review of
    // #301): the level's trials stop at 32, the first, of every part
    // dropped, a candidate of no rows that needs no solve, its parts kept,
    // none shown needed, and the rows' narrowing still makes its solve,
    // which stops too, with every row; so 32 solves, not a trial for each
    // chunk of the filter and the budget spent.
    let mut written: Vec<OwnedRow> = (0..40).map(|c| (vec![(c, 1)], Some(0), None)).collect();
    written.push((vec![(40, 1), (41, -1)], Some(1), None));
    written.push((vec![(40, -1), (41, 1)], Some(1), None));
    let borrowed: Vec<Row<'_>> = written
        .iter()
        .map(|(terms, lo, hi)| (terms.as_slice(), *lo, *hi))
        .collect();
    let arrays = rows(&borrowed, 42, 0);
    let mut each: Vec<Vec<i32>> = (0..40).map(|p| vec![p]).collect();
    each.extend([vec![40], vec![40]]);
    let of: Vec<&[i32]> = each.iter().map(Vec::as_slice).collect();
    let (starts, parts, counts) = parts_arrays(&[(&of, 41)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let tiny = SolveLimits {
        work: 1e-9,
        ..SolveLimits::DEFAULT
    };
    let conflict = narrow_by(&arrays.rows(), &given, 20.0, tiny).unwrap();
    assert_eq!(conflict.outcome, Outcome::WorkLimit);
    assert_eq!(conflict.kept, [(0..41).collect::<Vec<i32>>()]);
    assert_eq!(conflict.needed, [false]);
    assert_eq!(conflict.solves, 32);
    assert_eq!(conflict.rows, (0..42).collect::<Vec<i32>>());
}

#[test]
fn a_narrowing_counts_a_candidate_of_no_rows_among_its_trials() {
    // `apart`'s two rows, each of all 33 parts (Sol's re-review of #301):
    // dropping any part leaves no row, so no candidate needs a solve, but
    // each is a scan of the rows, and the filter stops at 32 of them, its
    // parts kept, none shown needed, where it would otherwise scan the rows
    // for each of its many candidates and call every part needed. The
    // rows' narrowing then narrows the two rows.
    let all: Vec<i32> = (0..33).collect();
    let (starts, parts, counts) = parts_arrays(&[(&[all.as_slice(), all.as_slice()], 33)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&apart().rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.kept, std::slice::from_ref(&all));
    assert_eq!(conflict.needed, [false]);
    assert_eq!(conflict.rows, [0, 1]);
    // Of 3 parts, its six candidates within the bound: the filter ends,
    // and calls every part needed, as none of them can go.
    let fewer: Vec<i32> = (0..3).collect();
    let (starts, parts, counts) = parts_arrays(&[(&[fewer.as_slice(), fewer.as_slice()], 3)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&apart().rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.kept, [fewer]);
    assert_eq!(conflict.needed, [true]);
}

#[test]
fn a_narrowing_without_parts_keeps_none() {
    // No levels: the rows' narrowing alone, as `narrow` gives it.
    let arrays = three_frames();
    let by = narrow_by(&arrays.rows(), &Parts::NONE, 20.0, SolveLimits::DEFAULT).unwrap();
    let alone = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(by, alone);
    assert!(by.kept.is_empty() && by.needed.is_empty());
    assert_eq!(by.rows, [3, 4]);
}

#[test]
fn parts_that_disagree_with_the_rows_are_refused() {
    let arrays = three_frames();
    let refused = |starts: &[i64], parts: &[i32], counts: &[i32]| {
        let given = Parts {
            starts,
            parts,
            counts,
        };
        failed(narrow_by(
            &arrays.rows(),
            &given,
            20.0,
            SolveLimits::DEFAULT,
        ))
    };
    let (starts, parts, counts) = parts_arrays(&[(THREE_FRAMES, 3)]);
    assert_eq!(
        refused(&starts[1..], &parts, &counts),
        "the parts' starts aren't a run of the rows' for each level"
    );
    assert_eq!(refused(&starts, &parts, &[2]), "level 0 has no part 2");
    assert_eq!(
        refused(&starts, &parts[1..], &counts),
        "level 0's starts don't cover its parts"
    );
    let shifted: Vec<i64> = starts.iter().map(|s| s + 1).collect();
    assert_eq!(
        refused(&shifted, &parts, &counts),
        "level 0's parts don't start where the last level's end"
    );
}

#[test]
fn assumptions_hold_where_the_lp_solution_is_integral() {
    // The narrowing assumes a literal for each row; third_party/ortools'
    // lp_solution_assumptions.patch checks them where the LP solution is
    // integral.
    let conflict = narrow(&apart().rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1]);
}

/// The limits of every call on the corpus, as metric_expectations_update
/// makes them (its `CORPUS_LIMITS`): the work limit of 10 that it was
/// recorded at, with a build's conflicts and workers.
const CORPUS_LIMITS: SolveLimits = SolveLimits {
    work: 10.0,
    ..SolveLimits::DEFAULT
};

/// metric_corpus.binpb's solves.
fn corpus() -> MetricCorpus {
    MetricCorpus::decode_from_slice(include_bytes!(env!("METRIC_CORPUS")))
        .expect("the corpus decodes")
}

fn rows_of(model: &MetricModel) -> Rows<'_> {
    Rows {
        starts: &model.starts,
        columns: &model.columns,
        coefficients: &model.coefficients,
        lower: &model.lower,
        upper: &model.upper,
        column_lower: &model.column_lower,
        column_upper: &model.column_upper,
        enforcement_column: &[],
        enforcement_negated: &[],
    }
}

#[test]
fn every_solve_of_the_corpus_is_solved_as_recorded() {
    let corpus = corpus();
    let mut layouts: Vec<&str> = corpus
        .models
        .iter()
        .filter(|m| m.kind != "fault")
        .map(|m| m.layout.as_str())
        .collect();
    layouts.sort_unstable();
    layouts.dedup();
    assert_eq!(layouts.len(), 10);
    assert_eq!(
        corpus.models.iter().filter(|m| m.kind == "fault").count(),
        3
    );
    for model in &corpus.models {
        let at = format!("{} {}", model.layout, model.number);
        let rows = rows_of(model);
        let objective = Objective {
            columns: &model.objective,
            costs: &model.costs,
        };
        let solution = minimize(&rows, &objective, &model.hint, 20.0, CORPUS_LIMITS).unwrap();
        let verdict = model.verdict.as_known().expect("a known verdict");
        let outcome = match verdict {
            Verdict::OPTIMAL | Verdict::UNBOUNDED => Outcome::Optimal,
            Verdict::INFEASIBLE => Outcome::Infeasible,
        };
        assert_eq!(solution.outcome, outcome, "{at}");
        match verdict {
            Verdict::OPTIMAL => assert_eq!(solution.objective, model.optimum, "{at}"),
            // A clearance that HiGHS called unbounded: the minimum over the
            // box is near its edge, which fails any space.
            Verdict::UNBOUNDED => assert!(solution.objective < -BOX / 2, "{at}"),
            Verdict::INFEASIBLE => {
                let conflict = narrow(&rows, 20.0, CORPUS_LIMITS).unwrap();
                assert_eq!(conflict.outcome, Outcome::Infeasible, "{at}");
                assert_eq!(conflict.rows, model.conflict, "{at}");
            }
        }
    }
}

/// What metric_expectations_update recorded of the calls on
/// metric_corpus.binpb's models.
fn expectations() -> MetricExpectations {
    let runfiles = runfiles::Runfiles::create().expect("the test's runfiles");
    let path = runfiles
        .rlocation(
            std::env::var("METRIC_EXPECTATIONS").expect("the test supplies the runfiles path"),
        )
        .expect("the expectations are in the runfiles");
    let bytes = std::fs::read(path).expect("the expectations read");
    MetricExpectations::decode_from_slice(&bytes).expect("the expectations decode")
}

/// `point`'s SHA-256, its values as little-endian int64s, in hex.
fn sha256(point: &[i64]) -> String {
    let bytes: Vec<u8> = point.iter().flat_map(|v| v.to_le_bytes()).collect();
    Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn outcome_value(outcome: Outcome) -> i32 {
    match outcome {
        Outcome::Optimal => 0,
        Outcome::Infeasible => 1,
        Outcome::Unanchored => 2,
        Outcome::WorkLimit => 3,
        Outcome::Budget => 4,
        Outcome::ConflictLimit => 5,
    }
}

#[test]
fn every_call_on_the_corpus_gives_what_was_recorded() {
    // Each model minimized from its hint and narrowed, each with a budget of
    // 20 at the corpus's limits, as metric_expectations_update calls them: the same outcome,
    // optimum, point, work to its bits, conflicts, rows and solves. Where
    // OR-Tools or cpsat.h moves what they give, the update records it again.
    let corpus = corpus();
    let expected = expectations();
    assert_eq!(expected.calls.len(), 2 * corpus.models.len());
    for (model, calls) in corpus.models.iter().zip(expected.calls.chunks(2)) {
        let rows = rows_of(model);
        let objective = Objective {
            columns: &model.objective,
            costs: &model.costs,
        };
        let solution = minimize(&rows, &objective, &model.hint, 20.0, CORPUS_LIMITS).unwrap();
        let conflict = narrow(&rows, 20.0, CORPUS_LIMITS).unwrap();
        let found = [
            MetricExpectation {
                layout: model.layout.clone(),
                number: model.number,
                call: "minimize".to_string(),
                outcome: outcome_value(solution.outcome),
                objective: solution.objective,
                point_sha256: sha256(&solution.point),
                work_bits: solution.work.to_bits(),
                conflicts: solution.conflicts,
                ..Default::default()
            },
            MetricExpectation {
                layout: model.layout.clone(),
                number: model.number,
                call: "narrow".to_string(),
                outcome: outcome_value(conflict.outcome),
                work_bits: conflict.work.to_bits(),
                conflicts: conflict.conflicts,
                rows: conflict.rows,
                solves: conflict.solves,
                ..Default::default()
            },
        ];
        assert_eq!(calls, &found[..], "{} {}", model.layout, model.number);
    }
}

// ---------------------------------------------------------------------------
// Rows with enforcement literals (cpsat.h's `Rows`).

/// `arrays` with each row's enforcement literal, its column and whether 0
/// enforces it, None where it always holds.
fn enforced(mut arrays: Arrays, literals: &[Option<(i32, bool)>]) -> Arrays {
    assert_eq!(literals.len(), arrays.lower.len(), "a literal for each row");
    arrays.enforcement_column = literals.iter().map(|l| l.map_or(-1, |(c, _)| c)).collect();
    arrays.enforcement_negated = literals
        .iter()
        .map(|l| i32::from(l.is_some_and(|(_, n)| n)))
        .collect();
    arrays
}

/// `arrays` with column `column`'s own bounds `lower` and `upper`.
fn bounded(mut arrays: Arrays, column: usize, lower: i64, upper: i64) -> Arrays {
    arrays.column_lower[column] = lower;
    arrays.column_upper[column] = upper;
    arrays
}

/// The objective `objective`'s optimum by Minimize, Solve's first level, and
/// Solve's point with every column a tie in turn, each optimal.
fn optima(arrays: &Arrays, objective: &[(i32, i64)]) -> (i64, i64, Vec<i64>) {
    let solution = minimized(arrays, objective, &[], 20.0).unwrap();
    assert_eq!(solution.outcome, Outcome::Optimal);
    let ties: Vec<i32> = (0..arrays.column_lower.len() as i32).collect();
    let solved = solved(arrays, &[objective], &ties, &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Optimal);
    (solution.objective, solved.optima[0], solved.point)
}

#[test]
fn an_enforced_row_holds_only_where_its_literal_does() {
    // x >= 0; b => x >= 10; b fixed at 1, then at 0, by a row: x's least is
    // 10 where b holds the row, 0 where it doesn't, its point x = 0 then
    // breaking the row's terms, which no check of the point counts.
    for (b, least) in [(1, 10), (0, 0)] {
        let arrays = enforced(
            rows(
                &[
                    (&[(0, 1)], Some(0), None),
                    (&[(0, 1)], Some(10), None),
                    (&[(1, 1)], Some(b), Some(b)),
                ],
                2,
                1,
            ),
            &[None, Some((1, false)), None],
        );
        let (minimum, optimum, point) = optima(&arrays, &[(0, 1)]);
        assert_eq!((minimum, optimum), (least, least), "b = {b}");
        assert_eq!(point, [least, b], "b = {b}");
    }
}

#[test]
fn a_negated_literal_enforces_its_row_where_its_binary_is_0() {
    // -100 <= x <= 7; !b => x = 0; the most of x with b open, then with b
    // fixed at 0 and at 1: 7 with b at 1, which frees x, and 0 with b at 0.
    let open = enforced(
        bounded(rows(&[(&[(0, 1)], Some(0), Some(0))], 2, 1), 0, -100, 7),
        &[Some((1, true))],
    );
    assert_eq!(optima(&open, &[(0, -1)]), (-7, -7, vec![7, 1]));
    for (b, most) in [(0, 0), (1, 7)] {
        let fixed = enforced(
            bounded(
                rows(
                    &[(&[(0, 1)], Some(0), Some(0)), (&[(1, 1)], Some(b), Some(b))],
                    2,
                    1,
                ),
                0,
                -100,
                7,
            ),
            &[Some((1, true)), None],
        );
        assert_eq!(
            optima(&fixed, &[(0, -1)]),
            (-most, -most, vec![most, b]),
            "b = {b}"
        );
    }
}

/// Of each case, its rows over x (0), y (1), z (2) and the binary b (3),
/// each of x, y and z within its own bounds, -10 to 10, and its rows'
/// literals: the ways in which a row can't hold where its literal does,
/// its literal open, each of which makes its literal false rather than the
/// model infeasible.
fn unholdable(negated: bool) -> Vec<(&'static str, Arrays)> {
    let b = Some((3, negated));
    let case = |rows_: &[Row<'_>], literals: &[Option<(i32, bool)>]| {
        let mut arrays = rows(rows_, 4, 1);
        for c in 0..3 {
            arrays = bounded(arrays, c, -10, 10);
        }
        enforced(arrays, literals)
    };
    vec![
        // A row of no terms whose constant breaks it: b => 0 >= 10.
        ("no terms", case(&[(&[], Some(10), None)], &[b])),
        // Bounds that no point meets: b => 5 <= x <= 4.
        (
            "crossed bounds",
            case(&[(&[(0, 1)], Some(5), Some(4))], &[b]),
        ),
        // Terms that its columns' fixed values break: x = 0; b => x >= 10.
        (
            "fixed terms",
            case(
                &[(&[(0, 1)], Some(0), Some(0)), (&[(0, 1)], Some(10), None)],
                &[None, b],
            ),
        ),
        // Terms that the elimination cancels: x - y = 0; b => x - y >= 1.
        (
            "cancelled terms",
            case(
                &[
                    (&[(0, 1), (1, -1)], Some(0), Some(0)),
                    (&[(0, 1), (1, -1)], Some(1), None),
                ],
                &[None, b],
            ),
        ),
        // Terms that the domains can't raise to its bound once the
        // elimination substitutes them: x - y = 0; -5 <= z <= 0;
        // b => x - y + z >= 1.
        (
            "bounded terms",
            case(
                &[
                    (&[(0, 1), (1, -1)], Some(0), Some(0)),
                    (&[(2, 1)], Some(-5), Some(0)),
                    (&[(0, 1), (1, -1), (2, 1)], Some(1), None),
                ],
                &[None, None, b],
            ),
        ),
    ]
}

#[test]
fn a_row_that_cant_hold_makes_its_literal_false_not_the_model_infeasible() {
    // Each case's least of -b, or of b where its literal is negated, is its
    // literal's false: b at 0, or at 1.
    for negated in [false, true] {
        let (cost, value) = if negated { (1, 1) } else { (-1, 0) };
        for (name, arrays) in unholdable(negated) {
            let (minimum, optimum, point) = optima(&arrays, &[(3, cost)]);
            assert_eq!(minimum, cost * value, "{name}, negated {negated}");
            assert_eq!(optimum, cost * value, "{name}, negated {negated}");
            assert_eq!(point[3], value, "{name}, negated {negated}");
        }
    }
}

#[test]
fn a_row_that_cant_hold_where_its_literal_is_fixed_true_is_infeasible() {
    // As each case above, with b fixed where its literal holds: the model
    // can't hold, Minimize and Solve both say so, and the narrowing keeps
    // the row with b's.
    for negated in [false, true] {
        let value = i64::from(!negated);
        for (name, arrays) in unholdable(negated) {
            let mut arrays = arrays;
            arrays.starts.push(arrays.starts.last().unwrap() + 1);
            arrays.columns.push(3);
            arrays.coefficients.push(1);
            arrays.lower.push(value);
            arrays.upper.push(value);
            arrays.enforcement_column.push(-1);
            arrays.enforcement_negated.push(0);
            let solution = minimized(&arrays, &[(3, 1)], &[], 20.0).unwrap();
            assert_eq!(solution.outcome, Outcome::Infeasible, "{name}");
            let solved = solved(&arrays, &[&[(3, 1)]], &[0, 1, 2, 3], &[], 20.0).unwrap();
            assert_eq!(solved.outcome, Outcome::Infeasible, "{name}");
            assert_eq!(solved.level, 0, "{name}");
            let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
            assert_eq!(conflict.outcome, Outcome::Infeasible, "{name}");
            let last = arrays.lower.len() as i32 - 1;
            assert!(conflict.rows.contains(&last), "{name}: {:?}", conflict.rows);
            assert!(
                conflict.rows.contains(&(last - 1)),
                "{name}: {:?}",
                conflict.rows
            );
        }
    }
}

#[test]
fn a_literal_fixed_true_makes_its_row_a_plain_one_that_settles_its_columns() {
    // b = 1; b => x - y = 5; y = 2: the bounds settle b, then x through the
    // row, so that every column is fixed without a solve.
    let arrays = enforced(
        rows(
            &[
                (&[(2, 1)], Some(1), Some(1)),
                (&[(0, 1), (1, -1)], Some(5), Some(5)),
                (&[(1, 1)], Some(2), Some(2)),
            ],
            3,
            1,
        ),
        &[None, Some((2, false)), None],
    );
    let solved = solved(&arrays, &[&[(0, 1)]], &[0, 1, 2], &[], 20.0).unwrap();
    assert_eq!(solved.outcome, Outcome::Optimal);
    assert_eq!(solved.optima, [7]);
    assert_eq!(solved.point, [7, 2, 1]);
    assert_eq!(solved.solves, 0);
    assert_eq!(
        minimized(&arrays, &[(0, 1)], &[], 20.0).unwrap().objective,
        7
    );
}

#[test]
fn a_literal_fixed_false_drops_its_row() {
    // b = 0; b => x >= 10; 0 <= x <= 5: the row that would contradict x's
    // bounds holds where b is 0, and x's most is 5.
    let arrays = enforced(
        rows(
            &[
                (&[(1, 1)], Some(0), Some(0)),
                (&[(0, 1)], Some(10), None),
                (&[(0, 1)], Some(0), Some(5)),
            ],
            2,
            1,
        ),
        &[None, Some((1, false)), None],
    );
    assert_eq!(optima(&arrays, &[(0, -1)]), (-5, -5, vec![5, 0]));
}

#[test]
fn equalities_of_literals_are_eliminated_exactly() {
    // b1 = b2, b2 + b3 = 1, as a mirrored site's binaries and a site's two
    // alternatives give them: the elimination makes b2 b1 and b3 its
    // negation, each a literal of its rows. b1 => x >= 4; b2 => x <= 6;
    // b3 => x >= 8; !b3 => x >= 5; 0 <= x <= 10. With b1 at 1, x >= 5 and
    // x <= 6; at 0, x >= 8: x's least is 5, with b1 and b2 1 and b3 0, and
    // 8 where b1 is held at 0.
    let base: &[Row<'_>] = &[
        (&[(1, 1), (2, -1)], Some(0), Some(0)),
        (&[(2, 1), (3, 1)], Some(1), Some(1)),
        (&[(0, 1)], Some(4), None),
        (&[(0, 1)], None, Some(6)),
        (&[(0, 1)], Some(8), None),
        (&[(0, 1)], Some(5), None),
    ];
    let literals = [
        None,
        None,
        Some((1, false)),
        Some((2, false)),
        Some((3, false)),
        Some((3, true)),
    ];
    let open = enforced(bounded(rows(base, 4, 3), 0, 0, 10), &literals);
    assert_eq!(optima(&open, &[(0, 1)]), (5, 5, vec![5, 1, 1, 0]));
    let mut held = base.to_vec();
    held.push((&[(1, 1)], Some(0), Some(0)));
    let mut literals = literals.to_vec();
    literals.push(None);
    let held = enforced(bounded(rows(&held, 4, 3), 0, 0, 10), &literals);
    assert_eq!(optima(&held, &[(0, 1)]), (8, 8, vec![8, 0, 0, 1]));
}

#[test]
fn a_column_that_the_elimination_substitutes_is_substituted_in_an_enforced_row() {
    // x - y = 3, which eliminates y; b => y >= 4; 0 <= x, y <= 10: x - 10 b
    // is least at -3, with b at 1, y at 4 and x at 7.
    let arrays = enforced(
        bounded(
            bounded(
                rows(
                    &[
                        (&[(0, 1), (1, -1)], Some(3), Some(3)),
                        (&[(1, 1)], Some(4), None),
                    ],
                    3,
                    1,
                ),
                0,
                0,
                10,
            ),
            1,
            0,
            10,
        ),
        &[None, Some((2, false))],
    );
    assert_eq!(
        optima(&arrays, &[(0, 1), (2, -10)]),
        (-3, -3, vec![7, 4, 1])
    );
}

#[test]
fn a_literal_that_the_elimination_makes_a_wider_column_is_solved_without_it() {
    // x - b = 2 makes b x - 2, x from 2 to 3, which is no literal: the
    // simplified model is built again without the elimination. b => y >= 5;
    // 0 <= x, y <= 10: y - 10 x is least at -25, with b at 1, x at 3 and
    // y at 5.
    let arrays = enforced(
        bounded(
            bounded(
                rows(
                    &[
                        (&[(0, 1), (2, -1)], Some(2), Some(2)),
                        (&[(1, 1)], Some(5), None),
                    ],
                    3,
                    1,
                ),
                0,
                0,
                10,
            ),
            1,
            0,
            10,
        ),
        &[None, Some((2, false))],
    );
    assert_eq!(
        optima(&arrays, &[(1, 1), (0, -10)]),
        (-25, -25, vec![3, 5, 1])
    );
}

#[test]
fn a_narrowing_keeps_every_alternatives_rows_where_none_can_hold() {
    // b1 + b2 = 1; b1 => x >= 10; b2 => x >= 20; x <= 5; u >= 0 and
    // b1 => u <= 100, which hold. Each row of the alternatives is needed.
    let arrays = enforced(
        rows(
            &[
                (&[(2, 1), (3, 1)], Some(1), Some(1)),
                (&[(0, 1)], Some(10), None),
                (&[(0, 1)], Some(20), None),
                (&[(0, 1)], None, Some(5)),
                (&[(1, 1)], Some(0), None),
                (&[(1, 1)], None, Some(100)),
            ],
            4,
            2,
        ),
        &[
            None,
            Some((2, false)),
            Some((3, false)),
            None,
            None,
            Some((2, false)),
        ],
    );
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1, 2, 3]);
    // By parts, the alternatives' and the bound's, which it keeps, and the
    // other's, which it drops.
    let of: &[&[i32]] = &[&[0], &[0], &[0], &[1], &[2], &[2]];
    let (starts, parts, counts) = parts_arrays(&[(of, 3)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let conflict = narrow_by(&arrays.rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.kept, [vec![0, 1]]);
    assert_eq!(conflict.needed, [true]);
    assert_eq!(conflict.rows, [0, 1, 2, 3]);
}

#[test]
fn a_narrowing_keeps_an_enforced_rows_conflict_with_its_literals_row() {
    // b = 1; b => x >= 10; x <= 5; b => x >= 0, which holds.
    let arrays = enforced(
        rows(
            &[
                (&[(1, 1)], Some(1), Some(1)),
                (&[(0, 1)], Some(10), None),
                (&[(0, 1)], None, Some(5)),
                (&[(0, 1)], Some(0), None),
            ],
            2,
            1,
        ),
        &[None, Some((1, false)), None, Some((1, false))],
    );
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1, 2]);
}

#[test]
fn a_narrowing_keeps_an_enforced_row_without_terms() {
    // b = 1; b => 0 >= 1, a row of no terms that its literal alone joins to
    // b's group; x >= 0, of a group of its own.
    let arrays = enforced(
        rows(
            &[
                (&[(1, 1)], Some(1), Some(1)),
                (&[], Some(1), None),
                (&[(0, 1)], Some(0), None),
            ],
            2,
            1,
        ),
        &[None, Some((1, false)), None],
    );
    let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0, 1]);
    // A row of no terms without a literal is refused still.
    let plain = enforced(arrays, &[None, None, None]);
    let message = failed(narrow(&plain.rows(), 20.0, SolveLimits::DEFAULT));
    assert!(message.contains("row 1 has no terms"), "{message}");
}

#[test]
fn enforcement_literals_that_disagree_with_the_rows_are_refused() {
    // x - y >= 1 and y - x >= 1 over two free columns and a binary (2).
    let base = || {
        let mut arrays = apart();
        arrays.column_lower.push(0);
        arrays.column_upper.push(1);
        arrays
    };
    let cases: [(&[i32], &[i32], &str); 6] = [
        (&[2], &[0], "aren't one for each row"),
        (&[2, -1], &[0], "aren't one for each row"),
        (&[2, -1], &[0, 2], "negated by 2, neither 0 nor 1"),
        (&[-1, -1], &[1, 0], "row 0 negates no enforcement literal"),
        (&[3, -1], &[0, 0], "row 0 is enforced by no column 3"),
        (&[0, -1], &[0, 0], "whose bounds don't lie within [0, 1]"),
    ];
    for (columns, negated, words) in cases {
        let mut arrays = base();
        arrays.enforcement_column = columns.to_vec();
        arrays.enforcement_negated = negated.to_vec();
        let message = failed(minimized(&arrays, &[], &[], 20.0));
        assert!(message.contains(words), "{words}: {message}");
        let message = failed(solved(&arrays, &[&[(0, 1)]], &[], &[], 20.0));
        assert!(message.contains(words), "{words}: {message}");
        let message = failed(narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT));
        assert!(message.contains(words), "{words}: {message}");
    }
    // Both empty is a plain model; -1 for every row is a model whose rows
    // all hold always: each the same optimum.
    let mut every = base();
    every.enforcement_column = vec![-1, -1];
    every.enforcement_negated = vec![0, 0];
    let narrowed = narrow(&every.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(
        narrowed.rows,
        narrow(&base().rows(), 20.0, SolveLimits::DEFAULT)
            .unwrap()
            .rows
    );
}

/// A deterministic generator of the oracle's models (a 64-bit LCG), the same
/// models on every run.
struct Generator(u64);

impl Generator {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 33
    }

    /// A value from `low` to `high`, both included.
    fn between(&mut self, low: i64, high: i64) -> i64 {
        low + (self.next() % (high - low + 1) as u64) as i64
    }

    /// `count` distinct columns of `columns`, at random.
    fn distinct(&mut self, columns: std::ops::Range<i32>, count: usize) -> Vec<i32> {
        let mut found: Vec<i32> = Vec::new();
        while found.len() < count {
            let c = self.between(i64::from(columns.start), i64::from(columns.end) - 1) as i32;
            if !found.contains(&c) {
                found.push(c);
            }
        }
        found
    }
}

/// The oracle's columns: three integers from 0 to 3, then three binaries.
const ORACLE_INTEGERS: i32 = 3;
const ORACLE_COLUMNS: i32 = 6;

/// A model of the oracle's at random, its rows' literals among them, and an
/// objective: equalities of two columns, which the elimination reads,
/// integers' and binaries' and of an integer and a binary; rows that always
/// hold; and rows with literals, of no terms, of crossed bounds, and of
/// their own literals' columns among their terms.
fn oracle_model(generator: &mut Generator) -> (Arrays, Vec<(i32, i64)>) {
    let mut owned: Vec<OwnedRow> = Vec::new();
    let mut literals: Vec<Option<(i32, bool)>> = Vec::new();
    let count = generator.between(3, 8);
    for _ in 0..count {
        let binary = |g: &mut Generator| g.between(i64::from(ORACLE_INTEGERS), 5) as i32;
        let literal = |g: &mut Generator| Some((binary(g), g.between(0, 1) == 1));
        match generator.between(0, 6) {
            0 => {
                let pair = generator.distinct(0..ORACLE_INTEGERS, 2);
                let sign = if generator.between(0, 1) == 0 { -1 } else { 1 };
                let c = generator.between(-3, 3);
                owned.push((vec![(pair[0], 1), (pair[1], sign)], Some(c), Some(c)));
                literals.push(None);
            }
            1 => {
                let pair = generator.distinct(ORACLE_INTEGERS..ORACLE_COLUMNS, 2);
                let (sign, c) = if generator.between(0, 1) == 0 {
                    (-1, 0)
                } else {
                    (1, 1)
                };
                owned.push((vec![(pair[0], 1), (pair[1], sign)], Some(c), Some(c)));
                literals.push(None);
            }
            2 => {
                let x = generator.between(0, i64::from(ORACLE_INTEGERS) - 1) as i32;
                let c = generator.between(0, 2);
                owned.push((vec![(x, 1), (binary(generator), -1)], Some(c), Some(c)));
                literals.push(None);
            }
            3 => {
                let low = generator.between(-1, 1);
                let high = low + generator.between(-1, 1);
                owned.push((Vec::new(), Some(low), Some(high)));
                literals.push(literal(generator));
            }
            kind => {
                let size = generator.between(1, 3) as usize;
                let terms: Vec<(i32, i64)> = generator
                    .distinct(0..ORACLE_COLUMNS, size)
                    .into_iter()
                    .map(|c| {
                        let k = generator.between(1, 3);
                        (c, if generator.between(0, 1) == 0 { k } else { -k })
                    })
                    .collect();
                let low = generator.between(-6, 6);
                // Crossed bounds only where a literal enforces the row.
                let high = match generator.between(0, 3) {
                    0 => None,
                    1 if kind != 4 => Some(low - 1),
                    _ => Some(low + generator.between(0, 6)),
                };
                owned.push((terms, Some(low), high));
                literals.push(if kind == 4 { None } else { literal(generator) });
            }
        }
    }
    let borrowed: Vec<Row<'_>> = owned.iter().map(|(t, l, u)| (&t[..], *l, *u)).collect();
    let mut arrays = rows(&borrowed, ORACLE_COLUMNS as usize, 3);
    for c in 0..ORACLE_INTEGERS as usize {
        arrays = bounded(arrays, c, 0, 3);
    }
    let arrays = enforced(arrays, &literals);
    let objective = (0..ORACLE_COLUMNS)
        .map(|c| (c, generator.between(-3, 3)))
        .filter(|&(_, k)| k != 0)
        .collect();
    (arrays, objective)
}

/// Every point of the oracle's columns within their own bounds, in the
/// order of their columns' values, the first column's slowest.
fn oracle_points(arrays: &Arrays) -> Vec<Vec<i64>> {
    let mut points: Vec<Vec<i64>> = vec![Vec::new()];
    for c in 0..arrays.column_lower.len() {
        points = points
            .into_iter()
            .flat_map(|p| {
                (arrays.column_lower[c]..=arrays.column_upper[c]).map(move |v| {
                    let mut q = p.clone();
                    q.push(v);
                    q
                })
            })
            .collect();
    }
    points
}

/// Whether `point` meets each of `chosen` rows of `arrays` that its literal
/// enforces at `point`, exactly.
fn oracle_holds(arrays: &Arrays, chosen: &[usize], point: &[i64]) -> bool {
    chosen.iter().all(|&r| {
        let column = arrays.enforcement_column[r];
        if column >= 0 && point[column as usize] != i64::from(arrays.enforcement_negated[r] == 0) {
            return true;
        }
        let (from, to) = (arrays.starts[r] as usize, arrays.starts[r + 1] as usize);
        let value: i128 = (from..to)
            .map(|i| {
                i128::from(arrays.coefficients[i]) * i128::from(point[arrays.columns[i] as usize])
            })
            .sum();
        i128::from(arrays.lower[r]) <= value && value <= i128::from(arrays.upper[r])
    })
}

#[test]
fn every_call_agrees_with_an_enumeration_of_small_models_with_literals() {
    // Of each model, every point enumerated: the least of its objective and,
    // of the points at it, the least by each column in turn, against
    // Minimize's optimum, Solve's optimum and its point with every column a
    // tie, which its exact simplification, the elimination among it, builds;
    // and where no point meets the rows, each call's verdict, and the
    // narrowing's rows, which can't all hold, each of them needed.
    let mut generator = Generator(0x5EED_F175);
    let (mut feasible, mut infeasible) = (0, 0);
    for model in 0..1000 {
        let (arrays, objective) = oracle_model(&mut generator);
        let all: Vec<usize> = (0..arrays.lower.len()).collect();
        let points = oracle_points(&arrays);
        let meeting: Vec<&Vec<i64>> = points
            .iter()
            .filter(|p| oracle_holds(&arrays, &all, p))
            .collect();
        let cost = |p: &[i64]| -> i64 { objective.iter().map(|&(c, k)| k * p[c as usize]).sum() };
        let at = format!("model {model}: {:?} {:?}", arrays.rows(), objective);
        let solution = minimized(&arrays, &objective, &[], 20.0).unwrap();
        let ties: Vec<i32> = (0..ORACLE_COLUMNS).collect();
        let solved = solved(&arrays, &[&objective[..]], &ties, &[], 20.0).unwrap();
        let Some(least) = meeting.iter().map(|p| cost(p)).min() else {
            infeasible += 1;
            assert_eq!(solution.outcome, Outcome::Infeasible, "{at}");
            assert_eq!(solved.outcome, Outcome::Infeasible, "{at}");
            let conflict = narrow(&arrays.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
            assert_eq!(conflict.outcome, Outcome::Infeasible, "{at}");
            let core: Vec<usize> = conflict.rows.iter().map(|&r| r as usize).collect();
            assert!(
                !points.iter().any(|p| oracle_holds(&arrays, &core, p)),
                "{at}: its rows {core:?} can hold"
            );
            for r in &core {
                let rest: Vec<usize> = core.iter().copied().filter(|s| s != r).collect();
                assert!(
                    points.iter().any(|p| oracle_holds(&arrays, &rest, p)),
                    "{at}: row {r} of {core:?} isn't needed"
                );
            }
            continue;
        };
        feasible += 1;
        let lexicographic = meeting
            .iter()
            .filter(|p| cost(p) == least)
            .min()
            .expect("a point at the least");
        assert_eq!(solution.outcome, Outcome::Optimal, "{at}");
        assert_eq!(solution.objective, least, "{at}");
        assert!(oracle_holds(&arrays, &all, &solution.point), "{at}");
        assert_eq!(solved.outcome, Outcome::Optimal, "{at}");
        assert_eq!(solved.optima, [least], "{at}");
        assert_eq!(&solved.point, *lexicographic, "{at}");
    }
    // Both kinds of models, each many times.
    assert!(
        feasible >= 300 && infeasible >= 300,
        "{feasible} {infeasible}"
    );
}

#[test]
fn singleton_guard_domains_fold_before_emitting_rows() {
    // Guard b (col 0) in [0, 0] with b => i64::MIN * b >= 1: zero activity
    // admits the row, and folding the singleton guard skips it before OR-Tools
    // rejects the i64::MIN coefficient.
    let inactive = bounded(
        enforced(
            rows(&[(&[(0, i64::MIN)], Some(1), None)], 1, 1),
            &[Some((0, false))],
        ),
        0,
        0,
        0,
    );
    let sol = minimized(&inactive, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(sol.outcome, Outcome::Optimal);
    assert_eq!(sol.point, [0]);

    // Same inactive guard (col 1, binary) alongside a real contradiction on x
    // (col 0) in Narrow: returns only the contradictory rows without failing
    // validation.
    let narrow_inactive = bounded(
        enforced(
            rows(
                &[
                    (&[(1, i64::MIN)], Some(1), None),
                    (&[(0, 1)], Some(5), None),
                    (&[(0, 1)], None, Some(2)),
                ],
                2,
                1,
            ),
            &[Some((1, false)), None, None],
        ),
        1,
        0,
        0,
    );
    let conflict = narrow(&narrow_inactive.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [1, 2]);

    // Guard b (col 1, binary) in [1, 1] with 0-term contradiction b => 0 >= 1:
    // infeasible in Minimize and returns [0] (not an empty core) in Narrow.
    let active_empty = bounded(
        enforced(
            rows(&[(&[], Some(1), None), (&[(0, 1)], Some(0), None)], 2, 1),
            &[Some((1, false)), None],
        ),
        1,
        1,
        1,
    );
    let sol = minimized(&active_empty, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(sol.outcome, Outcome::Infeasible);
    let conflict = narrow(&active_empty.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0]);

    // Guard b (col 0) in [1, 1] with negated guard !b => 0 >= 1 (fixed false):
    // Narrow must report Optimal (feasible) rather than filling omitted b = 0
    // and failing Broken.
    let negated_inactive = bounded(
        enforced(rows(&[(&[], Some(1), None)], 1, 1), &[Some((0, true))]),
        0,
        1,
        1,
    );
    let feasible = narrow(&negated_inactive.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(feasible.outcome, Outcome::Optimal);

    // Part deletion trial with b (col 1) in [1, 1], row 0 `b => 0 >= 1`
    // (part 0), row 1 `x >= 0` (part 1): unguarded part trial sees the
    // constant contradiction and drops part 1.
    let (starts, parts, counts) = parts_arrays(&[(&[&[0][..], &[1][..]], 2)]);
    let given = Parts {
        starts: &starts,
        parts: &parts,
        counts: &counts,
    };
    let parted = narrow_by(&active_empty.rows(), &given, 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(parted.outcome, Outcome::Infeasible);
    assert_eq!(parted.kept, [vec![0]]);
    assert_eq!(parted.rows, [0]);

    // Guard b (col 1) in [1, 1] with crossed bounds b => 5 <= x <= 4:
    // Minimize returns Infeasible and Narrow returns core [0] without passing
    // an invalid [5, 4] domain to OR-Tools.
    let active_crossed = bounded(
        enforced(
            rows(
                &[(&[(0, 1)], Some(5), Some(4)), (&[(0, 1)], Some(0), None)],
                2,
                1,
            ),
            &[Some((1, false)), None],
        ),
        1,
        1,
        1,
    );
    let sol = minimized(&active_crossed, &[(0, 1)], &[], 20.0).unwrap();
    assert_eq!(sol.outcome, Outcome::Infeasible);
    let conflict = narrow(&active_crossed.rows(), 20.0, SolveLimits::DEFAULT).unwrap();
    assert_eq!(conflict.outcome, Outcome::Infeasible);
    assert_eq!(conflict.rows, [0]);
}

#[test]
fn single_worker_boolean_leads_interleave_default_and_core_deterministically() {
    // 3 coordinates x0, x1, x2 (cols 0..3) and 7 binaries b0..b6 (cols 3..10):
    // - big-M disjunctive choices on coordinates coupled to binaries;
    // - b0 + b1 >= 1, b2 + b3 >= 1, b3 + b4 >= 1, b5 + b6 >= 1;
    // - lead 0 (unhinted, pure Boolean, mixed signs): `2*b0 + b1 - 3*b2 + b3`
    //   has unique minimum -2 at b0=0, b1=1, b2=1, b3=0 (forcing b4=1 while
    //   leaving b5 and b6 open);
    // - lead 1 (hinted from lead 0, pure Boolean, 2+ open vars): `b5 + 2*b6`
    //   has unique minimum 1 at b5=1, b6=0;
    // - lead 2 (coordinate): minimizes x2 - x0 (unique optimum 30);
    // - ties pin x0 = 0 and all remaining binaries/coordinates deterministically.
    const M: i64 = 10_000;
    let arrays = rows(
        &[
            // x0 >= 0
            (&[(0, 1)], Some(0), None),
            // b0 + b1 >= 1, b2 + b3 >= 1, b3 + b4 >= 1, b5 + b6 >= 1
            (&[(3, 1), (4, 1)], Some(1), None),
            (&[(5, 1), (6, 1)], Some(1), None),
            (&[(6, 1), (7, 1)], Some(1), None),
            (&[(8, 1), (9, 1)], Some(1), None),
            // b1 = 1 => x1 - x0 >= 10 (via big-M)
            (&[(1, 1), (0, -1), (4, -M)], Some(10 - M), None),
            // b0 = 1 => x1 - x0 >= 5
            (&[(1, 1), (0, -1), (3, -M)], Some(5 - M), None),
            // b2 = 1 => x2 - x1 >= 20
            (&[(2, 1), (1, -1), (5, -M)], Some(20 - M), None),
            // b3 = 1 => x2 - x1 >= 40
            (&[(2, 1), (1, -1), (6, -M)], Some(40 - M), None),
            // b6 = 1 => x2 - x1 >= 25 (keeps b5/b6 coupled to coordinates)
            (&[(2, 1), (1, -1), (9, -M)], Some(25 - M), None),
        ],
        10,
        7,
    );
    let lead0 = &[(3, 2), (4, 1), (5, -3), (6, 1)][..];
    let lead1 = &[(8, 1), (9, 2)][..];
    let lead2 = &[(2, 1), (0, -1)][..];
    let ties = &[3, 4, 5, 6, 7, 8, 9, 0, 1, 2];

    // Confirm lead 1 is not skipped as already fixed after lead 0: solving
    // [lead0] takes 1 native solve while solving [lead0, lead1] takes 2.
    let lead0_only = solved(&arrays, &[lead0], &[], &[], 20.0).unwrap();
    assert_eq!(lead0_only.outcome, Outcome::Optimal);
    assert_eq!(lead0_only.optima, [-2]);
    assert_eq!(lead0_only.solves, 1);

    let two_leads = solved(&arrays, &[lead0, lead1], &[], &[], 20.0).unwrap();
    assert_eq!(two_leads.outcome, Outcome::Optimal);
    assert_eq!(two_leads.optima, [-2, 1]);
    assert_eq!(two_leads.solves, 2);

    let one_worker = solved(&arrays, &[lead0, lead1, lead2], ties, &[], 20.0).unwrap();
    assert_eq!(one_worker.outcome, Outcome::Optimal);
    assert_eq!(one_worker.optima, [-2, 1, 30]);
    assert_eq!(one_worker.point, [0, 10, 30, 0, 1, 1, 0, 1, 1, 0]);

    // Bit-deterministic work across repeated solves and exact agreement with
    // multi-worker portfolio.
    let repeat = solved(&arrays, &[lead0, lead1, lead2], ties, &[], 20.0).unwrap();
    assert_eq!(repeat.point, one_worker.point);
    assert_eq!(repeat.optima, one_worker.optima);
    assert_eq!(repeat.solves, one_worker.solves);
    assert_eq!(repeat.work.to_bits(), one_worker.work.to_bits());

    let parallel = solved_at(
        &arrays,
        &[lead0, lead1, lead2],
        ties,
        &[],
        20.0,
        SolveLimits {
            workers: 2,
            ..SolveLimits::DEFAULT
        },
    )
    .unwrap();
    assert_eq!(parallel.outcome, Outcome::Optimal);
    assert_eq!(parallel.optima, one_worker.optima);
    assert_eq!(parallel.point, one_worker.point);

    // Single-variable pure-Boolean lead (vars_size == 1) skips interleaving
    // cleanly and finds the exact optimum.
    let single_var = solved(&arrays, &[&[(3, 1)], lead2], ties, &[], 20.0).unwrap();
    assert_eq!(single_var.outcome, Outcome::Optimal);
    assert_eq!(single_var.optima[0], 0);

    // Infeasible model with 2 open Boolean objective variables enters
    // interleaved search and returns Outcome::Infeasible at level 0.
    let infeasible = rows(
        &[
            (&[(2, 1), (3, 1)], Some(1), None),
            (&[(0, 1), (1, -1), (2, -M)], Some(10 - M), None),
            (&[(1, 1), (0, -1), (2, -M)], Some(10 - M), None),
            (&[(0, 1), (1, -1), (3, -M)], Some(10 - M), None),
            (&[(1, 1), (0, -1), (3, -M)], Some(10 - M), None),
        ],
        4,
        2,
    );
    let inf_sol = solved(&infeasible, &[&[(2, 1), (3, 1)]], &[2, 3, 0, 1], &[], 20.0).unwrap();
    assert_eq!(inf_sol.outcome, Outcome::Infeasible);
    assert_eq!(inf_sol.level, 0);
}
