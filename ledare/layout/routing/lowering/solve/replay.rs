// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metric replayed: each `model` event of the lowering's traces
//! (`lower --trace`, trace.proto) built again as the metric (the crate
//! `metric`), with the work that it carries in and at its limits, and its
//! calls replayed in their order, each result and each native call compared
//! with the event that the trace holds.
//!
//!     bazel run //ledare/layout/routing/lowering/solve:replay -- <trace or directory>...
//!
//! It reads every `.binpb` under each directory, in order. A failure
//! compares field by field, but a conflict's message, which the metric
//! leaves to the caller's side to render from its fields (metric.py's
//! `Conflict.describe`); a native call that failed compares its arguments
//! and the solver's message alone, as a fault has no result. For a metric
//! whose limits ask for more than one CP-SAT worker (`workers > 1`),
//! portfolio synchronization can vary deterministic work, conflicts, solves,
//! subsequent budgets and untied variables' values across alternate optimal
//! witnesses from run to run, so replay checks each native call's
//! deterministic fields (entry, arrays, outcome, level, objective, optima and
//! rows, plus point for single-worker calls) and verifies for each `solve`
//! that both witnesses are feasible, attain the same optimum on every
//! objective level, and match on every tied variable. It prints each
//! difference, at most three a trace, and a summary, and exits 1 where any
//! event differs.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use metric::{Call, Conflict, Error, IntegerMetric, Limits, Native, Part, Parts, Row, Traced};
use trace_rust_proto::ledare::routing as trace;
use trace_rust_proto::ledare::routing::__buffa::oneof::{
    anchored, conflict_call, event::Kind, minimum, solve,
};
use trace_rust_proto::ledare::routing::failure;

type Metric = IntegerMetric<Traced<Native>>;

/// A trace's terms of 64 bits, as a row's are. Panics on a wide one, which
/// no row holds.
fn terms(given: &[trace::Term]) -> Vec<(String, i64)> {
    given
        .iter()
        .map(|t| {
            assert!(t.wide.is_empty(), "a term of 64 bits");
            (t.variable.clone(), t.coefficient)
        })
        .collect()
}

/// A trace's values, exact: each in its coefficient, or in decimal where it
/// passes 64 bits (`Term.wide`).
fn values(given: &[trace::Term]) -> Vec<(String, i128)> {
    given
        .iter()
        .map(|t| {
            let value = if t.wide.is_empty() {
                i128::from(t.coefficient)
            } else {
                t.wide.parse().expect("a wide value in decimal")
            };
            (t.variable.clone(), value)
        })
        .collect()
}

fn term_messages(given: &[(String, i64)]) -> Vec<trace::Term> {
    given
        .iter()
        .map(|(n, k)| trace::Term {
            variable: n.clone(),
            coefficient: *k,
            ..Default::default()
        })
        .collect()
}

/// A trace's row, its enforcement literal none where its variable is empty,
/// as a trace written before rows had them gives every row.
fn row_of(row: &trace::Row) -> Row {
    Row {
        terms: terms(&row.terms),
        lower: row.lower,
        upper: row.upper,
        reason: row.reason.clone(),
        names: row.names.clone(),
        unit: row.unit.clone(),
        source: row.source.clone(),
        enforcement: (!row.enforcement_variable.is_empty())
            .then(|| (row.enforcement_variable.clone(), row.enforcement_negated)),
    }
}

/// A row as a trace holds it (the crate `traces`' `row`), its enforcement
/// literal an empty variable where it has none.
fn row_message(row: &Row) -> trace::Row {
    let (enforcement_variable, enforcement_negated) = row
        .enforcement
        .clone()
        .unwrap_or_else(|| (String::new(), false));
    trace::Row {
        terms: term_messages(&row.terms),
        lower: row.lower,
        upper: row.upper,
        reason: row.reason.clone(),
        names: row.names.clone(),
        unit: row.unit.clone(),
        source: row.source.clone(),
        axes: row.axes().iter().map(|a| a.to_string()).collect(),
        edges: row.edges().iter().map(|e| e.to_string()).collect(),
        enforcement_variable,
        enforcement_negated,
        ..Default::default()
    }
}

