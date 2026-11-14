//! The metric's conflict as plain data, in Rust (proposals/
//! lowering_in_rust.md, step 5): metric.py's `Row` and `Conflict`, and
//! failures.py's `Held`, what a ConstraintError without a conflict holds,
//! with the reading of a row's variables as points and edges (`point_of`,
//! `edge_of`). The crate `metric` re-exports them; they are a crate of their
//! own so that what decodes them from the lowering's messages (the room's
//! request, a failure) links no OR-Tools, which `metric` does.

use num_bigint::BigInt;

/// The prefix of a free centre's coordinates (`CENTRE`).
pub const CENTRE: &str = "$centre.";

/// `variable` split into its point and its axis, "x", "y" or "" for none
/// (`point_of`).
pub fn point_of(variable: &str) -> (&str, &'static str) {
    if variable.starts_with('$') && !variable.starts_with(CENTRE) {
        return (variable, "");
    }
    match variable.rsplit_once('.') {
        Some((name, "x")) if !name.is_empty() => (name, "x"),
        Some((name, "y")) if !name.is_empty() => (name, "y"),
        _ => (variable, ""),
    }
}

/// The cell's edge that `variable` is, "" for none (`EDGES`).
pub fn edge_of(variable: &str) -> &'static str {
    match variable {
        "$top" => "top",
        "$bottom" => "bottom",
        "$left" => "left",
        "$right" => "right",
        _ => "",
    }
}

/// A row of the solve (metric.py's `Row`): `lower <= terms <= upper`, no
/// upper where None, its reason, the routing objects that it names, its unit
/// and its source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub terms: Vec<(String, i64)>,
    pub lower: i64,
    pub upper: Option<i64>,
    pub reason: String,
    pub names: Vec<String>,
    pub unit: String,
    pub source: String,
}

impl Row {
    /// A row with no names, unit or source.
    pub fn new(terms: &[(&str, i64)], lower: i64, upper: Option<i64>, reason: &str) -> Row {
        Row {
            terms: terms.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
            lower,
            upper,
            reason: reason.to_string(),
            names: Vec::new(),
            unit: String::new(),
            source: String::new(),
        }
    }

    /// Of each term, by its place, the axis of the point's coordinate that
    /// its variable is, "" where none (`Row.axes`).
    pub fn axes(&self) -> Vec<&'static str> {
        self.terms.iter().map(|(n, _)| point_of(n).1).collect()
    }

    /// Of each term, by its place, the cell's edge that its variable is
    /// (`Row.edges`).
    pub fn edges(&self) -> Vec<&'static str> {
        self.terms.iter().map(|(n, _)| edge_of(n)).collect()
    }
}

/// Rows of a solve that can't all hold (metric.py's `Conflict`): its rows,
/// the grid, the factors that prove it where adding them up does, the count
/// of the solve's rows, why the narrowing stopped, and whether they
/// contradict only on the grid or choose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Conflict {
    pub rows: Vec<Row>,
    pub grid: i64,
    pub factors: Option<Vec<BigInt>>,
    /// An int, as the Python's is, which a message may give below 0: the
    /// Python only writes it (`Conflict.describe`).
    pub of: i64,
    pub stopped: String,
    pub off_grid: bool,
    pub chooses: bool,
}

/// What a ConstraintError without a conflict holds (failures.py's `Held`):
/// the metric's own `Unheld`, and the constraints' of a relation that the
/// grid or the pinned points rule out, and the graph's straight runs in a
/// cycle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Held {
    Unheld,
    ReflectionGrid,
    OwnImage,
    OffGrid,
    NotWhere,
    RunCycle,
}

impl Held {
    /// Its name, as the Python's `Held` spells it.
    pub fn name(self) -> &'static str {
        match self {
            Held::Unheld => "unheld",
            Held::ReflectionGrid => "reflection_grid",
            Held::OwnImage => "own_image",
            Held::OffGrid => "off_grid",
            Held::NotWhere => "not_where",
            Held::RunCycle => "run_cycle",
        }
    }

    /// What it says of the constraint's `reason` (`HELD`, `held`).
    pub fn text(self, reason: &str) -> String {
        match self {
            Held::Unheld => "the metric solve's rows can't all hold".into(),
            Held::ReflectionGrid => {
                format!("{reason}: reflection is incompatible with the grid")
            }
            Held::OwnImage => format!(
                "{reason}: a point that is its own image stands on the centre, which is \
                 half a grid step off the grid"
            ),
            Held::OffGrid => format!("{reason}: the relation is off the grid"),
            Held::NotWhere => format!("{reason}: it doesn't hold where they stand"),
            Held::RunCycle => "contradictory geometry: directed straight-run cycle".into(),
        }
    }
}

#[cfg(test)]
#[path = "conflicts_tests.rs"]
mod tests;
