// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metric solve's solver, CP-SAT behind cpsat.h, for the lowering
//! (decisions/routing.md, "The metric solve runs CP-SAT, ..."):
//! cpsat.h's three calls, `minimize`, `solve` and `narrow`, through its C
//! ABI (cpsat_c.h), on slices that the caller owns. Each answers with its
//! result, or with the solver's message where the solver failed, or where
//! its C++ raised an exception, which the C ABI catches, so that none
//! unwinds into Rust; the C++ checks the arrays, and this crate checks
//! nothing that it checks.

use std::ffi::{c_char, c_void};
use std::fmt;

/// The half-width of the box that columns without bounds of their own stand
/// in, in grid units (cpsat.h's `kBox`).
pub const BOX: i64 = 1 << 31;

/// The bound of a row or a column that has no lower bound (`kNoLower`).
pub const NO_LOWER: i64 = i64::MIN;

/// The bound of a row or a column that has no upper bound (`kNoUpper`).
pub const NO_UPPER: i64 = i64::MAX;

/// The most deterministic time, in CP-SAT's units, that one solve may take,
/// a build's (`kWorkLimit`).
pub const WORK_LIMIT: f64 = 50.0;

/// The most conflicts that one solve may take, a build's (`kConflictLimit`).
pub const CONFLICT_LIMIT: i64 = 100_000;

/// The CP-SAT workers of a build's solve (`kWorkers`).
pub const WORKERS: i32 = 1;

/// The most that one solve of a call may take (cpsat.h's `SolveLimits`):
/// deterministic time, in CP-SAT's units, positive and finite, conflicts,
/// positive, and CP-SAT workers, positive (used for [`solve`]'s lead
/// objectives and binary tie runs with open binaries), which the C++ checks.
/// A build's are the defaults ([`SolveLimits::DEFAULT`]); a tool that a
/// designer runs may give others, through the lowering's program (lower.rs's
/// flags).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolveLimits {
    pub work: f64,
    pub conflicts: i64,
    pub workers: i32,
}

impl SolveLimits {
    /// A build's: [`WORK_LIMIT`], [`CONFLICT_LIMIT`] and [`WORKERS`].
    pub const DEFAULT: SolveLimits = SolveLimits {
        work: WORK_LIMIT,
        conflicts: CONFLICT_LIMIT,
        workers: WORKERS,
    };
}

impl Default for SolveLimits {
    fn default() -> Self {
        SolveLimits::DEFAULT
    }
}

/// Rows of integer linear constraints in compressed sparse rows (cpsat.h's
/// `Rows`): row r has the coefficients `coefficients[starts[r]..starts[r +
/// 1]]` on the columns `columns[starts[r]..starts[r + 1]]`, and holds where
/// `lower[r] <= a.x <= upper[r]`; each column within its bounds,
/// [`NO_LOWER`] or [`NO_UPPER`] where it has none. Each row's enforcement
/// literal: both empty where no row has one, a plain model; else one of
/// each per row, `enforcement_column[r]` -1 where row r always holds, or
/// the column, its own bounds within [0, 1], whose value enforces it, 1, or
/// 0 where `enforcement_negated[r]` is 1, which the C++ checks.
#[derive(Clone, Copy, Debug)]
pub struct Rows<'a> {
    pub starts: &'a [i64],
    pub columns: &'a [i32],
    pub coefficients: &'a [i64],
    pub lower: &'a [i64],
    pub upper: &'a [i64],
    pub column_lower: &'a [i64],
    pub column_upper: &'a [i64],
    pub enforcement_column: &'a [i32],
    pub enforcement_negated: &'a [i32],
}

/// The sum of `costs[i]` times column `columns[i]` (cpsat.h's `Objective`).
#[derive(Clone, Copy, Debug)]
pub struct Objective<'a> {
    pub columns: &'a [i32],
    pub costs: &'a [i64],
}

/// A metric solve's levels (cpsat.h's `Levels`): the objectives, in
/// compressed sparse rows as [`Rows`]' are, minimized in turn; then the
/// columns that break the ties, each at its least in turn; and the groups of
/// columns that others determine, group g the columns
/// `after[after_starts[g]..after_starts[g + 1]]`, which the columns
/// `before[before_starts[g]..before_starts[g + 1]]` determine.
#[derive(Clone, Copy, Debug)]
pub struct Levels<'a> {
    pub lead_starts: &'a [i64],
    pub lead_columns: &'a [i32],
    pub lead_costs: &'a [i64],
    pub ties: &'a [i32],
    pub before_starts: &'a [i64],
    pub before: &'a [i32],
    pub after_starts: &'a [i64],
    pub after: &'a [i32],
}