fn conflict_message(conflict: &Conflict) -> trace::Conflict {
    let mut message = trace::Conflict {
        rows: conflict.rows.iter().map(row_message).collect(),
        grid: conflict.grid,
        of: conflict.of,
        stopped: conflict.stopped.clone(),
        off_grid: conflict.off_grid,
        chooses: conflict.chooses,
        parts: conflict
            .parts
            .iter()
            .map(|kept| trace::KeptParts {
                kept: kept.kept.clone(),
                needed: kept.needed,
                ..Default::default()
            })
            .collect(),
        ..Default::default()
    };
    if let Some(factors) = &conflict.factors {
        message.factors.get_or_insert_default().factors =
            factors.iter().map(|f| f.to_string()).collect();
    }
    message
}

/// `error` as a trace holds it (the crate `traces`' `failure`), its
/// message the traced failure's, `recorded`, where the metric renders none
/// (a conflict's).
fn failure(error: &Error, recorded: Option<&trace::Failure>) -> trace::Failure {
    let kind = match error {
        Error::Constraint { .. } => failure::Kind::CONSTRAINT,
        Error::Unanchored(_) => failure::Kind::UNANCHORED,
        Error::BoxDependent(_) => failure::Kind::BOX_DEPENDENT,
        Error::OutOfBudget(_) => failure::Kind::OUT_OF_BUDGET,
        Error::WorkLimit(_) => failure::Kind::WORK_LIMIT,
        Error::Fault(_) => failure::Kind::FAULT,
        Error::Refused(_) => failure::Kind::LAYOUT,
    };
    let mut message = trace::Failure {
        kind: buffa::EnumValue::Known(kind),
        message: error
            .message()
            .unwrap_or_else(|| recorded.map(|p| p.message.clone()).unwrap_or_default()),
        ..Default::default()
    };
    match error {
        Error::Constraint {
            held,
            reason,
            conflict,
        } => {
            message.held = held.map(|h| h.name().to_string()).unwrap_or_default();
            message.reason = reason.clone();
            message.lead = "conflict".into();
            if let Some(conflict) = conflict {
                *message.conflict.get_or_insert_default() = conflict_message(conflict);
            }
        }
        Error::Unanchored(names) | Error::BoxDependent(names) => message.names = names.clone(),
        _ => {}
    }
    message
}

fn outcome_name(outcome: cpsat::Outcome) -> &'static str {
    match outcome {
        cpsat::Outcome::Optimal => "OPTIMAL",
        cpsat::Outcome::Infeasible => "INFEASIBLE",
        cpsat::Outcome::Unanchored => "UNANCHORED",
        cpsat::Outcome::WorkLimit => "WORK_LIMIT",
        cpsat::Outcome::Budget => "BUDGET",
        cpsat::Outcome::ConflictLimit => "CONFLICT_LIMIT",
    }
}

fn native_message(place: u32, call: &Call) -> trace::Native {
    trace::Native {
        metric: Some(place),
        entry: call.entry.to_string(),
        arrays: call.arrays.iter().map(|a| a.to_vec()).collect(),
        budget: call.budget.to_bits(),
        error: call.error.clone(),
        outcome: call
            .outcome
            .map(outcome_name)
            .unwrap_or_default()
            .to_string(),
        level: call.level,
        objective: call.objective,
        optima: call.optima.clone(),
        point: call.point.map(|p| p.to_vec()).unwrap_or_default(),
        rows: call.rows.clone(),
        kept_starts: kept_starts(&call.kept),
        kept: call.kept.iter().flatten().copied().collect(),
        needed: call.needed.clone(),
        work: call.work.to_bits(),
        conflicts: call.conflicts,
        solves: call.solves,
        ..Default::default()
    }
}

/// Where each level of `kept` starts among them all, and where the last
/// ends, as the traces' native events hold them (traces.rs's
/// `kept_starts`); none of no levels.
fn kept_starts(kept: &[Vec<i32>]) -> Vec<i64> {
    if kept.is_empty() {
        return Vec::new();
    }
    let mut starts = vec![0];
    let mut at = 0i64;
    for level in kept {
        at += i64::try_from(level.len()).expect("a count of 64 bits");
        starts.push(at);
    }
    starts
}

