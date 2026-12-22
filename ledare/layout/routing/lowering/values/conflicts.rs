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

use std::collections::HashMap;

use num_bigint::{BigInt, BigUint};

/// The prefix of a free centre's coordinates (`CENTRE`).
pub const CENTRE: &str = "$centre.";

/// The prefix of a choice's binaries (`CHOICE`).
pub const CHOICE: &str = "$choice.";

/// The prefix of a construction site's binaries, one for each of its
/// alternatives (`SITE`; proposals/done/lowering_construction_choices.md,
/// "Conditional encoding: ..."), which enforce the rows of their
/// alternatives ([`Row::enforcement`]).
pub const SITE: &str = "$site.";

/// The source of a site's row that rules out one of its alternatives
/// because its own geometry contradicted itself before the joint solve
/// (`SITE_GEOMETRY`; site_locals.rs's `DeadKind::Geometry`): a row
/// `$site.<site>.<k> == 0`, which a room's request reads as touching the
/// rows' gaps, as more room may let the alternative draw
/// (decisions/routing.md, "A room of a graph of sites keeps its sites and
/// their cuts open, ..."). No graph object's name starts with `$`.
pub const SITE_GEOMETRY: &str = "$site geometry";

/// What the lowering writes in the reason of a relation that keeps the room of
/// a via's end pad (graph_rows.rs's `end_room_words`), by which the drawing's
/// words tell such a relation from one that keeps drawn shapes apart
/// (`keeps_end_room`), so that the two can't differ.
pub const END_ROOM: &str = ", keeping the room of ";

/// Whether `row` keeps the room of a via's end pad, which a `no_end_pads`
/// statement that its reason names would release.
pub fn keeps_end_room(row: &Row) -> bool {
    row.reason.contains(END_ROOM)
}

/// Prefix of a conflict row's source or name identifying a pinned gap between
/// native rows or frames, matched against `Declarations` (`StatedGap.source`)
/// in `failure_words` without carrying line numbers through the lowering's
/// messages.
pub const GAP_PREFIX: &str = "$gap.";

/// Whether `name` is a pinned-gap provenance key (`row_gap_source` or
/// `frame_gap_source`).
pub fn is_gap_source(name: &str) -> bool {
    name.starts_with(GAP_PREFIX)
}

/// The provenance key of a pinned gap between adjacent rows `upper` and
/// `lower` in `frame` (`""` when no frames stand side by side).
pub fn row_gap_source(frame: &str, upper: &str, lower: &str) -> String {
    format!("{GAP_PREFIX}row:{frame}/{upper}/{lower}")
}

/// The provenance key of a pinned gap between adjacent frames `left` and
/// `right`.
pub fn frame_gap_source(left: &str, right: &str) -> String {
    format!("{GAP_PREFIX}frame:{left}/{right}")
}

/// The pinned-gap provenance key carried by `row`, if any: its `source`
/// first, else any entry of its `names`.
pub fn row_gap_key(row: &Row) -> Option<&str> {
    if is_gap_source(&row.source) {
        Some(&row.source)
    } else {
        row.names
            .iter()
            .map(String::as_str)
            .find(|n| is_gap_source(n))
    }
}

/// The site whose alternative's binary `variable` is (`site_of`):
/// `$site.<site>.<k>`, `k` an alternative's place in ASCII digits; None for
/// any other variable, the binaries of the sites' own (`$site.$...`)
/// among them, as no site's name starts with `$`.
pub fn site_of(variable: &str) -> Option<&str> {
    let rest = variable.strip_prefix(SITE)?;
    let (site, k) = rest.rsplit_once('.')?;
    let numbered = !k.is_empty() && k.bytes().all(|b| b.is_ascii_digit());
    (numbered && !site.is_empty() && !site.starts_with('$')).then_some(site)
}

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
/// (`point_of`): a site's alternative's binary is its site's, with no axis
/// (`site_of`), so that its rows are of the parts that list the site.
pub fn point_of(variable: &str) -> (&str, &'static str) {
    if let Some(site) = site_of(variable) {
        return (site, "");
    }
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
/// and its source; and its enforcement literal, None where it always holds,
/// else a binary's variable and whether it is negated, the row holding only
/// where the binary is 1, or 0 where negated, and holding whatever its terms
/// are where not (cpsat.h's `Rows`). A row with a literal may have no terms:
/// where its bounds hold 0 it always holds, and where not its literal is
/// false.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub terms: Vec<(String, i64)>,
    pub lower: i64,
    pub upper: Option<i64>,
    pub reason: String,
    pub names: Vec<String>,
    pub unit: String,
    pub source: String,
    pub enforcement: Option<(String, bool)>,
}

impl Row {
    /// A row with no names, unit, source or enforcement literal.
    pub fn new(terms: &[(&str, i64)], lower: i64, upper: Option<i64>, reason: &str) -> Row {
        Row {
            terms: terms.iter().map(|&(n, k)| (n.to_string(), k)).collect(),
            lower,
            upper,
            reason: reason.to_string(),
            names: Vec::new(),
            unit: String::new(),
            source: String::new(),
            enforcement: None,
        }
    }

    /// The row, enforced by the binary `variable`: holding only where it is
    /// 1, or 0 where `negated`.
    pub fn with_enforcement(mut self, variable: impl Into<String>, negated: bool) -> Row {
        self.enforcement = Some((variable.into(), negated));
        self
    }

