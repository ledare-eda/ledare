// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metric solve (`IntegerMetric`; decisions/routing.md, "The
//! metric solve runs CP-SAT, ..."): its rows as the native solver takes
//! them, its three calls (`minimum`, `anchored`, `solve`), the points that
//! its minima stood at, which bound every later minimum from above
//! (`least_found`; "A clearance proof is sought only where ..."), and the
//! conflict that an infeasible solve narrows to, with its certificate (the
//! crate `certificates`; "An infeasible lowering reports a conflict:
//! ..."). Its work, a double, is added up in the order of its solves,
//! against its budget ("Budget the metric solve's work in CP-SAT's
//! deterministic time and its conflicts, ..."): the same additions in the
//! same order give the same bits, so the order of the solves is part of
//! the result (proposals/done/lowering_in_rust.md, "Exactness"). It keeps
//! too what each kind of its calls spent (`spent`, the crate `work`'s
//! records), which a failure at a limit names, so that it says which calls
//! spent the work. Its budget and each solve's limits are its [`Limits`],
//! which its solver gives it: a build's the defaults, a tool's those that
//! the program's flags give (lower.rs).
//!
//! The solver is a parameter ([`Solver`]), so that another backend could
//! stand in: [`Native`] calls cpsat.h through the crate `cpsat`, [`Traced`]
//! records each call as a trace's `native` event holds it (trace.proto),
//! and a test may answer in the native solver's place. The solver is also
//! told of each metric built ([`Model`]) and of each of its calls with what
//! it gave ([`Called`]), which a trace records, and which the others
//! ignore. A failure is data ([`Error`]), its text composed here
//! ([`Error::message`]) but for a conflict's and a work limit's, which
//! their fields render, in Python (metric.py's `Conflict.describe`,
//! failures.py's `work_limit`). Its rows and its conflict, plain data, are
//! the crate `conflicts`', and the records of its work the crate `work`'s,
//! which it re-exports.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use certificates::{Boxed, Taken};
pub use conflicts::{
    CENTRE, CHOICE, Conflict, Held, KeptParts, Part, Parts, Row, SITE, edge_of, point_of,
};
use num_bigint::BigInt;
use sha2::{Digest, Sha256};
pub use work::{Limit, Limited, Spent};

/// The deterministic time, in CP-SAT's units, that a metric's solves may
/// take in all, and a `Constraints`' metrics in turn, a build's (`BUDGET`).
pub const BUDGET: f64 = 200.0;

/// The most deterministic time, in CP-SAT's units, that one solve of a
/// conflict's narrowing may take, a build's, where the work limit is more
/// (`Limits::narrow`): a narrowing's search can descend a decision level a
/// value without another conflict, its memory growing with its work
/// (third_party/ortools/README.md), which the conflict limit doesn't stop.
/// A tool that asks for another work limit asks for a narrowing's in the
/// same proportion (`Limits::narrow_of`).
pub const NARROW_WORK_LIMIT: f64 = 10.0;

/// The limits of the lowering's solves (decisions/routing.md,
/// "Budget the metric solve's work in CP-SAT's deterministic time and its
/// conflicts, ..."): the deterministic time, in CP-SAT's units, and the
/// conflicts that one solve may take (`work`, `conflicts`), the
/// deterministic time that a metric's solves may take in all, a
/// `Constraints`' metrics in turn (`budget`), the CP-SAT workers for
/// branching solves (`workers`), and the deterministic time that one solve
/// of a conflict's narrowing may take where the work limit is more
/// (`narrow`), which a trace records, as a trace written before it was
/// solved without, its narrowings at the work limit. A build's are the defaults
/// ([`Limits::DEFAULT`]); a tool that a designer runs may give others, as
/// the program's flags, which every result of its names (lower.rs), so
/// that its solve is never taken for a build's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    pub work: f64,
    pub conflicts: i64,
    pub budget: f64,
    pub workers: i32,
    pub narrow: f64,
}

impl Limits {
    /// A build's: [`cpsat::WORK_LIMIT`], [`cpsat::CONFLICT_LIMIT`] and
    /// [`cpsat::WORKERS`] a solve, [`BUDGET`] a metric and
    /// [`NARROW_WORK_LIMIT`] a solve of a narrowing.
    pub const DEFAULT: Limits = Limits {
        work: cpsat::WORK_LIMIT,
        conflicts: cpsat::CONFLICT_LIMIT,
        budget: BUDGET,
        workers: cpsat::WORKERS,
        narrow: NARROW_WORK_LIMIT,
    };

    /// The deterministic time that one solve of a conflict's narrowing may
    /// take where `work` is the work limit asked for, a positive, finite
    /// double: [`NARROW_WORK_LIMIT`] at a build's, [`cpsat::WORK_LIMIT`],
    /// and in proportion to it at any other, `work` times their ratio, as a
    /// tool that raises the work limit raises the narrowing's with it
    /// (decisions/routing.md, "Budget the metric solve's work in CP-SAT's
    /// deterministic time and its conflicts, ..."). The ratio is taken
    /// first, so that no product passes a double's range; a work limit so
    /// small that its fifth rounds to nothing gives the least positive
    /// double, as a narrowing's limit is positive.
    pub fn narrow_of(work: f64) -> f64 {
        const RATIO: f64 = NARROW_WORK_LIMIT / cpsat::WORK_LIMIT;
        let narrow = work * RATIO;
        if narrow > 0.0 {
            narrow
        } else {
            f64::from_bits(1)
        }
    }

    /// What one solve may take, as the native solver takes it.
    pub fn solve(&self) -> cpsat::SolveLimits {
        cpsat::SolveLimits {
            work: self.work,
            conflicts: self.conflicts,
            workers: self.workers,
        }
    }