/// `native` as it compares: a call that failed by its arguments and the
/// solver's message alone; under `parallel` (`workers > 1`), without the
/// portfolio-dependent search counters (`budget`, `work`, `conflicts`,
/// `solves`) and, for `solve`, without the full-vector point hash (`point`),
/// which may vary on untied variables across alternate optimal witnesses.
fn comparable(native: &trace::Native, parallel: bool) -> trace::Native {
    if !native.error.is_empty() {
        return trace::Native {
            metric: native.metric,
            entry: native.entry.clone(),
            arrays: native.arrays.clone(),
            budget: if parallel { 0 } else { native.budget },
            error: native.error.clone(),
            ..Default::default()
        };
    }
    let mut kept = native.clone();
    if parallel {
        kept.budget = 0;
        kept.work = 0;
        kept.conflicts = 0;
        kept.solves = 0;
        if kept.entry == "solve" {
            kept.point.clear();
        }
    }
    kept
}

/// Whether `at`, a value for every name in `metric.names`, satisfies every
/// column bound and every row of `metric` that its literal enforces at `at`.
fn feasible(metric: &Metric, at: &HashMap<&str, i64>) -> bool {
    for name in &metric.names {
        let Some(&value) = at.get(name.as_str()) else {
            return false;
        };
        let (lo, hi) = if metric::binary(name) {
            (0, 1)
        } else {
            (-cpsat::BOX, cpsat::BOX)
        };
        if value < lo || value > hi {
            return false;
        }
    }
    for row in &metric.rows {
        // Every name has its value, which the loop above checks.
        if !row.is_enforced(|name| i128::from(at[name])) {
            continue;
        }
        let mut total: i128 = 0;
        for (name, coeff) in &row.terms {
            let Some(&value) = at.get(name.as_str()) else {
                return false;
            };
            total += i128::from(*coeff) * i128::from(value);
        }
        if total < i128::from(row.lower) {
            return false;
        }
        if row.upper.is_some_and(|upper| total > i128::from(upper)) {
            return false;
        }
    }
    true
}

/// Exact linear-expression value of `terms` at `at`, in 128 bits.
fn evaluate(terms: &[trace::Term], at: &HashMap<&str, i64>) -> Option<i128> {
    let mut total: i128 = 0;
    for t in terms {
        if !t.wide.is_empty() {
            return None;
        }
        total += i128::from(t.coefficient) * i128::from(*at.get(t.variable.as_str())?);
    }
    Some(total)
}

/// Whether a replayed `Solve` matches `recorded` under multi-worker CP-SAT
/// (`workers > 1`): failures must match identically, while optimal witnesses
/// must carry the metric's variable list, satisfy every row and column bound,
/// attain the exact same optimum on every lead objective (`levels`,
/// `objective`, `extent`, `preference`), and match on every tied variable
/// (`ties`, and every non-choice variable when `rest` is true), allowing
/// alternate feasible optimal values on untied variables.
fn solve_matches_parallel(
    metric: &Metric,
    recorded: &trace::Solve,
    computed: &trace::Solve,
) -> bool {
    let (Some(solve::Result::Values(rec)), Some(solve::Result::Values(comp))) =
        (&recorded.result, &computed.result)
    else {
        return computed == recorded;
    };
    if rec.terms.len() != metric.names.len() || comp.terms.len() != metric.names.len() {
        return false;
    }
    let mut rec_at: HashMap<&str, i64> = HashMap::with_capacity(metric.names.len());
    let mut comp_at: HashMap<&str, i64> = HashMap::with_capacity(metric.names.len());
    for ((name, r), c) in metric.names.iter().zip(&rec.terms).zip(&comp.terms) {
        if r.variable != *name || c.variable != *name || !r.wide.is_empty() || !c.wide.is_empty() {
            return false;
        }
        rec_at.insert(name.as_str(), r.coefficient);
        comp_at.insert(name.as_str(), c.coefficient);
    }
    if !feasible(metric, &rec_at) || !feasible(metric, &comp_at) {
        return false;
    }
    let half = cpsat::BOX / 2;
    let same_objective = |terms: &[trace::Term]| -> bool {
        let anchored = terms.iter().filter(|t| t.coefficient != 0).all(|t| {
            metric::binary(&t.variable)
                || (rec_at
                    .get(t.variable.as_str())
                    .is_some_and(|v| (-half..=half).contains(v))
                    && comp_at
                        .get(t.variable.as_str())
                        .is_some_and(|v| (-half..=half).contains(v)))
        });
        anchored
            && match (evaluate(terms, &rec_at), evaluate(terms, &comp_at)) {
                (Some(r), Some(c)) => r == c,
                _ => false,
            }
    };
    for level in &recorded.levels {
        if !level.terms.is_empty() && !same_objective(&level.terms) {
            return false;
        }
    }
    if !same_objective(&recorded.objective) {
        return false;
    }
    if recorded
        .extent
        .as_option()
        .is_some_and(|e| !e.terms.is_empty() && !same_objective(&e.terms))
    {
        return false;
    }
    if recorded
        .preference
        .as_option()
        .is_some_and(|p| !p.terms.is_empty() && !same_objective(&p.terms))
    {
        return false;
    }
    let names: BTreeSet<&str> = metric.names.iter().map(String::as_str).collect();
    for tie in &recorded.ties {
        if tie != "$zero"
            && names.contains(tie.as_str())
            && rec_at[tie.as_str()] != comp_at[tie.as_str()]
        {
            return false;
        }
    }
    if recorded.rest {
        for name in &names {
            if *name != "$zero"
                && !metric.choices.contains(*name)
                && rec_at[*name] != comp_at[*name]
            {
                return false;
            }
        }
    }
    true
}