/// How a solve ended (cpsat.h's `Outcome`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Every level has an optimum, which its bound proves.
    Optimal,
    /// No point meets the rows.
    Infeasible,
    /// A solve's result lies beyond half the box: nothing anchors it.
    Unanchored,
    /// A solve reached its [`SolveLimits`]' deterministic time before it
    /// proved either.
    WorkLimit,
    /// The budget ran out before or during a solve.
    Budget,
    /// A solve stopped short of its deterministic-time limit at its
    /// [`SolveLimits`]' conflict cap.
    ConflictLimit,
}

/// What [`minimize`] found (cpsat.h's `Solution`): where optimal, the
/// optimum and its point, one value per column.
#[derive(Clone, Debug, PartialEq)]
pub struct Solution {
    pub outcome: Outcome,
    pub objective: i64,
    pub point: Vec<i64>,
    /// The deterministic time and the conflicts that the solve took.
    pub work: f64,
    pub conflicts: i64,
}

/// What [`solve`] found (cpsat.h's `Solved`): the level that stopped it,
/// each objective's optimum and, where optimal or unanchored, the point.
#[derive(Clone, Debug, PartialEq)]
pub struct Solved {
    pub outcome: Outcome,
    pub level: i32,
    pub optima: Vec<i64>,
    pub point: Vec<i64>,
    /// The deterministic time, the most conflicts of a solve, and the solves
    /// that it took.
    pub work: f64,
    pub conflicts: i64,
    pub solves: i32,
}

/// What [`narrow`] found (cpsat.h's `Conflict`): where infeasible, rows that
/// can't all hold, each of them needed, in their order.
#[derive(Clone, Debug, PartialEq)]
pub struct Conflict {
    pub outcome: Outcome,
    pub rows: Vec<i32>,
    /// Of each level of the [`Parts`] that it narrowed by first, as many as
    /// it reached, the parts that it kept, ascending, and whether every solve
    /// of that level ended, so that each is needed with the others; none of
    /// a narrowing by rows alone.
    pub kept: Vec<Vec<i32>>,
    pub needed: Vec<bool>,
    /// The deterministic time, the most conflicts of a solve, and the solves.
    pub work: f64,
    pub conflicts: i64,
    pub solves: i32,
}

/// What the rows are parts of, which [`narrow_by`] drops whole before it
/// drops rows (cpsat.h's `Parts`): levels, coarsest first, `counts[l]` the
/// parts of level l, and of each level each row's parts in compressed sparse
/// rows, row r of level l of the parts
/// `parts[starts[l * (rows + 1) + r]..starts[l * (rows + 1) + r + 1]]`, each
/// level's offsets running on from the last's.
#[derive(Clone, Copy, Debug)]
pub struct Parts<'a> {
    pub starts: &'a [i64],
    pub parts: &'a [i32],
    pub counts: &'a [i32],
}

impl Parts<'_> {
    /// No levels: a narrowing by rows alone.
    pub const NONE: Parts<'static> = Parts {
        starts: &[],
        parts: &[],
        counts: &[],
    };

    /// Whether it has no levels.
    pub fn is_empty(&self) -> bool {
        self.counts.is_empty()
    }
}

/// Why a call gave no result.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Fault {
    /// The solver failed, with its message: arrays that disagree, a row that
    /// the box could overflow, or a point that breaks a row.
    Failed(String),
    /// The solver's C++ raised an exception, which the C ABI caught: it ran
    /// out of memory, or it raised another.
    Raised(String),
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Fault::Failed(message) | Fault::Raised(message) => f.write_str(message),
        }
    }
}

impl std::error::Error for Fault {}

