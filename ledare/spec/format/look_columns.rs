// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A look's computed columns typed (proposals/done/looks.md, step 13), as the
//! checker types a formula: by the evaluator's checker, before anything
//! simulates, so that `vod := v(net("outp")) - v(net("outn"))` is in V
//! and `power := -v(net("vdd")) * i(source("VDD"))` in V*A. A child of the checker's module,
//! beside the look's checker (look_check.rs), so that a column reads the
//! look's formulas of values and the framework's words as a formula does.
//!
//! - **A vector** is in its kind's unit, a net's voltage `v(...)` in V and a
//!   current `i(...)` in A, as a plot stores it. The checker types a column
//!   of real vectors: whether one is complex is a plot's, an AC analysis's,
//!   which the look's program holds where a call runs one, with the same
//!   checker (ledare/spec/look).
//! - **A column formula** (columns.rs) reads the formulas above it, and a
//!   column reads every formula and the query's columns before it, each in
//!   the unit that it typed in; a formula of values, of the spec's language,
//!   as one value at every row, its literal in its place as the runner
//!   reads it.

use std::collections::{BTreeMap, BTreeSet};

use quantity::evaluator::check as check_units;

use super::{Checker, Named, Scope, at as place_of};
use crate::columns::{self, of_columns};
use crate::diagnostic::File;
use crate::expression::{self, CURRENT, vector_of};
use crate::model::{Expression, Look, Query, formula, query};
use crate::names::OWN_AXES;

/// The unit of a vector of `word`, `v` or `i`, as a plot stores it: a
/// net's voltage in V and a current in A.
pub fn vector_unit(word: &str) -> &'static str {
    if word == CURRENT { "A" } else { "V" }
}

/// A column or a column formula typed: the unit that it types in, none
/// where it doesn't, whose diagnostics say why; and the axes of the block's
/// own that it reads, itself or through the formulas and the columns that
/// it reads, of values and of columns alike, which an activity's query reads
/// none of.
#[derive(Clone, Debug, Default)]
pub(super) struct Typed {
    unit: Option<String>,
    axes: BTreeSet<String>,
}

/// The axes of the block's own that `named` reads, itself or through the
/// formula that it is, at every condition or in a table's case.
pub(super) fn axes_of(named: &Named) -> impl Iterator<Item = String> + '_ {
    named
        .axes
        .iter()
        .map(|used| used.axis.clone())
        .chain(named.tables.iter().map(|table| table.axis.clone()))
}

/// What a column reads by a name of one part, beside the look's formulas of
/// values and the framework's words: how each formula or column that it may
/// read typed, and why it can't read another that the look names.
struct Readable<'r> {
    typed: &'r BTreeMap<String, Typed>,
    unread: &'r dyn Fn(&str) -> Option<String>,
    /// Of an activity's query's column, the query's name: its read of an
    /// axis of the block's own is refused as such, whatever sweeps it.
    activity: Option<&'r str>,
}