/// The limits of a trace that holds none, written before a model held them:
/// a build's then, 10 units and 100,000 conflicts a solve, 110 units a
/// metric and 1 worker, its narrowings at the work limit, which it was
/// solved at, whatever a build's are now (decisions/routing.md, "Budget the
/// metric solve's work in CP-SAT's deterministic time and its conflicts,
/// ...").
const UNRECORDED_LIMITS: Limits = Limits {
    work: 10.0,
    conflicts: 100_000,
    budget: 110.0,
    workers: 1,
    narrow: 10.0,
};

fn metric_of(model: &trace::Model) -> Result<Metric, String> {
    let mut built = IntegerMetric::new(
        &model.variables,
        model.rows.iter().map(row_of).collect(),
        model.grid,
        model.choices.iter().cloned().collect(),
        model
            .determined
            .iter()
            .map(|d| (d.before.clone(), d.after.clone()))
            .collect(),
        Traced {
            inner: Native,
            calls: Vec::new(),
        },
    );
    // The work that it carries in, which `Constraints::settle` set before
    // its first call.
    built.work = f64::from_bits(model.work);
    // The limits that it was held to, the request's; those of a build of
    // then where the trace holds none, as one written before a model held
    // them (`UNRECORDED_LIMITS`).
    built.limits = UNRECORDED_LIMITS;
    if let Some(limits) = model.limits.as_option() {
        if limits.workers < 0 {
            return Err(format!("limits.workers: {} is negative", limits.workers));
        }
        let work = f64::from_bits(limits.work);
        built.limits = Limits {
            work,
            conflicts: limits.conflicts,
            budget: f64::from_bits(limits.budget),
            workers: if limits.workers > 0 {
                limits.workers
            } else {
                cpsat::WORKERS
            },
            // A trace written before the narrowing's own limit was held
            // narrowed at the work limit, as it replays.
            narrow: if limits.narrow == 0 {
                work
            } else {
                f64::from_bits(limits.narrow)
            },
        };
    }
    // The parts that it narrowed a conflict by first, the request's; none
    // where the trace holds none, as one written before parts were given.
    if !model.parts.is_empty() {
        built.parts = Some(Arc::new(Parts {
            levels: model
                .parts
                .iter()
                .map(|level| {
                    level
                        .parts
                        .iter()
                        .map(|part| Part {
                            name: part.name.clone(),
                            members: part.members.clone(),
                        })
                        .collect()
                })
                .collect(),
        }));
    }
    Ok(built)
}

#[derive(Default)]
struct Tally {
    traces: usize,
    models: usize,
    calls: usize,
    natives: usize,
    differing: usize,
    traces_differing: usize,
}

