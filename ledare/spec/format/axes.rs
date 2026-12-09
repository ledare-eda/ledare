// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The axes of a test's conditions that its figures vary over, and those
//! that its reductions over conditions collapse (proposals/done/spec_reductions.md,
//! "The model" and "Rules"; decisions/specs.md, "A reduction over a test's
//! conditions, `peak_to_peak(..., over = ..., per = ...)`, ..."): which the
//! checker holds a reduction's `over` and `per` to, and an expression's
//! operands to, and which the runner groups a test's conditions by.
//!
//! Of the condition's own axes, a test's conditions have each that any of
//! their products states, a product that states none of one being at its
//! nominal value; of the block's own, each that every product sweeps, a
//! `sweep(...)`'s name or a table of `points(...)`'s, whose columns are read
//! and are no axes. A measure's figure varies over every axis of its test's
//! conditions; a read of the condition over the axis that it reads, where
//! the test has it; a formula over what it reads; a derived value that a
//! reduction over conditions gave over the axes of its `per`, with those of
//! its `over` collapsed, for whatever reads it, however many derived values
//! lie between; any other derived value over what its expression reads; and
//! the parameters, the requirements, the PDK's descriptor, the layout and
//! literals over none. A table's case is read where the test's conditions
//! reach it alone, as the checker holds its reads (`TestAxes::reaches`).

use std::collections::{BTreeMap, BTreeSet};

use crate::expression::{self, CONDITION};
use crate::formulas::{Expanded, Factor, Formulas};
use crate::model::{AxisNames, Expectation, Expression, Test, axis, expectation};
use crate::names::OWN_AXES;

/// What an expression reads of the condition, by the axis that it varies
/// over where its test has it: an axis of the condition's own, `supply` of
/// `condition().vdd` and `condition().supply_scale`, `temperature` of
/// `condition().temperature`; or a name that an axis of the block's own
/// assigns, `condition()["iin"]`, a sweep's name or a column of points.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Read {
    Own(&'static str),
    Assigned(String),
}

/// What `path`, a name that an expression reads, reads of the condition,
/// where it reads it.
pub fn read(path: &[String]) -> Option<Read> {
    let [root, rest @ ..] = path else {
        return None;
    };
    if root != CONDITION {
        return None;
    }
    if let Some(name) = expression::axis_of(path) {
        return Some(Read::Assigned(name.to_string()));
    }
    match rest.first().map(String::as_str) {
        Some("vdd" | "supply_scale") => Some(Read::Own("supply")),
        Some("temperature") => Some(Read::Own("temperature")),
        _ => None,
    }
}

/// The axes of a test's conditions (`of`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TestAxes {
    /// Every axis that its conditions have, the condition's own first, in
    /// `OWN_AXES`' order, then the block's own, by their names.
    pub axes: Vec<String>,
    /// The block's own axes that some of its products sweep and others
    /// don't, by their names: a test that has any holds no reduction over
    /// conditions.
    pub partial: Vec<String>,
    /// The axis of the block's own that assigns each name that an
    /// expression reads of it, `condition()["iin"]`: a sweep's its own
    /// name, a table of points' each of its columns.
    pub assigned: BTreeMap<String, String>,
    /// The conditions, which say which of a table's cases a test reads
    /// (`reaches`); none where they are unknown, as every case is read.
    pub conditions: Option<Expanded>,
}

impl TestAxes {
    /// The axes of `expanded`, a test's conditions.
    pub fn of(expanded: &Expanded) -> TestAxes {
        let mut own = BTreeSet::new();
        let mut assigned = BTreeMap::new();
        let mut anywhere = BTreeSet::new();
        for found in expanded.axes() {
            match &found.kind {
                Some(axis::Kind::Corners(_)) => {
                    own.insert("corner");
                }
                Some(axis::Kind::PassiveCorners(_)) => {
                    own.insert("passive_corner");
                }
                Some(axis::Kind::Temperatures(_)) => {
                    own.insert("temperature");
                }
                Some(axis::Kind::Supplies(_)) => {
                    own.insert("supply");
                }
                Some(axis::Kind::Sweep(sweep)) => {
                    anywhere.insert(sweep.name.name.clone());
                    assigned.insert(sweep.name.name.clone(), sweep.name.name.clone());
                }
                Some(axis::Kind::Points(points)) => {
                    anywhere.insert(points.name.name.clone());
                    for column in &points.columns {
                        assigned.insert(column.name.clone(), points.name.name.clone());
                    }
                }
                Some(axis::Kind::Formula(_)) | None => {}
            }
        }
        let everywhere = swept_everywhere(expanded);
        let mut axes: Vec<String> = OWN_AXES
            .iter()
            .filter(|name| own.contains(*name))
            .map(|name| name.to_string())
            .collect();
        axes.extend(everywhere.iter().cloned());
        let partial = anywhere.difference(&everywhere).cloned().collect();
        TestAxes {
            axes,
            partial,
            assigned,
            conditions: Some(expanded.clone()),
        }
    }