impl Checker<'_> {
    /// Each of `look`'s column formulas typed, in its order, by its name.
    /// Each reads the formulas above it.
    pub(super) fn column_formulas(&mut self, look: &Look) -> BTreeMap<String, Typed> {
        let columns = of_columns(&look.formulas);
        let mut typed: BTreeMap<String, Typed> = BTreeMap::new();
        let mut values_above = 0;
        for (at, bound) in look.formulas.iter().enumerate() {
            if !columns[at] {
                values_above += 1;
                continue;
            }
            let Some(formula::Value::Expression(value)) = &bound.value else {
                continue;
            };
            let this = bound.name.as_str();
            // A formula bound here or below, a column's or a value's: as a
            // formula reads one (formulas.rs, `below`).
            let unread = |name: &str| {
                let found = look.formulas.iter().position(|other| other.name == name)?;
                if found < at {
                    return None;
                }
                Some(if name == this {
                    format!("{this} reads itself: a formula reads the formulas bound above it")
                } else {
                    format!(
                        "{name} is bound below {this}: a formula reads the formulas bound above it"
                    )
                })
            };
            let readable = Readable {
                typed: &typed,
                unread: &unread,
                activity: None,
            };
            let found = self.column_unit(value, values_above, &readable);
            typed.insert(bound.name.clone(), found);
        }
        typed
    }

    /// `asked`'s columns, a query of `look`, typed in their order, each
    /// reading the look's formulas, `formulas` how its column formulas
    /// typed, and the columns before it; each that doesn't type said by its
    /// diagnostics. Of an activity's query, each that reads an axis of the
    /// block's own, itself or through a formula or a column, is refused:
    /// its calls are at its block's use's conditions, which state none
    /// (proposals/done/looks.md, step 7).
    pub(super) fn query_columns(
        &mut self,
        look: &Look,
        asked: &Query,
        formulas: &BTreeMap<String, Typed>,
    ) {
        let values = look.formulas.len() - formulas.len();
        let names: Vec<Option<String>> = asked.columns.iter().map(columns::read_as).collect();
        let mut typed = formulas.clone();
        let activity = matches!(asked.source, Some(query::Source::Activity(_)));
        for (place, column) in asked.columns.iter().enumerate() {
            let Some(value) = column.value.as_option() else {
                continue;
            };
            // A formula's name reads the formula, as a label that a formula
            // names is refused (look_structure.rs).
            let unread = |name: &str| {
                if look.formulas.iter().any(|bound| bound.name == name) {
                    return None;
                }
                let found = names
                    .iter()
                    .position(|other| other.as_deref() == Some(name))?;
                (found >= place).then(|| {
                    format!(
                        "{name} is a column {} this one: a column reads the formulas and the columns before it",
                        if found == place { "and" } else { "after" }
                    )
                })
            };
            let readable = Readable {
                typed: &typed,
                unread: &unread,
                activity: activity.then_some(asked.name.as_str()),
            };
            let found = self.column_unit(value, values, &readable);
            if activity && !found.axes.is_empty() {
                self.error(
                    File::Look,
                    place_of(&value.place),
                    use_axes_refusal(&asked.name, "column", &found.axes),
                );
            }
            if let Some(name) = &names[place] {
                typed.insert(name.clone(), found);
            }
        }
        // A column reads no axis of the block's own that a check holds.
        self.reads.clear();
    }

    /// `value`, a column's or a column formula's, converted in the look's
    /// mode, typed: its vectors in their kinds' units, its names of one part
    /// that `readable` gives as they typed, and every other name as a
    /// formula of the look's reads it, of the `visible` formulas of values
    /// above it; of no unit where it doesn't type, each error a diagnostic
    /// at its place; and the axes of the block's own that what it reads
    /// reads.
    fn column_unit(&mut self, value: &Expression, visible: usize, readable: &Readable) -> Typed {
        let mut axes = BTreeSet::new();
        let file = File::Look;
        let scope = Scope::Formula(visible);
        let mut converted = match expression::look_tree(value) {
            Ok(converted) => converted,
            Err(errors) => {
                for (at, message) in errors {
                    self.error(file, at, message);
                }
                return Typed::default();
            }
        };
        // Each literal formula of values in its literal's place, as the
        // runner reads it (`Formulas::in_place`).
        if let Some(facts) = self.formulas.get(&file) {
            let visible = |name: &str| {
                self.formula_index(file, name, &scope)
                    .is_some_and(|index| index < visible)
            };
            facts.formulas.in_place(&mut converted.tree, &visible);
        }
        let mut units: BTreeMap<Vec<String>, String> = BTreeMap::new();
        let mut resolved = true;
        for (path, location) in expression::names(&converted.tree) {
            let at = expression::at(value, location);
            if let Some(vector) = vector_of(path) {
                units.insert(path.to_vec(), vector_unit(vector.word).to_string());
                continue;
            }
            // An activity's read of an axis of the block's own, refused as
            // such rather than as one that no test sweeps, which no sweep
            // would answer.
            if let (Some(query), Some(axis)) = (readable.activity, expression::axis_of(path)) {
                let axes = BTreeSet::from([axis.to_string()]);
                self.error(file, at, use_axes_refusal(query, "column", &axes));
                resolved = false;
                continue;
            }
            if let [name] = path {
                if let Some(why) = (readable.unread)(name) {
                    self.error(file, at, why);
                    resolved = false;
                    continue;
                }
                if let Some(found) = readable.typed.get(name) {
                    axes.extend(found.axes.iter().cloned());
                    match &found.unit {
                        Some(unit) => {
                            units.insert(path.to_vec(), unit.clone());
                        }
                        None => resolved = false,
                    }
                    continue;
                }
            }
            match self.resolve(file, path, &scope) {
                Ok(named) => {
                    axes.extend(axes_of(&named));
                    units.insert(path.to_vec(), named.unit);
                }
                Err(why) => {
                    resolved = false;
                    if let Some(why) = why {
                        self.error(file, at, why);
                    }
                }
            }
        }
        if !resolved {
            return Typed { unit: None, axes };
        }
        let unit = match check_units(&converted.tree, &units) {
            Ok(checked) => Some(checked.unit().to_string()),
            Err(errors) => {
                for error in errors {
                    self.error(file, expression::at(value, &error.at), error.message);
                }
                None
            }
        };
        Typed { unit, axes }
    }
}

/// Why `what`, a column or a window's bound of the activity's query `name`,
/// reads none of `axes`, axes of the block's own, itself or through a
/// formula: its calls are at its block's use's conditions, which state the
/// condition's own axes alone.
pub(super) fn use_axes_refusal(name: &str, what: &str, axes: &BTreeSet<String>) -> String {
    let axes: Vec<&String> = axes.iter().collect();
    format!(
        "query {name} reads an activity, whose conditions are its block's use's, of {}, and its {what} reads {}, itself or through a formula, which they don't state",
        crate::diagnostic::listed(OWN_AXES),
        crate::diagnostic::listed(&axes)
    )
}
