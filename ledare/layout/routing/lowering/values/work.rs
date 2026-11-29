// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The work of the lowering's metric solves as plain data
//! (decisions/routing.md, "Budget the metric solve's work in
//! CP-SAT's deterministic time and its conflicts, ..."): a pass of a
//! lowering (`Pass`), a kind of a metric's calls of the native solver
//! (`Call`), the work that each kind spent (`Spent`, added up by
//! `spend`), and a metric solve that met a limit on its work (`Limited`,
//! the limit at its value a `Limit`), as failures.py's records of the
//! same names hold them on the caller's side. The crate `metric` adds up
//! its calls' work and raises its limits in them; they are a crate of
//! their own so that what holds them in a failure and decodes them from
//! the lowering's messages (the crates `failures` and `messages`) links no
//! OR-Tools, which `metric` does.

/// A pass of a lowering (lowering.proto's `Pass`), in the order in which a
/// lowering runs them: a first request's single-cut pass and its decide
/// pass, the draw pass of either request, and a room's request's builds
/// and solves.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pass {
    SingleCut,
    Decide,
    Draw,
    Room,
}

impl Pass {
    /// Its word, as failures.py's `Pass` spells it.
    pub fn name(self) -> &'static str {
        match self {
            Pass::SingleCut => "single_cut",
            Pass::Decide => "decide",
            Pass::Draw => "draw",
            Pass::Room => "room",
        }
    }
}

/// A kind of a metric's calls of the native solver (lowering.proto's
/// `Spent.Call`), in the order in which a record of their work lists
/// them: a solve of its levels (`IntegerMetric::solve`), a minimum, which
/// the lowering asks only of the difference of two coordinates, a
/// clearance query (`minimum`, through `Constraints::bound`), a point
/// within half the box (`anchored`), and a conflict's narrowing
/// (`conflict`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Call {
    Solve,
    Minimum,
    Anchored,
    Narrow,
}

impl Call {
    /// Its word, as failures.py's `Call` spells it.
    pub fn name(self) -> &'static str {
        match self {
            Call::Solve => "solve",
            Call::Minimum => "minimum",
            Call::Anchored => "anchored",
            Call::Narrow => "narrow",
        }
    }
}

/// What the calls of one kind spent (lowering.proto's `Spent`): how many
/// called the native solver, which a call that the metric answers from
/// what it found before doesn't, and the deterministic time that they
/// took, in CP-SAT's units, added up in the order of the calls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spent {
    pub call: Call,
    pub calls: i64,
    pub units: f64,
}

/// One more call of `call`'s kind, which took `units`, in `spent`: its
/// kind's entry, which it makes where `spent` holds none, so that `spent`
/// holds each kind that called the native solver once, in `Call`'s order.
pub fn spend(spent: &mut Vec<Spent>, call: Call, units: f64) {
    match spent.binary_search_by_key(&call, |s| s.call) {
        Ok(at) => {
            spent[at].calls += 1;
            spent[at].units += units;
        }
        Err(at) => spent.insert(
            at,
            Spent {
                call,
                calls: 1,
                units,
            },
        ),
    }
}

/// A limit on a metric solve's work that it met, at its value
/// (lowering.proto's `WorkLimit.limit`): a solve's deterministic time, in
/// CP-SAT's units, or its conflicts, where the stopped solve took as many,
/// or the deterministic time, in CP-SAT's units, that a metric's solves
/// may take in all, its budget, as the crate `metric`'s `Limits` holds
/// them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Limit {
    Work(f64),
    Conflicts(i64),
    Budget(f64),
}

/// A metric solve that met a limit on its work (metric.py's `WorkLimit`, or
/// its `OutOfBudget` where the limit is the budget): the level or the
/// query whose solve met a solve's limit (`what`), as the metric names
/// it, empty where the budget ran out, which no one solve meets alone; the
/// limit that it met, at its value; and what the metric's calls of the
/// native solver had spent, the failed call's among them, with what it
/// carried in from the metrics before it (`Constraints::settle`), each
/// kind once, in `Call`'s order.
#[derive(Clone, Debug, PartialEq)]
pub struct Limited {
    pub what: String,
    pub limit: Limit,
    pub spent: Vec<Spent>,
}

impl Limited {
    /// Whether the limit that it met is the budget, which a result tells
    /// apart from a solve's limit (lowering.proto's `out_of_budget`).
    pub fn out_of_budget(&self) -> bool {
        matches!(self.limit, Limit::Budget(_))
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