    /// Whether a condition of the test stands in the cases `guards`, each
    /// a table's axis and its key in `1`, where a read in them stands
    /// (`Formulas::condition_reads`).
    pub fn reaches(&self, guards: &[(String, f64)]) -> bool {
        self.conditions
            .as_ref()
            .is_none_or(|conditions| crate::check::reaches(conditions, guards))
    }

    /// The axis that `read` varies over where the test has it.
    pub fn of_read(&self, read: &Read) -> Option<String> {
        let axis = match read {
            Read::Own(own) => own.to_string(),
            Read::Assigned(name) => self.assigned.get(name)?.clone(),
        };
        self.axes.contains(&axis).then_some(axis)
    }
}

/// The block's own axes that every product of `expanded` sweeps, by their
/// names: a product sweeps one that a factor of it sweeps, or that every
/// product of a sum among its factors sweeps.
fn swept_everywhere(expanded: &Expanded) -> BTreeSet<String> {
    let mut everywhere: Option<BTreeSet<String>> = None;
    for product in &expanded.products {
        let mut swept = BTreeSet::new();
        for factor in product {
            match factor {
                Factor::Axis(found) => match &found.kind {
                    Some(axis::Kind::Sweep(sweep)) => {
                        swept.insert(sweep.name.name.clone());
                    }
                    Some(axis::Kind::Points(points)) => {
                        swept.insert(points.name.name.clone());
                    }
                    _ => {}
                },
                Factor::Sum(sum) => swept.extend(swept_everywhere(sum)),
            }
        }
        everywhere = Some(match everywhere {
            None => swept,
            Some(before) => before.intersection(&swept).cloned().collect(),
        });
    }
    everywhere.unwrap_or_default()
}

/// The axes that a value varies over and those that the reductions over
/// conditions that it reads collapsed, itself or through derived values.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reach {
    pub varies: BTreeSet<String>,
    pub collapsed: BTreeSet<String>,
}

impl Reach {
    /// It and `other` together, as an expression's operands are.
    pub fn join(&mut self, other: &Reach) {
        self.varies.extend(other.varies.iter().cloned());
        self.collapsed.extend(other.collapsed.iter().cloned());
    }

    /// Whether it reads a reduction over conditions, which collapses one
    /// axis or more.
    pub fn grouped(&self) -> bool {
        !self.collapsed.is_empty()
    }
}

/// The axes' names that `axes`, a reduction's `over` or `per`, names:
/// those written in place, or a spec's formula's of a list of them; none
/// where it names a formula that `formulas` binds no such list as.
pub fn names(axes: &AxisNames, formulas: &Formulas) -> Vec<String> {
    match axes.formula.as_option() {
        Some(formula) => formulas.axes(&formula.name).unwrap_or_default(),
        None => axes.names.iter().map(|name| name.name.clone()).collect(),
    }
}

/// What a test's expressions read, as far as their axes go: its conditions'
/// axes, its formulas, its measures' names and each of its derived values'
/// reach, in their order, as far as they are known.
pub struct Scope<'s> {
    pub axes: &'s TestAxes,
    pub formulas: &'s Formulas,
    pub test: &'s Test,
    pub derived: &'s [Reach],
}