/// A call's event as the replayed metric gives it, of the traced event's
/// arguments.
fn replayed(metric: &mut Metric, kind: &Kind) -> Kind {
    match kind {
        Kind::Solve(recorded) => {
            let extent = recorded.extent.as_option().map(|t| terms(&t.terms));
            let preference = recorded.preference.as_option().map(|t| terms(&t.terms));
            let levels: Vec<(String, Vec<(String, i64)>)> = recorded
                .levels
                .iter()
                .map(|l| (l.name.clone(), terms(&l.terms)))
                .collect();
            let found = metric.solve(
                &terms(&recorded.objective),
                extent.as_deref(),
                &recorded.ties,
                recorded.rest,
                recorded.narrow,
                &levels,
                preference.as_deref(),
            );
            let recorded_failure = match &recorded.result {
                Some(solve::Result::Failure(f)) => Some(&**f),
                _ => None,
            };
            let mut computed = (**recorded).clone();
            computed.result = Some(match found {
                Ok(values) => solve::Result::Values(Box::new(trace::Terms {
                    terms: term_messages(&values),
                    ..Default::default()
                })),
                Err(e) => solve::Result::Failure(Box::new(failure(&e, recorded_failure))),
            });
            Kind::Solve(Box::new(computed))
        }
        Kind::Minimum(recorded) => {
            let found = metric.minimum(&terms(&recorded.terms));
            let recorded_failure = match &recorded.result {
                Some(minimum::Result::Failure(f)) => Some(&**f),
                _ => None,
            };
            let mut computed = (**recorded).clone();
            computed.result = Some(match found {
                Ok(least) => minimum::Result::Least(least),
                Err(e) => minimum::Result::Failure(Box::new(failure(&e, recorded_failure))),
            });
            Kind::Minimum(Box::new(computed))
        }
        Kind::Anchored(recorded) => {
            let found = metric.anchored(&values(&recorded.values));
            let recorded_failure = match &recorded.result {
                Some(anchored::Result::Failure(f)) => Some(&**f),
                _ => None,
            };
            let mut computed = (**recorded).clone();
            computed.result = Some(match found {
                Ok(held) => anchored::Result::Anchored(held),
                Err(e) => anchored::Result::Failure(Box::new(failure(&e, recorded_failure))),
            });
            Kind::Anchored(Box::new(computed))
        }
        Kind::Conflict(recorded) => {
            let found = metric.conflict();
            let recorded_failure = match &recorded.result {
                Some(conflict_call::Result::Failure(f)) => Some(&**f),
                _ => None,
            };
            let mut computed = (**recorded).clone();
            computed.result = Some(match found {
                Ok(conflict) => {
                    conflict_call::Result::Conflict(Box::new(conflict_message(&conflict)))
                }
                Err(e) => conflict_call::Result::Failure(Box::new(failure(&e, recorded_failure))),
            });
            Kind::Conflict(Box::new(computed))
        }
        _ => unreachable!("a call's event"),
    }
}

fn place_of(kind: &Kind) -> u32 {
    match kind {
        Kind::Solve(s) => s.metric,
        Kind::Minimum(m) => m.metric,
        Kind::Anchored(a) => a.metric,
        Kind::Conflict(c) => c.metric,
        _ => unreachable!("a call's event"),
    }
}