/// Minimizes `objective` over `rows`, from `hint`, one value per column
/// where given (empty where not), within `budget` of deterministic time and
/// `limits` (cpsat.h's `Minimize`): the minimum over the box, never
/// unbounded.
pub fn minimize(
    rows: &Rows<'_>,
    objective: &Objective<'_>,
    hint: &[i64],
    budget: f64,
    limits: SolveLimits,
) -> Result<Solution, Fault> {
    let given = ffi::Rows::of(rows);
    // SAFETY: every array that the call reads is a slice that outlives it,
    // and the result is the solver's until `Owned` releases it.
    let result = Owned(unsafe {
        ffi::LedareCpsatMinimize(
            &given,
            ffi::Int32s::of(objective.columns),
            ffi::Int64s::of(objective.costs),
            ffi::Int64s::of(hint),
            budget,
            ffi::SolveLimits::of(limits),
        )
    });
    result.fault()?;
    Ok(Solution {
        outcome: result.outcome(),
        objective: result.0.objective,
        point: result.int64s(&result.0.point),
        work: result.0.work,
        conflicts: result.0.conflicts,
    })
}

/// Solves `levels` over `rows` within `budget` of deterministic time, each
/// solve within `limits` (cpsat.h's `Solve`): the first objective from
/// nothing, and each level after it from the point before it.
pub fn solve(
    rows: &Rows<'_>,
    levels: &Levels<'_>,
    budget: f64,
    limits: SolveLimits,
) -> Result<Solved, Fault> {
    let given = ffi::Rows::of(rows);
    let levels = ffi::Levels::of(levels);
    // SAFETY: as in `minimize`.
    let result = Owned(unsafe {
        ffi::LedareCpsatSolve(&given, &levels, budget, ffi::SolveLimits::of(limits))
    });
    result.fault()?;
    Ok(Solved {
        outcome: result.outcome(),
        level: result.0.level,
        optima: result.int64s(&result.0.optima),
        point: result.int64s(&result.0.point),
        work: result.0.work,
        conflicts: result.0.conflicts,
        solves: result.0.solves,
    })
}

/// Narrows infeasible `rows` to rows that can't all hold, each of them
/// needed, within `budget` of deterministic time, each solve within
/// `limits` (cpsat.h's `Narrow`), by rows alone.
pub fn narrow(rows: &Rows<'_>, budget: f64, limits: SolveLimits) -> Result<Conflict, Fault> {
    narrow_by(rows, &Parts::NONE, budget, limits)
}

/// [`narrow`], by each level of `parts` first, whole parts at a time
/// (cpsat.h's `Narrow`).
pub fn narrow_by(
    rows: &Rows<'_>,
    parts: &Parts<'_>,
    budget: f64,
    limits: SolveLimits,
) -> Result<Conflict, Fault> {
    let given = ffi::Rows::of(rows);
    let parts = ffi::Parts::of(parts);
    // SAFETY: as in `minimize`.
    let result = Owned(unsafe {
        ffi::LedareCpsatNarrow(&given, &parts, budget, ffi::SolveLimits::of(limits))
    });
    result.fault()?;
    let starts = result.int64s(&result.0.kept_starts);
    let kept_parts = result.int32s(&result.0.kept);
    let kept = starts
        .windows(2)
        .map(|w| {
            let (from, to) = (
                usize::try_from(w[0]).expect("an offset from 0"),
                usize::try_from(w[1]).expect("an offset from 0"),
            );
            kept_parts[from..to].to_vec()
        })
        .collect();
    Ok(Conflict {
        outcome: result.outcome(),
        rows: result.int32s(&result.0.rows),
        kept,
        needed: result
            .int32s(&result.0.needed)
            .into_iter()
            .map(|n| n != 0)
            .collect(),
        work: result.0.work,
        conflicts: result.0.conflicts,
        solves: result.0.solves,
    })
}

/// The deterministic time and the conflicts that CP-SAT's parameters give
/// a solve within `limits` with `spent` of `budget` gone, read back from
/// them (cpsat.h's `SolveParametersOf`); none where the budget is gone. A
/// seam for the tests, which hold a call's limits to be what CP-SAT is
/// given.
pub fn solve_parameters_of(
    budget: f64,
    spent: f64,
    limits: SolveLimits,
) -> Result<Option<SolveLimits>, Fault> {
    let mut found = ffi::SolveLimits::of(SolveLimits::DEFAULT);
    // SAFETY: the call writes `found`, a value of its own C layout, and
    // reads nothing of the caller's.
    match unsafe {
        ffi::LedareCpsatSolveParametersOf(budget, spent, ffi::SolveLimits::of(limits), &mut found)
    } {
        0 => Ok(None),
        1 => Ok(Some(SolveLimits {
            work: found.work,
            conflicts: found.conflicts,
            workers: found.workers,
        })),
        _ => Err(Fault::Raised("the solver's C++ raised an exception".into())),
    }
}