impl Scope<'_> {
    /// The reach of `path`, a name that an expression reads: a measure's
    /// figure varies over every axis of the test's, a derived value as it
    /// was found, a read of the condition over its axis, a formula over
    /// what it reads, and anything else over none.
    pub fn name(&self, path: &[String]) -> Reach {
        let Some(root) = path.first() else {
            return Reach::default();
        };
        let mut reach = Reach::default();
        if self.test.measures.iter().any(|m| &m.name == root) {
            reach.varies.extend(self.axes.axes.iter().cloned());
            return reach;
        }
        if let Some(index) = self.test.derived.iter().position(|d| &d.name == root) {
            return self.derived.get(index).cloned().unwrap_or_default();
        }
        if let Some(found) = read(path) {
            reach.varies.extend(self.axes.of_read(&found));
            return reach;
        }
        for found in self
            .formulas
            .condition_reads(root, &|guards| self.axes.reaches(guards))
        {
            reach.varies.extend(self.axes.of_read(&found));
        }
        reach
    }

    /// The reach of `expression`, each name that it reads, its statistics'
    /// arguments' too, joined; none where it doesn't convert.
    pub fn expression(&self, expression: &Expression) -> Reach {
        let mut reach = Reach::default();
        if let Ok(converted) = expression::tree(expression, true) {
            for (path, _) in converted.names() {
                reach.join(&self.name(path));
            }
        }
        reach
    }

    /// The reach of the derived value of `index`, of `self.derived`'s
    /// derived values above it: of a reduction over conditions, the axes of
    /// its `per`, with those of its `over` and those that its argument's
    /// reductions collapsed; else its expression's.
    pub fn derived_value(&self, index: usize) -> Reach {
        let entry = &self.test.derived[index];
        let argument = entry
            .value
            .as_option()
            .map(|value| self.expression(value))
            .unwrap_or_default();
        match entry.over.as_option() {
            Some(over) => reduced(argument, over, entry.per.as_option(), self.formulas),
            None => argument,
        }
    }

    /// The reach of `found`'s comparison, its value's, its entries' and its
    /// limit's bounds' together, as operands of one comparison: of a value
    /// that is a reduction over conditions, the axes of its `per`.
    pub fn expectation(&self, found: &Expectation) -> Reach {
        let mut value = found
            .value
            .as_option()
            .map(|value| self.expression(value))
            .unwrap_or_default();
        for entry in &found.entries {
            if let Some(entry) = entry.value.as_option() {
                value.join(&self.expression(entry));
            }
        }
        let mut reach = match found.over.as_option() {
            Some(over) => reduced(value, over, found.per.as_option(), self.formulas),
            None => value,
        };
        for bound in bounds(found) {
            reach.join(&self.expression(bound));
        }
        reach
    }
}

/// The reach of a reduction over conditions of an argument of `argument`'s,
/// collapsing `over` and keeping `per`.
fn reduced(
    argument: Reach,
    over: &AxisNames,
    per: Option<&AxisNames>,
    formulas: &Formulas,
) -> Reach {
    let mut collapsed = argument.collapsed;
    collapsed.extend(names(over, formulas));
    Reach {
        varies: per
            .map(|per| names(per, formulas))
            .unwrap_or_default()
            .into_iter()
            .collect(),
        collapsed,
    }
}

/// Each derived value's reach of `test`, in their order (`Scope::derived_value`).
pub fn derived(axes: &TestAxes, formulas: &Formulas, test: &Test) -> Vec<Reach> {
    let mut found: Vec<Reach> = Vec::with_capacity(test.derived.len());
    for index in 0..test.derived.len() {
        let reach = Scope {
            axes,
            formulas,
            test,
            derived: &found,
        }
        .derived_value(index);
        found.push(reach);
    }
    found
}

/// The bounds of `found`'s limit, in their order.
pub fn bounds(found: &Expectation) -> Vec<&Expression> {
    match &found.limit {
        Some(expectation::Limit::AtLeast(bound) | expectation::Limit::AtMost(bound)) => {
            vec![bound.as_ref()]
        }
        Some(expectation::Limit::Between(range)) => [range.low.as_option(), range.high.as_option()]
            .into_iter()
            .flatten()
            .collect(),
        Some(
            expectation::Limit::Within(tolerance) | expectation::Limit::WithinRelative(tolerance),
        ) => [
            tolerance.target.as_option(),
            tolerance.tolerance.as_option(),
        ]
        .into_iter()
        .flatten()
        .collect(),
        Some(expectation::Limit::IsTrue(_)) | None => Vec::new(),
    }
}

/// Whether `test` holds a reduction over conditions, in a derived value or
/// an expectation.
pub fn reduces_over_conditions(test: &Test) -> bool {
    test.derived.iter().any(|entry| entry.over.is_set())
        || test.expectations.iter().any(|found| found.over.is_set())
}

/// Whether `found`, an expectation of `test`, reads a reduction over
/// conditions, its value itself or its value or a bound through the
/// derived values that they read: an expectation held at the groups that it
/// keeps, not at its test's conditions.
pub fn reads_over_conditions(test: &Test, found: &Expectation) -> bool {
    if found.over.is_set() {
        return true;
    }
    let mut stack: Vec<&Expression> = found.value.as_option().into_iter().collect();
    stack.extend(
        found
            .entries
            .iter()
            .filter_map(|entry| entry.value.as_option()),
    );
    stack.extend(bounds(found));
    let mut seen = BTreeSet::new();
    while let Some(next) = stack.pop() {
        let Ok(converted) = expression::tree(next, true) else {
            continue;
        };
        for (path, _) in converted.names() {
            if test.measures.iter().any(|m| m.name == path[0]) {
                continue;
            }
            let Some(index) = test.derived.iter().position(|d| d.name == path[0]) else {
                continue;
            };
            if !seen.insert(index) {
                continue;
            }
            let entry = &test.derived[index];
            if entry.over.is_set() {
                return true;
            }
            stack.extend(entry.value.as_option());
        }
    }
    false
}
