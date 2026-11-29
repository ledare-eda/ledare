// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The metric's conflict as plain data: its rows (`Row`), the conflict
//! (`Conflict`) and what a ConstraintError without a conflict holds
//! (`Held`), as metric.py's `Row` and `Conflict` and failures.py's `Held`
//! hold them on the caller's side, with the reading of a row's variables as
//! points and edges (`point_of`, `edge_of`), and what a conflict's text
//! reads of it: the excess of its factors, the rows that it shows, and the
//! number of a choice's binary's option (`option_number`). The crate
//! `metric` re-exports them; they are a crate of their own so that what
//! decodes them from the lowering's messages (the room's request, a
//! failure) links no OR-Tools, which `metric` does.

use num_bigint::{BigInt, BigUint};

/// The prefix of a free centre's coordinates (`CENTRE`).
pub const CENTRE: &str = "$centre.";

/// The prefix of a choice's binaries (`CHOICE`).
pub const CHOICE: &str = "$choice.";

/// How many rows a conflict's text shows where the narrowing stopped
/// (`_SHOWN`).
pub const SHOWN: usize = 30;

/// The most digits that an integer's decimal may have, a factor's and a
/// choice's binary's option (metric.py's `DIGITS`): CPython's default limit
/// of the conversion between an int and its decimal, fixed so that what the
/// decoding takes doesn't depend on the interpreter's environment.
pub const DIGITS: usize = 4300;

/// The option, from 0, that a choice's binary `name` ends with, its last
/// part, ASCII digits alone, as written; None where it ends with none, or
/// with more than `DIGITS` digits, leading zeros among them, or `DIGITS`
/// nines, whose number from 1 has more (`option_number`).
pub fn option_number(name: &str) -> Option<&str> {
    let last = name.rsplit('.').next().unwrap_or(name);
    let digits = !last.is_empty() && last.bytes().all(|b| b.is_ascii_digit());
    let nines = last.len() == DIGITS && last.bytes().all(|b| b == b'9');
    (digits && last.len() <= DIGITS && !nines).then_some(last)
}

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
    /// Taken as a message gives it, below 0 too: only the conflict's text
    /// reads it, which writes it (metric.py's `Conflict.describe`).
    pub of: i64,
    pub stopped: String,
    pub off_grid: bool,
    pub chooses: bool,
}

impl Conflict {
    /// The excess that its factors add up to, in grid units: each row's
    /// lower bound times its factor where that is positive, and its upper,
    /// or 0 for none, where it isn't; 0 without factors (`excess`).
    pub fn excess(&self) -> BigInt {
        let Some(factors) = &self.factors else {
            return BigInt::from(0);
        };
        self.rows
            .iter()
            .zip(factors)
            .map(|(r, f)| {
                let bound = if *f > BigInt::from(0) {
                    r.lower
                } else {
                    r.upper.unwrap_or(0)
                };
                f * BigInt::from(bound)
            })
            .sum()
    }

    /// How many of its rows its text shows: every one, or where the
    /// narrowing stopped, `SHOWN` (`shown`).
    pub fn shown(&self) -> usize {
        if self.stopped.is_empty() {
            self.rows.len()
        } else {
            SHOWN
        }
    }

    /// Why its text (`Conflict.describe`) can't be written, in the order in
    /// which the text reads them, or None (`unwritable`): the excess that
    /// its factors add up to past a float's range in um, which its head
    /// says, or a factor of more than `DIGITS` digits, which its row's line
    /// says, its magnitude at least 10^`DIGITS`.
    pub fn unwritable(&self) -> Option<String> {
        let factors = self.factors.as_ref()?;
        if !self.stopped.is_empty() || self.chooses || self.off_grid {
            return None;
        }
        let length = self.excess() * BigInt::from(self.grid);
        if length.magnitude() >= past_float().magnitude() {
            return Some(
                "a conflict's factors add up to an excess past a float's range in um, in \
                 which its text says it"
                    .to_string(),
            );
        }
        let past = BigUint::from(10u32).pow(DIGITS as u32);
        factors
            .iter()
            .position(|f| *f.magnitude() >= past)
            .map(|i| {
                format!(
                    "a conflict's factor {i}: more than the {DIGITS} digits that a factor may have"
                )
            })
    }

    /// Of the rows that its text shows (`shown`), the first term, by its
    /// row's place and its own, that is a choice's binary whose option the
    /// text numbers but that ends with no option's number (`option_number`),
    /// or None (`unnumbered`): of a row of a choice's binaries alone, its
    /// first and its last, and of a row of an option, the one, as
    /// metric.py's `_relation` reads them, where a binary without its
    /// number can't be written. A conflict that the lowering makes numbers
    /// each; one that a message gives may not.
    pub fn unnumbered(&self) -> Option<(usize, usize)> {
        for (i, row) in self.rows.iter().take(self.shown()).enumerate() {
            let chosen: Vec<usize> = row
                .terms
                .iter()
                .enumerate()
                .filter(|(_, (n, _))| n.starts_with(CHOICE))
                .map(|(j, _)| j)
                .collect();
            let read = if !chosen.is_empty() && chosen.len() == row.terms.len() {
                vec![chosen[0], chosen[chosen.len() - 1]]
            } else if chosen.len() == 1 {
                chosen
            } else {
                Vec::new()
            };
            if let Some(j) = read
                .into_iter()
                .find(|&j| option_number(&row.terms[j].0).is_none())
            {
                return Some((i, j));
            }
        }
        None
    }
}

/// The least length in nm whose um no float holds, as a conflict's text
/// writes it (metric.py's `_um`, `nm / 1000`): Python's `/` rounds the
/// next past the largest float, by half its last place, to infinity, and
/// raises OverflowError.
pub fn past_float() -> BigInt {
    BigInt::from(1000) * ((BigInt::from(1) << 1024) - (BigInt::from(1) << 970))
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
    /// Its name, as failures.py's `Held` spells it.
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