/// The `cp_model_probing_level` that CP-SAT's parameters set for `limits` and
/// `parallel`, read back from them (cpsat.h's `SolveProbingLevelOf`). A seam
/// for the tests.
pub fn solve_probing_level_of(limits: SolveLimits, parallel: bool) -> Result<i32, Fault> {
    let mut found = -1;
    // SAFETY: the call writes `found` and reads nothing else of the caller's.
    match unsafe {
        ffi::LedareCpsatSolveProbingLevelOf(
            ffi::SolveLimits::of(limits),
            i32::from(parallel),
            &mut found,
        )
    } {
        1 => Ok(found),
        _ => Err(Fault::Raised("the solver's C++ raised an exception".into())),
    }
}

/// cpsat.h's constants as the C++ holds them, which [`BOX`], [`NO_LOWER`],
/// [`NO_UPPER`], [`WORK_LIMIT`], [`CONFLICT_LIMIT`] and [`WORKERS`] copy,
/// for the tests that hold the copies to them.
pub fn native_constants() -> (i64, i64, i64, f64, i64, i32) {
    // SAFETY: the call reads and writes nothing of the caller's.
    let found = unsafe { ffi::LedareCpsatConstantsOf() };
    (
        found.r#box,
        found.no_lower,
        found.no_upper,
        found.work_limit,
        found.conflict_limit,
        found.workers,
    )
}

/// A result of the C ABI's, which the solver owns until this releases it.
struct Owned(ffi::Result);

impl Owned {
    /// Why the call gave no result, where it gave none.
    fn fault(&self) -> Result<(), Fault> {
        let fault: fn(String) -> Fault = match self.0.status {
            0 => return Ok(()),
            1 => Fault::Failed,
            2 => Fault::Raised,
            other => panic!("cpsat_c.h has no status {other}"),
        };
        let message = if self.0.error_size == 0 {
            String::new()
        } else {
            // SAFETY: the message is the solver's `error_size` bytes, valid
            // until `drop`.
            let bytes =
                unsafe { std::slice::from_raw_parts(self.0.error.cast::<u8>(), self.0.error_size) };
            String::from_utf8_lossy(bytes).into_owned()
        };
        Err(fault(message))
    }

    fn outcome(&self) -> Outcome {
        match self.0.outcome {
            0 => Outcome::Optimal,
            1 => Outcome::Infeasible,
            2 => Outcome::Unanchored,
            3 => Outcome::WorkLimit,
            4 => Outcome::Budget,
            5 => Outcome::ConflictLimit,
            other => panic!("cpsat.h has no outcome {other}"),
        }
    }

    /// The values of one of the result's arrays, copied.
    fn int64s(&self, values: &ffi::Int64s) -> Vec<i64> {
        if values.size == 0 {
            return Vec::new();
        }
        // SAFETY: the array is the solver's `size` values, valid until `drop`.
        unsafe { std::slice::from_raw_parts(values.data, values.size) }.to_vec()
    }

    /// As `int64s`, of int32 values.
    fn int32s(&self, values: &ffi::Int32s) -> Vec<i32> {
        if values.size == 0 {
            return Vec::new();
        }
        // SAFETY: as in `int64s`.
        unsafe { std::slice::from_raw_parts(values.data, values.size) }.to_vec()
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: the result is the solver's, released once, here.
        unsafe { ffi::LedareCpsatFree(&mut self.0) }
    }
}

/// cpsat_c.h's declarations.
mod ffi {
    use super::{c_char, c_void};

    #[repr(C)]
    pub struct Int64s {
        pub data: *const i64,
        pub size: usize,
    }

    impl Int64s {
        pub fn of(values: &[i64]) -> Int64s {
            Int64s {
                data: values.as_ptr(),
                size: values.len(),
            }
        }
    }

    #[repr(C)]
    pub struct Int32s {
        pub data: *const i32,
        pub size: usize,
    }

    impl Int32s {
        pub fn of(values: &[i32]) -> Int32s {
            Int32s {
                data: values.as_ptr(),
                size: values.len(),
            }
        }
    }