fn replay(name: &str, given: &trace::Trace, tally: &mut Tally) {
    tally.traces += 1;
    let mut metrics: Vec<Metric> = Vec::new();
    let mut natives: Vec<trace::Native> = Vec::new();
    let mut shown = 0;
    let mut differ = |what: String, tally: &mut Tally| {
        tally.differing += 1;
        if shown == 0 {
            tally.traces_differing += 1;
        }
        if shown < 3 {
            println!("{name}: {what}");
        }
        shown += 1;
    };
    for (i, event) in given.events.iter().enumerate() {
        let Some(kind) = &event.kind else {
            differ(format!("event {i} has no kind"), tally);
            continue;
        };
        match kind {
            Kind::Model(model) => {
                tally.models += 1;
                let built = match metric_of(model) {
                    Ok(built) => built,
                    Err(why) => {
                        differ(format!("event {i}: invalid model: {why}"), tally);
                        continue;
                    }
                };
                // Each row's axes and edges, as the trace holds them,
                // against those that the row derives from its terms
                // (`Row::axes`, `Row::edges`).
                for (r, (recorded, computed)) in model.rows.iter().zip(&built.rows).enumerate() {
                    if recorded.axes != computed.axes() || recorded.edges != computed.edges() {
                        differ(
                            format!(
                                "event {i}: row {r}'s axes or edges differ\n  recorded: {:?} \
                                 {:?}\n  computed: {:?} {:?}",
                                recorded.axes,
                                recorded.edges,
                                computed.axes(),
                                computed.edges()
                            ),
                            tally,
                        );
                    }
                }
                metrics.push(built);
            }
            Kind::Native(native) => natives.push((**native).clone()),
            Kind::Solve(_) | Kind::Minimum(_) | Kind::Anchored(_) | Kind::Conflict(_) => {
                tally.calls += 1;
                let place = place_of(kind);
                let Some(metric) = metrics.get_mut(place as usize) else {
                    differ(
                        format!("event {i} calls metric {place}, never built"),
                        tally,
                    );
                    continue;
                };
                let parallel = metric.limits.workers > 1;
                metric.solver.calls.clear();
                let computed = replayed(metric, kind);
                let recorded_natives: Vec<trace::Native> =
                    natives.iter().map(|n| comparable(n, parallel)).collect();
                let called: Vec<trace::Native> = metric
                    .solver
                    .calls
                    .iter()
                    .map(|c| comparable(&native_message(place, c), parallel))
                    .collect();
                tally.natives += recorded_natives.len();
                if called != recorded_natives {
                    differ(
                        format!(
                            "event {i}: its native calls differ\n  recorded: \
                             {recorded_natives:?}\n  computed: {called:?}"
                        ),
                        tally,
                    );
                }
                let matches = match (parallel, kind, &computed) {
                    (true, Kind::Solve(rec), Kind::Solve(comp)) => {
                        solve_matches_parallel(metric, rec, comp)
                    }
                    _ => &computed == kind,
                };
                if !matches {
                    differ(
                        format!(
                            "event {i} differs\n  recorded: {kind:?}\n  computed: {computed:?}"
                        ),
                        tally,
                    );
                }
                natives.clear();
            }
            Kind::Assembled(_) | Kind::Discovered(_) | Kind::Drawn(_) => {}
        }
    }
    if !natives.is_empty() {
        differ(
            format!("{} native calls after the last call", natives.len()),
            tally,
        );
    }
}

/// The traces under `path`, a trace or a directory, in order.
fn traces(path: &Path, found: &mut Vec<PathBuf>) {
    if path.is_dir() {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
            .map(|e| e.expect("an entry").path())
            .collect();
        entries.sort();
        for entry in entries {
            traces(&entry, found);
        }
    } else if path.extension().is_some_and(|e| e == "binpb") {
        found.push(path.to_path_buf());
    }
}

/// The traces of `given`, each a trace or a directory of them; refused
/// where one doesn't exist or none holds a trace.
fn selected(given: &[String]) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for path in given {
        let path = Path::new(path);
        if !path.exists() {
            return Err(format!("{}: no such trace or directory", path.display()));
        }
        traces(path, &mut paths);
    }
    if paths.is_empty() {
        return Err(format!("no trace in {}", given.join(", ")));
    }
    Ok(paths)
}

fn main() -> ExitCode {
    let given: Vec<String> = std::env::args().skip(1).collect();
    if given.is_empty() {
        eprintln!("usage: replay <trace or directory>...");
        return ExitCode::from(2);
    }
    let paths = match selected(&given) {
        Ok(paths) => paths,
        Err(why) => {
            eprintln!("replay: {why}");
            return ExitCode::from(2);
        }
    };
    let mut tally = Tally::default();
    for path in &paths {
        let bytes = std::fs::read(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let decoded = build_decode::decode::<trace::Trace>(&bytes)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        replay(&path.display().to_string(), &decoded, &mut tally);
    }
    println!(
        "{} traces, {} models, {} calls, {} native calls replayed: {} events differ, in {} \
         traces",
        tally.traces,
        tally.models,
        tally.calls,
        tally.natives,
        tally.differing,
        tally.traces_differing
    );
    if tally.differing > 0 {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
#[path = "replay_tests.rs"]
mod tests;