    /// What one solve of a conflict's narrowing may take: a solve's limits,
    /// but `narrow` where that is the lesser work, so that a narrowing
    /// stopped there is stopped at its work limit, and one that the budget
    /// left stops below it at the budget.
    pub fn narrowing(&self) -> cpsat::SolveLimits {
        cpsat::SolveLimits {
            work: self.work.min(self.narrow),
            ..self.solve()
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// The prefix of other binaries (`BINARY`).
pub const BINARY: &str = "$binary.";

/// The reason of a bound of the box that the solver's coordinates stand in,
/// where a conflict needs it.
pub const BOX_REASON: &str = "the box that the metric solver's coordinates stand in";

/// Whether `name` is a binary's: a choice's, a construction site's, or
/// another's (`binary`). A row's enforcement literal is a binary's.
pub fn binary(name: &str) -> bool {
    name.starts_with(CHOICE) || name.starts_with(BINARY) || name.starts_with(SITE)
}

/// Variables that others determine (`Determined`): the others, and these.
pub type Determined = (Vec<String>, Vec<String>);

/// What a call of the metric failed with: each variant a failure's class,
/// with what it holds.
#[derive(Clone, Debug, PartialEq)]
pub enum Error {
    /// A ConstraintError: with a conflict, or without, of its kind and the
    /// constraint's reason. The conflict is boxed, so that every call's
    /// result stays small.
    Constraint {
        held: Option<Held>,
        reason: String,
        conflict: Option<Box<Conflict>>,
    },
    /// An Unanchored, of its names, sorted.
    Unanchored(Vec<String>),
    /// A BoxDependent, of its names, as given.
    BoxDependent(Vec<String>),
    /// A WorkLimit: a solve met its work limit or its conflict limit: what
    /// it solved, the limit at its value and what the metric's calls had
    /// spent (`IntegerMetric::work_limit`). Boxed, as the conflict is.
    WorkLimit(Box<Limited>),
    /// An OutOfBudget, a WorkLimit: the budget ran out, at its value, and
    /// what the metric's calls had spent (`IntegerMetric::out_of_budget`).
    OutOfBudget(Box<Limited>),
    /// A Fault: a fault of the solver, or of the lowering's own, as an
    /// objective's term of no variable (`objective_of`).
    Fault(String),
    /// A LayoutError, a refusal of the request, in its words: a value
    /// derived from it past the 64 bits in which the solve holds a
    /// difference, a bound or a coefficient, or a coefficient's sum by
    /// variable (the crate `constraints`' `add` and `row`), or a conflict
    /// whose text can't be written, refused where its error is made
    /// (`Error::of`). It ends the lowering: no room's search or build goes
    /// on past it, as more room can't cure it (decisions/routing.md,
    /// "A room's search and its builds go on only past a conflict of the
    /// constraints, ..."), and the entries give it as lowering.proto's
    /// `Refused`, of kind REQUEST.
    Refused(String),
}

impl Error {
    /// A ConstraintError of `held`, of the constraint's `reason`.
    pub fn held(held: Held, reason: &str) -> Error {
        Error::Constraint {
            held: Some(held),
            reason: reason.to_string(),
            conflict: None,
        }
    }

    /// A ConstraintError of `conflict` (metric.py's `ConstraintError.of`);
    /// refused, a refusal of the request, where its text can't be written
    /// (`Conflict::unwritable`), where its error is made, so that no error
    /// holds one (proposals/done/lowering_in_rust.md, "Exactness").
    pub fn of(conflict: Conflict) -> Error {
        if let Some(why) = conflict.unwritable() {
            return Error::Refused(why);
        }
        Error::Constraint {
            held: None,
            reason: String::new(),
            conflict: Some(Box::new(conflict)),
        }
    }

    /// Its message, the failure's text; None for a conflict's and a work
    /// limit's, which their fields render, in Python (metric.py's
    /// `Conflict.describe`, failures.py's `work_limit`).
    pub fn message(&self) -> Option<String> {
        Some(match self {
            Error::Constraint {
                held: Some(held),
                reason,
                ..
            } => held.text(reason),
            Error::Constraint { held: None, .. } | Error::WorkLimit(_) | Error::OutOfBudget(_) => {
                return None;
            }
            Error::Unanchored(names) => format!(
                "no lower anchor for {}; add a spatial relation to a terminal or \
                 placed object",
                listed(names)
            ),
            Error::BoxDependent(names) => format!(
                "the values that the metric solve found for {} hold only with other \
                 coordinates beyond half its box, which nothing anchors: the box \
                 decides them",
                listed(names)
            ),
            Error::Fault(message) | Error::Refused(message) => message.clone(),
        })
    }
}

/// `names` as Python writes a list of them.
pub fn listed(names: &[String]) -> String {
    let words: Vec<String> = names.iter().map(|n| ledare_literals::quoted(n)).collect();
    format!("[{}]", words.join(", "))
}

fn fault(message: &str) -> Error {
    Error::Fault(format!(
        "the metric solver failed: {message}: a fault of the solver, not contradictory \
         geometry"
    ))
}

/// `a + b - 2 c`; 0 for no terms, as metric.py's `_expression` writes
/// terms.
fn expression(terms: &[(String, i64)]) -> String {
    let mut words = String::new();
    for (i, (name, k)) in terms.iter().enumerate() {
        let sign = match (i, *k < 0) {
            (0, true) => "-",
            (0, false) => "",
            (_, true) => " - ",
            (_, false) => " + ",
        };
        let times = if k.unsigned_abs() == 1 {
            String::new()
        } else {
            format!("{} ", k.unsigned_abs())
        };
        words += &format!("{sign}{times}{name}");
    }
    if words.is_empty() { "0".into() } else { words }
}

/// The native solver's three calls, which the metric makes (cpsat.h), each
/// within the budget left and the limits of each solve that the metric gives
/// it; and the limits of the metrics that it serves.
pub trait Solver {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault>;

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault>;

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault>;

    /// `narrow`, by each level of `parts` first (cpsat.h's `Narrow`): as
    /// `narrow` where it has none, and, of a solver that answers in the
    /// native solver's place without them, as `narrow` whatever they are.
    fn narrow_by(
        &mut self,
        rows: &cpsat::Rows<'_>,
        parts: &cpsat::Parts<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        let _ = parts;
        self.narrow(rows, budget, limits)
    }

    /// The limits that each metric that this solver serves is held to,
    /// which it takes as it is built (`IntegerMetric::new`): a build's,
    /// but where a request's solver holds those that the program was given
    /// (traces.rs's `Recorder`).
    fn limits(&self) -> Limits {
        Limits::DEFAULT
    }

    /// The parts of the drawing that each metric that this solver serves
    /// narrows a conflict by first, which it takes as it is built: none,
    /// but where a request's solver holds those that the request gives
    /// (traces.rs's `Recorder`; lowering.proto's `Parts`).
    fn parts(&self) -> Option<Arc<Parts>> {
        None
    }

    /// The metric that this solver serves, as built, with the work that it
    /// carries in (a trace's `model` event); nothing but in a trace.
    fn built(&mut self, _model: &Model<'_>) {}

    /// A call of the metric's that no other of its calls made, with its
    /// arguments and what it gave (a trace's `solve`, `minimum`,
    /// `anchored` or `conflict` event); nothing but in a trace.
    fn called(&mut self, _call: &Called<'_>) {}
}

/// A metric as built, as a trace's `model` event holds it
/// (`IntegerMetric::new`): its variables, sorted, its rows, its grid,
/// the binaries of its choices, the variables that others determine, the
/// work that it carries in from the metric before it, which
/// `Constraints::settle` gives it, 0 for any other, its limits, and the
/// parts that it narrows a conflict by first, where it has any.
#[derive(Clone, Copy, Debug)]
pub struct Model<'a> {
    pub names: &'a [String],
    pub rows: &'a [Row],
    pub grid: i64,
    pub choices: &'a BTreeSet<String>,
    pub determined: &'a [Determined],
    pub work: f64,
    pub limits: Limits,
    pub parts: Option<&'a Parts>,
}

/// A call of a metric's, with each argument as given and what it gave,
/// as a trace records it: `solve`, `minimum`, `anchored` or `conflict`.
#[derive(Clone, Copy, Debug)]
pub enum Called<'a> {
    Solve {
        objective: &'a [(String, i64)],
        extent: Option<&'a [(String, i64)]>,
        ties: &'a [String],
        rest: bool,
        narrow: bool,
        levels: &'a [(String, Vec<(String, i64)>)],
        preference: Option<&'a [(String, i64)]>,
        result: &'a Result<Vec<(String, i64)>, Error>,
    },
    Minimum {
        terms: &'a [(String, i64)],
        result: &'a Result<i64, Error>,
    },
    Anchored {
        values: &'a [(String, i128)],
        result: &'a Result<bool, Error>,
    },
    Conflict {
        result: &'a Result<Conflict, Error>,
    },
}

/// The native solver, CP-SAT behind cpsat.h.
#[derive(Clone, Copy, Debug, Default)]
pub struct Native;

impl Solver for Native {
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
}

/// A call of the native solver as a trace's `native` event holds it
/// (trace.proto): its entry, a SHA-256 of each array's bytes as they lie,
/// the budget, and what came back, each where its entry's result has it, or
/// the fault's message.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Call {
    pub entry: &'static str,
    pub arrays: Vec<[u8; 32]>,
    pub budget: f64,
    pub error: String,
    pub outcome: Option<cpsat::Outcome>,
    pub level: i64,
    pub objective: i64,
    pub optima: Vec<i64>,
    pub point: Option<[u8; 32]>,
    pub rows: Vec<i32>,
    /// A narrowing's kept parts, by level, and whether each level's solves
    /// all ended (`cpsat::Conflict`'s `kept` and `needed`).
    pub kept: Vec<Vec<i32>>,
    pub needed: Vec<bool>,
    pub work: f64,
    pub conflicts: i64,
    pub solves: i64,
}

fn hash64(values: &[i64]) -> [u8; 32] {
    let mut digest = Sha256::new();
    for v in values {
        digest.update(v.to_le_bytes());
    }
    digest.finalize().into()
}

fn hash32(values: &[i32]) -> [u8; 32] {
    let mut digest = Sha256::new();
    for v in values {
        digest.update(v.to_le_bytes());
    }
    digest.finalize().into()
}

/// The hashes of the rows' arrays, those of their enforcement literals after
/// the rest where they have any, so that a plain model's call is recorded as
/// it was before rows had them.
fn row_hashes(rows: &cpsat::Rows<'_>) -> Vec<[u8; 32]> {
    let mut hashes = vec![
        hash64(rows.starts),
        hash32(rows.columns),
        hash64(rows.coefficients),
        hash64(rows.lower),
        hash64(rows.upper),
        hash64(rows.column_lower),
        hash64(rows.column_upper),
    ];
    if !rows.enforcement_column.is_empty() || !rows.enforcement_negated.is_empty() {
        hashes.extend([
            hash32(rows.enforcement_column),
            hash32(rows.enforcement_negated),
        ]);
    }
    hashes
}

/// A solver that records each call (`calls`) before it answers as `inner`
/// does, for a trace.
#[derive(Debug, Default)]
pub struct Traced<S> {
    pub inner: S,
    pub calls: Vec<Call>,
}

impl<S: Solver> Solver for Traced<S> {
    fn minimize(
        &mut self,
        rows: &cpsat::Rows<'_>,
        objective: &cpsat::Objective<'_>,
        hint: &[i64],
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solution, cpsat::Fault> {
        let mut arrays = row_hashes(rows);
        arrays.extend([
            hash32(objective.columns),
            hash64(objective.costs),
            hash64(hint),
        ]);
        let found = self.inner.minimize(rows, objective, hint, budget, limits);
        let mut call = Call {
            entry: "minimize",
            arrays,
            budget,
            ..Call::default()
        };
        match &found {
            Ok(s) => {
                call.outcome = Some(s.outcome);
                call.objective = s.objective;
                call.point = Some(hash64(&s.point));
                call.work = s.work;
                call.conflicts = s.conflicts;
            }
            Err(f) => call.error = f.to_string(),
        }
        self.calls.push(call);
        found
    }

    fn solve(
        &mut self,
        rows: &cpsat::Rows<'_>,
        levels: &cpsat::Levels<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Solved, cpsat::Fault> {
        let mut arrays = row_hashes(rows);
        arrays.extend([
            hash64(levels.lead_starts),
            hash32(levels.lead_columns),
            hash64(levels.lead_costs),
            hash32(levels.ties),
            hash64(levels.before_starts),
            hash32(levels.before),
            hash64(levels.after_starts),
            hash32(levels.after),
        ]);
        let found = self.inner.solve(rows, levels, budget, limits);
        let mut call = Call {
            entry: "solve",
            arrays,
            budget,
            ..Call::default()
        };
        match &found {
            Ok(s) => {
                call.outcome = Some(s.outcome);
                call.level = i64::from(s.level);
                call.optima = s.optima.clone();
                call.point = Some(hash64(&s.point));
                call.work = s.work;
                call.conflicts = s.conflicts;
                call.solves = i64::from(s.solves);
            }
            Err(f) => call.error = f.to_string(),
        }
        self.calls.push(call);
        found
    }

    fn narrow(
        &mut self,
        rows: &cpsat::Rows<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        self.narrow_by(rows, &cpsat::Parts::NONE, budget, limits)
    }

    /// Recorded as `narrow` is, the parts' arrays' hashes after the rows'
    /// where it has any, so that a narrowing by rows alone is recorded as
    /// it was before parts were given.
    fn narrow_by(
        &mut self,
        rows: &cpsat::Rows<'_>,
        parts: &cpsat::Parts<'_>,
        budget: f64,
        limits: cpsat::SolveLimits,
    ) -> Result<cpsat::Conflict, cpsat::Fault> {
        let mut arrays = row_hashes(rows);
        if !parts.is_empty() {
            arrays.extend([
                hash64(parts.starts),
                hash32(parts.parts),
                hash32(parts.counts),
            ]);
        }
        let found = self.inner.narrow_by(rows, parts, budget, limits);
        let mut call = Call {
            entry: "narrow",
            arrays,
            budget,
            ..Call::default()
        };
        match &found {
            Ok(c) => {
                call.outcome = Some(c.outcome);
                call.rows = c.rows.clone();
                call.kept = c.kept.clone();
                call.needed = c.needed.clone();
                call.work = c.work;
                call.conflicts = c.conflicts;
                call.solves = i64::from(c.solves);
            }
            Err(f) => call.error = f.to_string(),
        }
        self.calls.push(call);
        found
    }

    fn limits(&self) -> Limits {
        self.inner.limits()
    }

    fn parts(&self) -> Option<Arc<Parts>> {
        self.inner.parts()
    }
}

/// Rows in compressed sparse rows, their bounds and their columns', as the
/// native solver takes them: each row's terms with a name's coefficients
/// added up, in the order of their first, and those of 0 left out; NO_UPPER
/// where a row has no upper bound; a binary's column from 0 to 1, any
/// other's free; and each row's enforcement literal, its column, -1 for
/// none, and 1 where negated, else 0, none at all where no row has one, a
/// plain model.
#[derive(Clone, Debug)]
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
    fn of(rows: &[Row], names: &[String]) -> Arrays {
        let index = indices(names);
        let mut starts = vec![0];
        let (mut columns, mut coefficients) = (Vec::new(), Vec::new());
        for row in rows {
            // In 128 bits: a row's coefficients of one name may pass 64
            // bits before they cancel.
            let mut summed: Vec<(usize, i128)> = Vec::new();
            for (name, k) in &row.terms {
                let column = index[name.as_str()];
                match summed.iter_mut().find(|(c, _)| *c == column) {
                    Some((_, total)) => *total += i128::from(*k),
                    None => summed.push((column, i128::from(*k))),
                }
            }
            for (column, k) in summed {
                if k != 0 {
                    columns.push(i32::try_from(column).expect("a column of 32 bits"));
                    // Request-derived coefficients pass `constraints::row`,
                    // which refuses a summed coefficient past 64 bits;
                    // fixed rows use only coefficients of magnitude <= 2.
                    // A sum past this bound is therefore an internal fault.
                    coefficients.push(
                        i64::try_from(k).expect("a row's summed coefficient must fit in 64 bits"),
                    );
                }
            }
            starts.push(i64::try_from(columns.len()).expect("a count of 64 bits"));
        }
        let (mut enforcement_column, mut enforcement_negated) = (Vec::new(), Vec::new());
        if rows.iter().any(|r| r.enforcement.is_some()) {
            for row in rows {
                let (column, negated) = match &row.enforcement {
                    Some((name, negated)) => (
                        i32::try_from(index[name.as_str()]).expect("a column of 32 bits"),
                        i32::from(*negated),
                    ),
                    None => (-1, 0),
                };
                enforcement_column.push(column);
                enforcement_negated.push(negated);
            }
        }
        let chosen: Vec<bool> = names.iter().map(|n| binary(n)).collect();
        Arrays {
            starts,
            columns,
            coefficients,
            lower: rows.iter().map(|r| r.lower).collect(),
            upper: rows
                .iter()
                .map(|r| r.upper.unwrap_or(cpsat::NO_UPPER))
                .collect(),
            column_lower: chosen
                .iter()
                .map(|&b| if b { 0 } else { cpsat::NO_LOWER })
                .collect(),
            column_upper: chosen
                .iter()
                .map(|&b| if b { 1 } else { cpsat::NO_UPPER })
                .collect(),
            enforcement_column,
            enforcement_negated,
        }
    }

    fn rows(&self) -> cpsat::Rows<'_> {
        cpsat::Rows {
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

    /// Whether every column of `point` lies within its own bounds, or the
    /// box where it has none: where the minimum ranges.
    fn boxed(&self, point: &[i64]) -> bool {
        point.len() == self.column_lower.len()
            && point.iter().enumerate().all(|(c, &v)| {
                let lower = match self.column_lower[c] {
                    cpsat::NO_LOWER => -cpsat::BOX,
                    own => own,
                };
                let upper = match self.column_upper[c] {
                    cpsat::NO_UPPER => cpsat::BOX,
                    own => own,
                };
                lower <= v && v <= upper
            })
    }

    /// The first row that `point` breaks, None where it meets every row,
    /// exactly, in 128 bits, as every point is checked in exact integers
    /// (decisions/routing.md, "The metric solve runs CP-SAT,
    /// ..."); within the box no row's terms pass 64 bits (cpsat.h). A row
    /// that its literal doesn't enforce at `point` holds there.
    fn broken(&self, point: &[i64]) -> Option<usize> {
        (0..self.lower.len()).find(|&r| {
            if let Some(&column) = self.enforcement_column.get(r)
                && column >= 0
                && point[column as usize] != i64::from(self.enforcement_negated[r] == 0)
            {
                return false;
            }
            let (from, to) = (self.starts[r] as usize, self.starts[r + 1] as usize);
            let value: i128 = (from..to)
                .map(|i| {
                    i128::from(self.coefficients[i]) * i128::from(point[self.columns[i] as usize])
                })
                .sum();
            value < i128::from(self.lower[r]) || value > i128::from(self.upper[r])
        })
    }
}

/// Each of `names` by its place, the last place of one that recurs.
fn indices(names: &[String]) -> HashMap<&str, usize> {
    names
        .iter()
        .enumerate()
        .map(|(i, n)| (n.as_str(), i))
        .collect()
}

/// An objective's columns and costs, those of 0 left out. Each term names
/// a variable of the metric's, which its callers' terms do: a request that
/// would give one of no variable is refused where the term is made, as the
/// rows' span's (row_places.rs's `span_held`, `free_rows`). One that a
/// caller's term still names is a Fault, the lowering's own, which names
/// the variable, a failure of its result rather than a crash of its
/// program, as no request can be given its words.
fn objective_of(
    terms: &[(String, i64)],
    index: &HashMap<&str, usize>,
) -> Result<(Vec<i32>, Vec<i64>), Error> {
    let mut columns = Vec::new();
    let mut costs = Vec::new();
    for (n, c) in terms.iter().filter(|(_, c)| *c != 0) {
        let Some(column) = index.get(n.as_str()) else {
            return Err(Error::Fault(format!(
                "an objective's term of {n}, which no row of the metric's names: a fault of \
                 the lowering's own"
            )));
        };
        columns.push(i32::try_from(*column).expect("a column of 32 bits"));
        costs.push(*c);
    }
    Ok((columns, costs))
}

/// `groups` as starts and values.
fn csr(groups: &[Vec<i32>]) -> (Vec<i64>, Vec<i32>) {
    let mut starts = vec![0i64];
    for g in groups {
        starts.push(starts[starts.len() - 1] + g.len() as i64);
    }
    (starts, groups.concat())
}

/// A metric solve of rows over named variables (`IntegerMetric`).
#[derive(Debug)]
pub struct IntegerMetric<S: Solver = Native> {
    /// Its variables, sorted.
    pub names: Vec<String>,
    pub rows: Vec<Row>,
    /// The binaries of the choices that the rows make.
    pub choices: BTreeSet<String>,
    pub determined: Vec<Determined>,
    pub grid: i64,
    /// The deterministic time that its solves have taken, and how many.
    pub work: f64,
    pub solves: i64,
    /// What each kind of its calls of the native solver spent, as `work`
    /// adds up their work, but by kind (`spend`), with what it carried in
    /// from the metrics before it (`Constraints::settle`): what a failure
    /// at a limit names.
    pub spent: Vec<Spent>,
    /// What its solves may take, its solver's as it was built
    /// (`Solver::limits`).
    pub limits: Limits,
    /// The parts of the drawing that it narrows a conflict by first, its
    /// solver's as it was built (`Solver::parts`); none where none are
    /// given.
    pub parts: Option<Arc<Parts>>,
    pub solver: S,
    bounds: HashMap<Vec<(String, i64)>, i64>,
    /// The points that its minima stood at, each meeting every row within
    /// the box, which bound every minimum after them from above
    /// (`least_found`).
    points: Vec<Vec<i64>>,
    /// Each name's column, the last of one that recurs, as `indices` gives.
    index: HashMap<String, usize>,
    arrays: Arrays,
}

impl<S: Solver> IntegerMetric<S> {
    /// The metric of `rows` over `names`, held to `solver`'s limits. Panics,
    /// a fault, where a row's variable isn't among `names`, and where a
    /// row's coefficients of one name add up past 64 bits.
    pub fn new(
        names: &[String],
        rows: Vec<Row>,
        grid: i64,
        choices: BTreeSet<String>,
        determined: Vec<Determined>,
        solver: S,
    ) -> IntegerMetric<S> {
        let mut names = names.to_vec();
        names.sort();
        let arrays = Arrays::of(&rows, &names);
        let index = names
            .iter()
            .enumerate()
            .map(|(i, n)| (n.clone(), i))
            .collect();
        IntegerMetric {
            names,
            rows,
            choices,
            determined,
            grid,
            work: 0.0,
            solves: 0,
            spent: Vec::new(),
            limits: solver.limits(),
            parts: solver.parts().filter(|parts| !parts.is_empty()),
            solver,
            bounds: HashMap::new(),
            points: Vec::new(),
            index,
            arrays,
        }
    }

    /// Tell its solver of it as built, with the work that it carries in
    /// (`Solver::built`), which a trace's `model` event holds; its
    /// `Constraints` tell it once they have set that work.
    pub fn traced(&mut self) {
        let model = Model {
            names: &self.names,
            rows: &self.rows,
            grid: self.grid,
            choices: &self.choices,
            determined: &self.determined,
            work: self.work,
            limits: self.limits,
            parts: self.parts.as_deref(),
        };
        self.solver.built(&model);
    }

    /// The least that `terms` add up to where the rows hold, over the box
    /// (`minimum`), once for each set of terms: a call that the cache
    /// answers calls no solver. Its solver is told of the call
    /// (`Solver::called`).
    pub fn minimum(&mut self, terms: &[(String, i64)]) -> Result<i64, Error> {
        let result = self.minimum_of(terms);
        self.solver.called(&Called::Minimum {
            terms,
            result: &result,
        });
        result
    }

    /// The least that `terms` add up to at the points that its minima
    /// stood at (`least_found`), exact, in 128 bits; None before any
    /// minimum, and where a term's variable isn't its own, which `minimum`
    /// doesn't take. No solver is called and none is told: each point
    /// meets every row and lies in the box, so every minimum of `terms` is
    /// at most this, and a proof that needs more fails without one
    /// (`Constraints::proves`).
    pub fn least_found(&self, terms: &[(String, i64)]) -> Option<i128> {
        let columns: Vec<(usize, i128)> = terms
            .iter()
            .map(|(n, k)| self.index.get(n).map(|&c| (c, i128::from(*k))))
            .collect::<Option<_>>()?;
        self.points
            .iter()
            .map(|point| columns.iter().map(|&(c, k)| k * i128::from(point[c])).sum())
            .min()
    }

    /// Whether a point that meets the rows has `values`, every other
    /// coordinate within half the box (`anchored`). Its solver is told of
    /// the call.
    pub fn anchored(&mut self, values: &[(String, i128)]) -> Result<bool, Error> {
        let result = self.anchored_of(values);
        self.solver.called(&Called::Anchored {
            values,
            result: &result,
        });
        result
    }

    /// The values that minimize each of `levels` in turn, then
    /// `objective`, `extent` and `preference`, then the ties (`solve`, as
    /// `solve_of` says). Its solver is told of the call, not of the
    /// conflict that it narrows to, which the call gives.
    #[allow(clippy::too_many_arguments)]
    pub fn solve(
        &mut self,
        objective: &[(String, i64)],
        extent: Option<&[(String, i64)]>,
        ties: &[String],
        rest: bool,
        narrow: bool,
        levels: &[(String, Vec<(String, i64)>)],
        preference: Option<&[(String, i64)]>,
    ) -> Result<Vec<(String, i64)>, Error> {
        let result = self.solve_of(objective, extent, ties, rest, narrow, levels, preference);
        self.solver.called(&Called::Solve {
            objective,
            extent,
            ties,
            rest,
            narrow,
            levels,
            preference,
            result: &result,
        });
        result
    }

    /// Rows that can't all hold, each of them needed, of rows that the
    /// solver called infeasible (`conflict`, as `conflict_of` says). Its
    /// solver is told of the call.
    pub fn conflict(&mut self) -> Result<Conflict, Error> {
        let result = self.conflict_of();
        self.solver.called(&Called::Conflict { result: &result });
        result
    }

    /// The budget that the solves may still take, of its limits'.
    fn left(&self) -> Result<f64, Error> {
        let left = self.limits.budget - self.work;
        if left <= 0.0 {
            return Err(self.out_of_budget());
        }
        Ok(left)
    }

    /// One call of the native solver of `call`'s kind, which took `units`:
    /// added to its work, in the order of the calls, and to its kind's
    /// (`work::spend`).
    fn spend(&mut self, call: work::Call, units: f64) {
        self.work += units;
        work::spend(&mut self.spent, call, units);
    }

    /// Its budget run out, at its value, with what its calls spent.
    fn out_of_budget(&self) -> Error {
        Error::OutOfBudget(Box::new(Limited {
            what: String::new(),
            limit: Limit::Budget(self.limits.budget),
            spent: self.spent.clone(),
        }))
    }

    /// The limit that the solve of `what` met (`cpsat::Outcome::WorkLimit` or
    /// `cpsat::Outcome::ConflictLimit`), with what its calls spent, the
    /// stopped call's among them.
    fn work_limit(&self, what: String, limit: Limit) -> Error {
        Error::WorkLimit(Box::new(Limited {
            what,
            limit,
            spent: self.spent.clone(),
        }))
    }

    /// `point` by name, in the names' order, after checking it against
    /// every row.
    fn point(&self, point: &[i64]) -> Result<Vec<(String, i64)>, Error> {
        if let Some(broken) = self.arrays.broken(point) {
            return Err(Error::Fault(format!(
                "metric solver returned invalid geometry: {}",
                self.rows[broken].reason
            )));
        }
        assert_eq!(point.len(), self.names.len(), "a value for each name");
        Ok(self
            .names
            .iter()
            .cloned()
            .zip(point.iter().copied())
            .collect())
    }

    /// The least that `terms` add up to where the rows hold, over the box
    /// (`minimum`), once for each set of terms: a call that the cache
    /// answers calls no solver.
    fn minimum_of(&mut self, terms: &[(String, i64)]) -> Result<i64, Error> {
        let mut key: Vec<(String, i64)> = terms.iter().filter(|(_, c)| *c != 0).cloned().collect();
        key.sort();
        if let Some(&found) = self.bounds.get(&key) {
            return Ok(found);
        }
        let index = indices(&self.names);
        let (columns, costs) = objective_of(&key, &index)?;
        let budget = self.left()?;
        let objective = cpsat::Objective {
            columns: &columns,
            costs: &costs,
        };
        let solution = self
            .solver
            .minimize(
                &self.arrays.rows(),
                &objective,
                &[],
                budget,
                self.limits.solve(),
            )
            .map_err(|f| fault(&f.to_string()))?;
        self.spend(work::Call::Minimum, solution.work);
        self.solves += 1;
        match solution.outcome {
            cpsat::Outcome::Infeasible => {
                return Err(Error::held(Held::Unheld, ""));
            }
            cpsat::Outcome::Budget => return Err(self.out_of_budget()),
            cpsat::Outcome::WorkLimit => {
                return Err(self.work_limit(
                    format!("the minimum of {}", expression(&key)),
                    Limit::Work(self.limits.work),
                ));
            }
            cpsat::Outcome::ConflictLimit => {
                return Err(self.work_limit(
                    format!("the minimum of {}", expression(&key)),
                    Limit::Conflicts(self.limits.conflicts),
                ));
            }
            _ => {}
        }
        let values = self.point(&solution.point)?;
        let at: HashMap<&str, i64> = values.iter().map(|(n, v)| (n.as_str(), *v)).collect();
        let least: i128 = key
            .iter()
            .map(|(n, c)| i128::from(*c) * i128::from(at[n.as_str()]))
            .sum();
        let least = i64::try_from(least).expect("a least of 64 bits");
        self.bounds.insert(key, least);
        if self.arrays.boxed(&solution.point) {
            self.points.push(solution.point);
        }
        Ok(least)
    }

    /// Whether a point that meets the rows has `values`, every other
    /// coordinate within half the box (`anchored`): none where a value is
    /// beyond it, however far, as a value of 128 bits may be.
    fn anchored_of(&mut self, values: &[(String, i128)]) -> Result<bool, Error> {
        let half = cpsat::BOX / 2;
        if values
            .iter()
            .any(|(_, v)| v.unsigned_abs() > half.unsigned_abs().into())
        {
            return Ok(false);
        }
        let values: Vec<(String, i64)> = values
            .iter()
            .map(|(n, v)| {
                (
                    n.clone(),
                    i64::try_from(*v).expect("a value within the box"),
                )
            })
            .collect();
        let index = indices(&self.names);
        let arrays = &self.arrays;
        let mut lower: Vec<i64> = arrays
            .column_lower
            .iter()
            .map(|&v| if v == cpsat::NO_LOWER { -half } else { v })
            .collect();
        let mut upper: Vec<i64> = arrays
            .column_upper
            .iter()
            .map(|&v| if v == cpsat::NO_UPPER { half } else { v })
            .collect();
        for (name, value) in &values {
            let at = *index.get(name.as_str()).expect("an anchored variable");
            lower[at] = *value;
            upper[at] = *value;
        }
        let rows = cpsat::Rows {
            column_lower: &lower,
            column_upper: &upper,
            ..arrays.rows()
        };
        let budget = self.left()?;
        let objective = cpsat::Objective {
            columns: &[],
            costs: &[],
        };
        let solution = self
            .solver
            .minimize(&rows, &objective, &[], budget, self.limits.solve())
            .map_err(|f| fault(&f.to_string()))?;
        self.spend(work::Call::Anchored, solution.work);
        self.solves += 1;
        match solution.outcome {
            cpsat::Outcome::Infeasible => return Ok(false),
            cpsat::Outcome::Budget => return Err(self.out_of_budget()),
            cpsat::Outcome::WorkLimit | cpsat::Outcome::ConflictLimit => {
                let mut names: Vec<String> = values.iter().map(|(n, _)| n.clone()).collect();
                names.sort();
                let limit = if solution.outcome == cpsat::Outcome::ConflictLimit {
                    Limit::Conflicts(self.limits.conflicts)
                } else {
                    Limit::Work(self.limits.work)
                };
                return Err(self.work_limit(
                    format!("a point within half the box at {}", listed(&names)),
                    limit,
                ));
            }
            _ => {}
        }
        self.point(&solution.point)?;
        let beyond = solution
            .point
            .iter()
            .zip(lower.iter().zip(&upper))
            .any(|(p, (l, u))| p < l || p > u);
        if beyond {
            return Err(fault("its point within half the box lies beyond it"));
        }
        Ok(true)
    }

    /// The values that minimize each of `levels` in turn, then
    /// `objective`, `extent` and `preference`, then each variable in turn at
    /// its least, those of `ties` first, then, where `rest`, the rest by
    /// name (`solve`): one call of the native solver. Where no values meet
    /// the rows, a ConstraintError with a conflict among them, or, where
    /// not `narrow`, without one.
    #[allow(clippy::too_many_arguments)]
    fn solve_of(
        &mut self,
        objective: &[(String, i64)],
        extent: Option<&[(String, i64)]>,
        ties: &[String],
        rest: bool,
        narrow: bool,
        levels: &[(String, Vec<(String, i64)>)],
        preference: Option<&[(String, i64)]>,
    ) -> Result<Vec<(String, i64)>, Error> {
        let mut leads: Vec<Vec<(String, i64)>> = Vec::new();
        let mut what: Vec<String> = Vec::new();
        for (name, terms) in levels {
            if !terms.is_empty() {
                leads.push(terms.clone());
                what.push(name.clone());
            }
        }
        leads.push(objective.to_vec());
        // The lengths' level where the objective holds the cell's box's
        // terms (constraints.rs's `lengths`), a decide pass's, else the
        // wire length alone.
        let lengths = objective.iter().any(|(n, _)| n.starts_with("$box."));
        what.push(
            if lengths {
                "the lengths"
            } else {
                "the wire length"
            }
            .into(),
        );
        if let Some(extent) = extent.filter(|e| !e.is_empty()) {
            leads.push(extent.to_vec());
            what.push("the cell's extent".into());
        }
        if let Some(preference) = preference.filter(|p| !p.is_empty()) {
            leads.push(preference.to_vec());
            what.push("the preference".into());
        }
        let names: BTreeSet<&str> = self.names.iter().map(String::as_str).collect();
        let mut given: Vec<&str> = Vec::new();
        for n in ties {
            if names.contains(n.as_str()) && !given.contains(&n.as_str()) {
                given.push(n);
            }
        }
        let others: Vec<&str> = if rest {
            names
                .iter()
                .copied()
                .filter(|n| !given.contains(n) && !self.choices.contains(*n))
                .collect()
        } else {
            Vec::new()
        };
        let order: Vec<String> = given
            .iter()
            .chain(&others)
            .filter(|n| **n != "$zero")
            .map(|n| n.to_string())
            .collect();
        let index = indices(&self.names);
        let objectives: Vec<(Vec<i32>, Vec<i64>)> = leads
            .iter()
            .map(|lead| objective_of(lead, &index))
            .collect::<Result<_, _>>()?;
        let mut lead_starts = vec![0i64];
        for (columns, _) in &objectives {
            lead_starts.push(lead_starts[lead_starts.len() - 1] + columns.len() as i64);
        }
        let lead_columns: Vec<i32> = objectives.iter().flat_map(|(c, _)| c.clone()).collect();
        let lead_costs: Vec<i64> = objectives.iter().flat_map(|(_, k)| k.clone()).collect();
        let column = |n: &String| i32::try_from(index[n.as_str()]).expect("a column of 32 bits");
        let ties: Vec<i32> = order.iter().map(column).collect();
        let (before_starts, before) = csr(&self
            .determined
            .iter()
            .map(|(b, _)| b.iter().map(column).collect())
            .collect::<Vec<_>>());
        let (after_starts, after) = csr(&self
            .determined
            .iter()
            .map(|(_, a)| a.iter().map(column).collect())
            .collect::<Vec<_>>());
        let budget = self.left()?;
        let given_levels = cpsat::Levels {
            lead_starts: &lead_starts,
            lead_columns: &lead_columns,
            lead_costs: &lead_costs,
            ties: &ties,
            before_starts: &before_starts,
            before: &before,
            after_starts: &after_starts,
            after: &after,
        };
        let solved = self
            .solver
            .solve(
                &self.arrays.rows(),
                &given_levels,
                budget,
                self.limits.solve(),
            )
            .map_err(|f| fault(&f.to_string()))?;
        self.spend(work::Call::Solve, solved.work);
        self.solves += i64::from(solved.solves);
        let level = usize::try_from(solved.level).expect("a level from 0");
        what.extend(order.iter().map(|n| format!("the tie-break for {n}")));
        match solved.outcome {
            cpsat::Outcome::Optimal => {
                let values = self.point(&solved.point)?;
                let at: HashMap<&str, i64> = values.iter().map(|(n, v)| (n.as_str(), *v)).collect();
                for ((lead, optimum), name) in leads.iter().zip(&solved.optima).zip(&what) {
                    let total: i128 = lead
                        .iter()
                        .map(|(n, c)| {
                            let value = at.get(n.as_str()).expect("a lead's variable");
                            i128::from(*c) * i128::from(*value)
                        })
                        .sum();
                    if total != i128::from(*optimum) {
                        return Err(Error::Fault(format!(
                            "the metric solver's point doesn't hold {name} at its optimum: \
                             a fault of the solver"
                        )));
                    }
                }
                Ok(values)
            }
            cpsat::Outcome::Infeasible => {
                if level != 0 {
                    return Err(Error::Fault(format!(
                        "the metric solver called {} infeasible, though the point before \
                         it met every row: a fault of the solver, not contradictory \
                         geometry",
                        what[level]
                    )));
                }
                if !narrow {
                    return Err(Error::held(Held::Unheld, ""));
                }
                Err(Error::of(self.conflict_of()?))
            }
            cpsat::Outcome::Unanchored => {
                let point: HashMap<&str, i64> = self
                    .names
                    .iter()
                    .map(String::as_str)
                    .zip(solved.point.iter().copied())
                    .collect();
                let mut results: Vec<&str> = Vec::new();
                for n in order.iter().map(String::as_str).chain(
                    leads
                        .iter()
                        .flat_map(|lead| lead.iter().map(|(n, _)| n.as_str())),
                ) {
                    if !results.contains(&n) {
                        results.push(n);
                    }
                }
                let half = (cpsat::BOX / 2).unsigned_abs();
                let mut names: Vec<String> = results
                    .into_iter()
                    .filter(|n| {
                        !binary(n)
                            && point.get(n).expect("a result's variable").unsigned_abs() > half
                    })
                    .map(String::from)
                    .collect();
                names.sort();
                Err(Error::Unanchored(names))
            }
            cpsat::Outcome::Budget => Err(self.out_of_budget()),
            cpsat::Outcome::WorkLimit => {
                Err(self.work_limit(what[level].clone(), Limit::Work(self.limits.work)))
            }
            cpsat::Outcome::ConflictLimit => {
                Err(self.work_limit(what[level].clone(), Limit::Conflicts(self.limits.conflicts)))
            }
        }
    }

    /// Rows that can't all hold, each of them needed, of rows that the
    /// solver called infeasible (`conflict`): the native solver's narrowing
    /// of the rows, the origin at 0 and each equality's two differences one
    /// unit, then their sum where one proves them (`certificates`), else
    /// the elimination within the box, listed along their chain. A row
    /// with an enforcement literal is narrowed as the native solver holds
    /// it, enforced by its literal: one whose terms cancel is left out where
    /// it holds without them, and else kept, as it holds only where its
    /// literal is false; and a conflict of any such row chooses, as a
    /// choice's does, a sum of its rows proving nothing.
    fn conflict_of(&mut self) -> Result<Conflict, Error> {
        let of = i64::try_from(self.rows.len()).expect("a count of 64 bits");
        let mut rows: Vec<Row> = Vec::new();
        for row in constraints(&self.rows.iter().map(at_origin).collect::<Vec<_>>()) {
            // In 128 bits, as the coefficients may pass 64 before they cancel.
            let mut summed: Vec<(&str, i128)> = Vec::new();
            for (name, k) in &row.terms {
                match summed.iter_mut().find(|(n, _)| *n == name.as_str()) {
                    Some((_, total)) => *total += i128::from(*k),
                    None => summed.push((name, i128::from(*k))),
                }
            }
            let holds = holds_without_terms(&row);
            if summed.iter().any(|(_, k)| *k != 0) || (!holds && row.enforcement.is_some()) {
                rows.push(row);
            } else if !holds {
                let factor = if row.lower > 0 { 1 } else { -1 };
                return Ok(Conflict {
                    rows: vec![row],
                    grid: self.grid,
                    factors: Some(vec![BigInt::from(factor)]),
                    of,
                    stopped: String::new(),
                    off_grid: false,
                    chooses: false,
                    parts: Vec::new(),
                    sites: None,
                });
            }
        }
        let names: Vec<String> = rows
            .iter()
            .flat_map(|r| {
                r.terms
                    .iter()
                    .map(|(n, _)| n.clone())
                    .chain(r.enforcement.iter().map(|(n, _)| n.clone()))
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        let grid = self.grid;
        let stopped_at = |rows: Vec<Row>, stopped: &str, parts: Vec<KeptParts>| Conflict {
            rows,
            grid,
            factors: None,
            of,
            stopped: stopped.into(),
            off_grid: false,
            chooses: false,
            parts,
            sites: None,
        };
        let budget = match self.left() {
            Ok(budget) => budget,
            Err(Error::OutOfBudget(_)) => {
                return Ok(stopped_at(
                    rows,
                    "the metric solve's budget ran out",
                    Vec::new(),
                ));
            }
            Err(other) => return Err(other),
        };
        let arrays = Arrays::of(&rows, &names);
        let parts = self.parts.clone();
        let of_parts = parts
            .as_deref()
            .map(|parts| PartArrays::of(parts, &rows))
            .unwrap_or_default();
        let narrowed = self
            .solver
            .narrow_by(
                &arrays.rows(),
                &of_parts.parts(),
                budget,
                self.limits.narrowing(),
            )
            .map_err(|f| fault(&f.to_string()))?;
        self.spend(work::Call::Narrow, narrowed.work);
        self.solves += i64::from(narrowed.solves);
        if narrowed.outcome == cpsat::Outcome::Optimal {
            return Err(Error::Fault(
                "the metric solver called the rows infeasible, but each group of them that \
                 shares variables holds when asked again: a fault of the solver, not \
                 contradictory geometry"
                    .into(),
            ));
        }
        // Of each level that the narrowing reached, the parts that it kept,
        // by name, in the level's order.
        let kept: Vec<KeptParts> = match parts.as_deref() {
            Some(parts) => narrowed
                .kept
                .iter()
                .zip(&narrowed.needed)
                .zip(&parts.levels)
                .map(|((kept, &needed), level)| KeptParts {
                    kept: kept
                        .iter()
                        .map(|&p| {
                            level[usize::try_from(p).expect("a part from 0")]
                                .name
                                .clone()
                        })
                        .collect(),
                    needed,
                })
                .collect(),
            None => Vec::new(),
        };
        let mut core: Vec<Row> = narrowed
            .rows
            .iter()
            .map(|&i| rows[usize::try_from(i).expect("a row from 0")].clone())
            .collect();
        let stopped = match narrowed.outcome {
            cpsat::Outcome::Budget => "the metric solve's budget ran out",
            cpsat::Outcome::ConflictLimit => "the solver stopped at its conflict limit",
            cpsat::Outcome::WorkLimit => "the solver stopped at its work limit",
            _ => "",
        };
        if !stopped.is_empty() {
            return Ok(stopped_at(core, stopped, kept));
        }
        let chooses = core
            .iter()
            .any(|r| r.enforcement.is_some() || r.terms.iter().any(|(n, _)| binary(n)));
        let algebra = |rows: &[Row]| -> Vec<certificates::Row<String>> {
            rows.iter()
                .map(|r| certificates::Row {
                    terms: r.terms.clone(),
                    lower: r.lower,
                    upper: r.upper,
                })
                .collect()
        };
        let mut factors = if chooses {
            None
        } else {
            certificates::certificate(&algebra(&core))
        };
        let mut off_grid = false;
        if !chooses && factors.is_none() {
            match certificates::in_the_box(&algebra(&core), cpsat::BOX) {
                Some(Boxed::Sum { taken, factors: f }) => {
                    core = taken
                        .into_iter()
                        .map(|t| match t {
                            Taken::Row(i) => core[i].clone(),
                            Taken::Box(name) => Row::new(
                                &[(name.as_str(), 1)],
                                -cpsat::BOX,
                                Some(cpsat::BOX),
                                BOX_REASON,
                            ),
                        })
                        .collect();
                    factors = Some(f);
                }
                Some(Boxed::Could) => off_grid = true,
                None => {}
            }
        }
        let (shown, factors) = chain(core, factors);
        Ok(Conflict {
            rows: shown,
            grid: self.grid,
            factors,
            of,
            stopped: String::new(),
            off_grid,
            chooses,
            parts: kept,
            sites: None,
        })
    }
}

/// The parts of a drawing as the native narrowing takes them
/// (`cpsat::Parts`), of the rows that it narrows: of each level, each
/// row's parts, by their places in the level, ascending, each once, as
/// `conflicts::Members::of_row` finds them, which a drawing counts a
/// conflict's rows by too (draw/parts.rs).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PartArrays {
    pub starts: Vec<i64>,
    pub parts: Vec<i32>,
    pub counts: Vec<i32>,
}

impl PartArrays {
    /// Of `rows`, by `parts`.
    pub fn of(parts: &Parts, rows: &[Row]) -> PartArrays {
        let mut found = PartArrays::default();
        let offset = |found: &PartArrays| i64::try_from(found.parts.len()).expect("64 bits");
        for (level, members) in parts.levels.iter().zip(parts.members()) {
            found
                .counts
                .push(i32::try_from(level.len()).expect("a level's parts in 32 bits"));
            found.starts.push(offset(&found));
            for row in rows {
                found.parts.extend(
                    members
                        .of_row(row)
                        .into_iter()
                        .map(|p| i32::try_from(p).expect("a part's place in 32 bits")),
                );
                found.starts.push(offset(&found));
            }
        }
        found
    }

    /// As the native solver takes them.
    pub fn parts(&self) -> cpsat::Parts<'_> {
        cpsat::Parts {
            starts: &self.starts,
            parts: &self.parts,
            counts: &self.counts,
        }
    }
}

/// `row` with the origin, `$zero`, at 0.
fn at_origin(row: &Row) -> Row {
    Row {
        terms: row
            .terms
            .iter()
            .filter(|(n, _)| n != "$zero")
            .cloned()
            .collect(),
        ..row.clone()
    }
}

/// A row without an upper bound as `half` keys it: its terms sorted, its
/// lower bound, its reason and its enforcement literal, in 128 bits, as a
/// negation of 64 can pass them.
type Half = (Vec<(String, i128)>, i128, String, Option<(String, bool)>);

fn half(
    terms: impl Iterator<Item = (String, i128)>,
    lower: i128,
    reason: &str,
    enforcement: &Option<(String, bool)>,
) -> Half {
    let mut terms: Vec<(String, i128)> = terms.collect();
    terms.sort();
    (terms, lower, reason.to_string(), enforcement.clone())
}

/// `rows`, with each pair of opposite differences of one reason and one
/// enforcement literal as the one equality that they state, where the first
/// of them was.
fn constraints(rows: &[Row]) -> Vec<Row> {
    let own = |r: &Row| {
        half(
            r.terms.iter().map(|(n, k)| (n.clone(), i128::from(*k))),
            i128::from(r.lower),
            &r.reason,
            &r.enforcement,
        )
    };
    let halves: BTreeSet<Half> = rows.iter().filter(|r| r.upper.is_none()).map(own).collect();
    let mut merged = Vec::new();
    let mut seen: BTreeSet<Half> = BTreeSet::new();
    for row in rows {
        let mut row = row.clone();
        if row.upper.is_none() {
            let opposite = half(
                row.terms.iter().map(|(n, k)| (n.clone(), -i128::from(*k))),
                -i128::from(row.lower),
                &row.reason,
                &row.enforcement,
            );
            if seen.contains(&opposite) {
                continue;
            }
            if halves.contains(&opposite) {
                seen.insert(own(&row));
                row.upper = Some(row.lower);
            }
        }
        merged.push(row);
    }
    merged
}

fn holds_without_terms(row: &Row) -> bool {
    row.lower <= 0 && row.upper.is_none_or(|u| u >= 0)
}

/// `rows` and their `factors` in the order that reads along them: from a
/// bound, each next row one that shares a variable with the last, its
/// enforcement literal's among its own, as a cycle of differences reads.
fn chain(rows: Vec<Row>, factors: Option<Vec<BigInt>>) -> (Vec<Row>, Option<Vec<BigInt>>) {
    let terms: Vec<BTreeSet<&str>> = rows
        .iter()
        .map(|r| {
            r.terms
                .iter()
                .map(|(n, _)| n.as_str())
                .chain(r.enforcement.iter().map(|(n, _)| n.as_str()))
                .collect()
        })
        .collect();
    let mut left: Vec<usize> = (0..rows.len()).collect();
    let mut order: Vec<usize> = Vec::new();
    let mut names: BTreeSet<&str> = BTreeSet::new();
    while !left.is_empty() {
        let last: BTreeSet<&str> = order.last().map(|&i| terms[i].clone()).unwrap_or_default();
        let shares = |i: &usize, with: &BTreeSet<&str>| !terms[*i].is_disjoint(with);
        let follows: Vec<usize> = left.iter().copied().filter(|i| shares(i, &last)).collect();
        let joined: Vec<usize> = left.iter().copied().filter(|i| shares(i, &names)).collect();
        let bounds: Vec<usize> = left
            .iter()
            .copied()
            .filter(|&i| rows[i].terms.len() == 1)
            .collect();
        let i = [follows, joined, bounds, left.clone()]
            .into_iter()
            .find(|c| !c.is_empty())
            .expect("a row left")[0];
        left.retain(|&j| j != i);
        order.push(i);
        names.extend(terms[i].iter().copied());
    }
    let shown = order.iter().map(|&i| rows[i].clone()).collect();
    let factors = factors.map(|f| order.iter().map(|&i| f[i].clone()).collect());
    (shown, factors)
}

#[cfg(test)]
#[path = "metric_tests.rs"]
mod tests;