    #[repr(C)]
    pub struct Rows {
        starts: Int64s,
        columns: Int32s,
        coefficients: Int64s,
        lower: Int64s,
        upper: Int64s,
        column_lower: Int64s,
        column_upper: Int64s,
        enforcement_column: Int32s,
        enforcement_negated: Int32s,
    }

    impl Rows {
        pub fn of(rows: &super::Rows<'_>) -> Rows {
            Rows {
                starts: Int64s::of(rows.starts),
                columns: Int32s::of(rows.columns),
                coefficients: Int64s::of(rows.coefficients),
                lower: Int64s::of(rows.lower),
                upper: Int64s::of(rows.upper),
                column_lower: Int64s::of(rows.column_lower),
                column_upper: Int64s::of(rows.column_upper),
                enforcement_column: Int32s::of(rows.enforcement_column),
                enforcement_negated: Int32s::of(rows.enforcement_negated),
            }
        }
    }

    #[repr(C)]
    pub struct Levels {
        lead_starts: Int64s,
        lead_columns: Int32s,
        lead_costs: Int64s,
        ties: Int32s,
        before_starts: Int64s,
        before: Int32s,
        after_starts: Int64s,
        after: Int32s,
    }

    impl Levels {
        pub fn of(levels: &super::Levels<'_>) -> Levels {
            Levels {
                lead_starts: Int64s::of(levels.lead_starts),
                lead_columns: Int32s::of(levels.lead_columns),
                lead_costs: Int64s::of(levels.lead_costs),
                ties: Int32s::of(levels.ties),
                before_starts: Int64s::of(levels.before_starts),
                before: Int32s::of(levels.before),
                after_starts: Int64s::of(levels.after_starts),
                after: Int32s::of(levels.after),
            }
        }
    }

    #[repr(C)]
    pub struct Parts {
        starts: Int64s,
        parts: Int32s,
        counts: Int32s,
    }

    impl Parts {
        pub fn of(parts: &super::Parts<'_>) -> Parts {
            Parts {
                starts: Int64s::of(parts.starts),
                parts: Int32s::of(parts.parts),
                counts: Int32s::of(parts.counts),
            }
        }
    }

    #[repr(C)]
    pub struct SolveLimits {
        pub work: f64,
        pub conflicts: i64,
        pub workers: i32,
    }

    impl SolveLimits {
        pub fn of(limits: super::SolveLimits) -> SolveLimits {
            SolveLimits {
                work: limits.work,
                conflicts: limits.conflicts,
                workers: limits.workers,
            }
        }
    }

    #[repr(C)]
    pub struct Constants {
        pub r#box: i64,
        pub no_lower: i64,
        pub no_upper: i64,
        pub work_limit: f64,
        pub conflict_limit: i64,
        pub workers: i32,
    }

    #[repr(C)]
    pub struct Result {
        pub status: i32,
        pub error: *const c_char,
        pub error_size: usize,
        pub outcome: i32,
        pub objective: i64,
        pub level: i32,
        pub point: Int64s,
        pub optima: Int64s,
        pub rows: Int32s,
        pub kept_starts: Int64s,
        pub kept: Int32s,
        pub needed: Int32s,
        pub work: f64,
        pub conflicts: i64,
        pub solves: i32,
        pub owner: *mut c_void,
    }

    unsafe extern "C" {
        pub fn LedareCpsatConstantsOf() -> Constants;
        pub fn LedareCpsatMinimize(
            rows: *const Rows,
            objective_columns: Int32s,
            objective_costs: Int64s,
            hint: Int64s,
            budget: f64,
            limits: SolveLimits,
        ) -> Result;
        pub fn LedareCpsatSolve(
            rows: *const Rows,
            levels: *const Levels,
            budget: f64,
            limits: SolveLimits,
        ) -> Result;
        pub fn LedareCpsatNarrow(
            rows: *const Rows,
            parts: *const Parts,
            budget: f64,
            limits: SolveLimits,
        ) -> Result;
        pub fn LedareCpsatSolveParametersOf(
            budget: f64,
            spent: f64,
            limits: SolveLimits,
            parameters: *mut SolveLimits,
        ) -> i32;
        pub fn LedareCpsatSolveProbingLevelOf(
            limits: SolveLimits,
            parallel: i32,
            probing_level: *mut i32,
        ) -> i32;
        pub fn LedareCpsatFree(result: *mut Result);
    }
}

#[cfg(test)]
#[path = "cpsat_tests.rs"]
mod tests;