    /// Whether its literal enforces it where its variable has the value that
    /// `value_of` gives it, 1 or 0 where negated: always, without one, as a
    /// row that its literal doesn't enforce holds whatever its terms are.
    pub fn is_enforced(&self, value_of: impl FnOnce(&str) -> i128) -> bool {
        self.enforcement
            .as_ref()
            .is_none_or(|(variable, negated)| value_of(variable) == i128::from(!negated))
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

/// A part of a drawing that its routing objects belong to, as a request
/// gives it (lowering.proto's `Part`): its name, which a conflict gives
/// back, and its members, the names of the routing objects and of the
/// lowering's own variables' points that are of it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Part {
    pub name: String,
    pub members: Vec<String>,
}

/// The parts of a drawing that a conflict's narrowing drops whole before it
/// drops rows (lowering.proto's `Parts`): levels, coarsest first, as a
/// diagram's frames and then its items; none where the request gives none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub levels: Vec<Vec<Part>>,
}

impl Parts {
    /// Whether it has no level.
    pub fn is_empty(&self) -> bool {
        self.levels.is_empty()
    }

    /// Of each level, each member's parts, by their places in the level,
    /// in the level's order: what [`Members::of_row`] reads.
    pub fn members(&self) -> Vec<Members<'_>> {
        self.levels
            .iter()
            .map(|level| {
                let mut of: HashMap<&str, Vec<usize>> = HashMap::new();
                for (p, part) in level.iter().enumerate() {
                    for member in &part.members {
                        of.entry(member.as_str()).or_default().push(p);
                    }
                }
                Members(of)
            })
            .collect()
    }
}

/// Of one level of a request's parts, each member's parts, by their places
/// in the level ([`Parts::members`]).
#[derive(Clone, Debug, Default)]
pub struct Members<'p>(HashMap<&'p str, Vec<usize>>);

impl Members<'_> {
    /// The parts of the level that `row` is of, ascending, each once: each
    /// part that has among its members a routing object that the row names
    /// or the point of one of its terms' variables (`point_of`), or of its
    /// enforcement literal's, so that a row of a node's coordinate is of the
    /// node's parts, one of `$row.<band>` or `$frame.<name>` of the parts
    /// that list those, and one that a site's binary enforces of the parts
    /// that list it. The lowering's narrowing drops a part's rows by it
    /// (metric.rs's `PartArrays`), and a drawing counts a conflict's rows by
    /// it.
    pub fn of_row(&self, row: &Row) -> Vec<usize> {
        let mut found: Vec<usize> = row
            .names
            .iter()
            .map(String::as_str)
            .chain(row.terms.iter().map(|(n, _)| point_of(n).0))
            .chain(row.enforcement.iter().map(|(n, _)| point_of(n).0))
            .flat_map(|name| self.0.get(name).into_iter().flatten().copied())
            .collect();
        found.sort_unstable();
        found.dedup();
        found
    }
}

/// What a conflict's narrowing kept of one level of the request's parts
/// (lowering.proto's `KeptParts`): the parts, by name, in the level's
/// order, and whether every solve of that level ended, so that each is
/// needed with the others, the rows of the rest holding without it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KeptParts {
    pub kept: Vec<String>,
    pub needed: bool,
}

/// Rows of a solve that can't all hold (metric.py's `Conflict`): its rows,
/// the grid, the factors that prove it where adding them up does, the count
/// of the solve's rows, why the narrowing stopped, whether they contradict
/// only on the grid or choose, and what its narrowing kept of each level of
/// the request's parts, none where it narrowed by rows alone.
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
    pub parts: Vec<KeptParts>,
    /// The sites whose alternatives its rows rule out together, and why each
    /// alternative of one of them fails, where the lowering tried each
    /// (`SiteConflict`); None where no site's row is among them.
    pub sites: Option<Box<SiteConflict>>,
}

/// The sites of a graph that a conflict implicates (lowering.proto's
/// `SiteConflict`; proposals/done/lowering_construction_choices.md, §4): of one
/// site (`site`), each of its alternatives and why it fails alone; else, of
/// several that interact, or one whose alternatives the lowering couldn't
/// tell apart within its budget, their names alone, `site` empty and no
/// alternative.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SiteConflict {
    pub site: String,
    pub sites: Vec<String>,
    pub alternatives: Vec<AlternativeConflict>,
}

/// Why one alternative of a site fails (lowering.proto's
/// `AlternativeConflict`): ruled out before the joint solve, with why
/// (`excluded`), or the conflict of the rows that hold where it is taken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlternativeConflict {
    pub alternative: String,
    pub excluded: String,
    pub conflict: Option<Conflict>,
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
        self.own_unwritable().or_else(|| {
            self.branches()
                .find_map(|(_, conflict)| conflict.unwritable())
        })
    }

    /// Each alternative's conflict that its sites hold, with the
    /// alternative's name, in their order (`branches`).
    pub fn branches(&self) -> impl Iterator<Item = (&str, &Conflict)> {
        self.sites.iter().flat_map(|s| {
            s.alternatives
                .iter()
                .filter_map(|a| a.conflict.as_ref().map(|c| (a.alternative.as_str(), c)))
        })
    }

    /// `unwritable` of its own rows and factors, not its alternatives'.
    fn own_unwritable(&self) -> Option<String> {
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
