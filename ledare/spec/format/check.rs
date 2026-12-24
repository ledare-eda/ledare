// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The checker: a bench and a spec checked against the schemas of their
//! block, its condition and its measurement types, before anything runs
//! (proposals/done/measurements.md, "Typed throughout"). It checks:
//!
//! - every expression's dimensions, by the quantity crate's checker, each
//!   name resolved first: the words' fields, the block's parameters
//!   `p().x`, its use's requirements `r().x`, the condition's
//!   `condition().vdd` and the framework's figures (`FRAMEWORK`); a
//!   fixture's own parameters and a test's measures, by their bare names;
//!   and of a spec the statistics of a population. A name of an earlier
//!   version of the format, `parameters.x`, is refused with what to write;
//! - each fixture's geometry, resolved with its elements' connections and the ports of
//!   the block under test: every element is placed with every connection on a net,
//!   its ground is a net of it, and each element's value is of its kind's
//!   dimension;
//! - each instance's type, fixture and parameters: each argument a field of
//!   the type's parameters, of its field's kind and dimension; every role
//!   bound, to a net or an element of the role's kind that the fixture's
//!   drawing has; every required field set; each fixture's own parameters
//!   given, each of its dimension;
//! - each spec's hooks, answered either way; every measure an instance of
//!   the bench; every name that an expectation reads one that exists; every
//!   expectation's value and limit of one dimension; and of a statistic of
//!   Monte Carlo samples, the estimate's arithmetic that Python's `Estimate`
//!   takes, its value of a unit and its limit no statistic (`estimates`);
//! - each file's formulas, in their order (`Formulas`): each of a value
//!   typed, of the names that a formula reads, the words' fields and the
//!   formulas above it, never a fixture's parameter, a measure or the
//!   layout, its kind a number or a quantity of its unit; each of
//!   conditions expanded; each use of one of its kind, a value where an
//!   expression reads it and conditions where a test's do, one that reads
//!   `process()` in a spec's expectations alone, one of a literal checked as
//!   the literal in its place, one of a constant held to an integer
//!   parameter's range as the constant is, and none of a computed value in a
//!   dimensioned value's exponent; and every formula read somewhere;
//! - each axis of the block's own, `sweep("iin", q("5e-6 A"), ...)`: its
//!   values quantities written in place, every unit of every sweep of its
//!   name in the spec of one dimension and one kind with every other, of
//!   `dB` too, which is of a dimension of its own; every expression that
//!   reads it, `condition()["iin"]`, through
//!   formulas too, typed at each of its units, and of its other axes', and
//!   at each case of each table and each entry of each dict by key that it
//!   reads, at most `MOST_UNIT_CHOICES`
//!   combinations, as a unit's expression's bounds take `(V/V)^20` and not
//!   `(yV/V)^20`; and each read of it where a
//!   condition has it: a test's measure whose instance reads it, in the
//!   bench, and a test's expectation that reads it, of a test whose
//!   conditions sweep it, once, and no DC state or activity, which a check
//!   builds at conditions of its own, which sweep none.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

use bounds::arithmetic::{self, Axis, Operand};
use quantity::evaluator::{Binary, Checked, Node, Value, check as check_units, evaluate};
use quantity_from_python::Location;

use crate::axes::{self, Reach, TestAxes};
use crate::bands::Band;
use crate::diagnostic::{At, Diagnostic, File, listed};
use crate::elements::{self, SWITCH_VALUES};
use crate::estimates::{self, Found, expression_exact, number};
use crate::expression::{
    self, CONDITION, LAYOUT, PARAMETERS, PDK, PROCESS, Population, REQUIREMENTS, Read, SCHEMATIC,
    axis_of,
};
use crate::formulas::{Expanded, Factor, Formulas};
use crate::model::{
    AxisNames, Bench, Binding, Element, Expectation, Expression, Fixture, FixtureUse, Formula,
    Instance, Keyed, Reference, Source, SourcesFor, Spec, Table, Test, argument, axis, element,
    expectation, formula, measure, source,
};
use crate::names::RENAMED;
use crate::ratios::{GREATEST_TO_LEAST_RATIO, RatioOf};
use crate::references::{self, written_kind};
use crate::roles::{Binds, ElementKind, Role, chained_input, driver_child};
use crate::schema::{
    Across, FieldType, Integer, Schema, Typed, field_names, field_type, is_required,
    read_condition, read_list, read_path,
};
use crate::structure;
use crate::transient;

/// A look's checker, with this module's (proposals/done/looks.md, step 3).
#[path = "look_check.rs"]
mod look_check;

/// A look's computed columns typed, with this module's (proposals/done/looks.md,
/// step 13).
#[path = "look_columns.rs"]
mod look_columns;

pub use look_check::{Inside, LookChecked, Sources, altered, check_look};
pub use look_columns::vector_unit;

/// The figures that the framework gives expressions beside the block's
/// messages, the condition's fields and a test's measures, each with its
/// unit, and whether only a spec's expressions read it: what no bench
/// measures (proposals/done/measurements.md, "Specs: data").
pub const FRAMEWORK: &[(&str, &str, bool)] = &[
    // The condition's supply over the nominal one, which `supplies` sets.
    ("condition().supply_scale", "1", false),
    // The area of the cell that the block's layout generator draws, and its
    // width.
    ("layout().area", "m^2", true),
    ("layout().width", "m", true),
    // The linear gradients across the die that every spec assumes, of
    // threshold and of current factor, at the condition's PDK
    // (blocks/process.py).
    ("process().threshold_gradient", "V/m", true),
    ("process().current_factor_gradient", "%/mm", true),
];

/// The field of `layout()` that is a map by the sensitive nets of the
/// block's schematic, each a map by aggressor of the capacitance that the
/// extracted block's wiring couples into the net (`Checker::coupling`).
pub const COUPLING: &str = "coupling";

/// The fields of `layout()` that are the size of the cell that the block's
/// layout draws, which only the drawn cell gives: a check before layout
/// leaves a test that reads one to the check after layout.
pub const LAYOUT_SIZE: &[&str] = &["area", "width"];

/// Every expression of `found`: its value, or the figures of its
/// `each({...})`, and its limit's operands.
pub fn expectation_expressions(found: &Expectation) -> Vec<&Expression> {
    let mut all: Vec<&Expression> = found.value.as_option().into_iter().collect();
    all.extend(
        found
            .entries
            .iter()
            .filter_map(|entry| entry.value.as_option()),
    );
    match &found.limit {
        Some(expectation::Limit::AtLeast(bound)) | Some(expectation::Limit::AtMost(bound)) => {
            all.push(bound);
        }
        Some(expectation::Limit::Between(range)) => {
            all.extend(range.low.as_option());
            all.extend(range.high.as_option());
        }
        Some(expectation::Limit::Within(tolerance)) => {
            all.extend(tolerance.target.as_option());
            all.extend(crate::band(tolerance).map(|(_, by)| by));
        }
        Some(expectation::Limit::IsTrue(_)) | None => {}
    }
    all
}

/// Every expression of `test` reachable from `roots`, walking through any
/// `test.derived` value that an expression reads (transitively, each derived
/// entry visited at most once). An expression that doesn't convert is still
/// included and contributes no further derived edges.
pub fn reachable_expressions<'a>(
    test: &'a Test,
    roots: impl IntoIterator<Item = &'a Expression>,
) -> Vec<&'a Expression> {
    let mut out = Vec::new();
    let mut stack: Vec<&'a Expression> = roots.into_iter().collect();
    stack.reverse();
    let mut seen_derived: BTreeSet<usize> = BTreeSet::new();
    while let Some(expr) = stack.pop() {
        out.push(expr);
        let Ok(converted) = expression::tree(expr, true) else {
            continue;
        };
        for (path, _) in converted.names() {
            if let [root] = path
                && !test.measures.iter().any(|m| m.name == *root)
                && let Some(idx) = test.derived.iter().position(|d| d.name == *root)
                && seen_derived.insert(idx)
                && let Some(derived_expr) = test.derived[idx].value.as_option()
            {
                stack.push(derived_expr);
            }
        }
    }
    out
}

fn expression_reads_layout_size(expression: &Expression) -> bool {
    expression::tree(expression, true).is_ok_and(|converted| {
        converted.names().into_iter().any(|(path, _)| {
            matches!(path, [root, field, ..] if root == LAYOUT && LAYOUT_SIZE.contains(&field.as_str()))
        })
    })
}

/// Whether `found` reads the size of the drawn cell, `layout().area` or
/// `layout().width` (`LAYOUT_SIZE`), directly in its own expressions; an
/// expression that doesn't convert reads nothing, as the checker refuses it
/// on its own.
pub fn reads_layout_size(found: &Expectation) -> bool {
    expectation_expressions(found)
        .into_iter()
        .any(expression_reads_layout_size)
}

/// Whether `found` of `test` reads the size of the drawn cell, `layout().area`
/// or `layout().width` (`LAYOUT_SIZE`), directly or through `test.derived`.
/// A spec's formula reads no `layout()`, so the expectation's own expressions
/// and the derived values they read say it all.
pub fn expectation_reads_layout_size(test: &Test, found: &Expectation) -> bool {
    reachable_expressions(test, expectation_expressions(found))
        .into_iter()
        .any(expression_reads_layout_size)
}

/// Whether any expectation of `test` reads the size of the drawn cell,
/// `layout().area` or `layout().width` (`LAYOUT_SIZE`), directly or through
/// `test.derived`.
pub fn test_reads_layout_size(test: &Test) -> bool {
    test.expectations
        .iter()
        .any(|found| expectation_reads_layout_size(test, found))
}

/// Each test of `spec` marked `run_only`, refused where it is marked: a
/// reading's mark, which narrows the spec's checks, so that no commit keeps
/// it. The lint's, never the formatter's, which prints the mark as any
/// other field, so that a spec that the formatter wrote passes its check
/// (decisions/specs.md, "The tests that a spec marks `run_only` are all
/// that its checks run, ...").
pub fn run_only_marks(spec: &Spec) -> Vec<Diagnostic> {
    spec.tests
        .iter()
        .filter_map(|test| {
            let marked = test.run_only.as_option()?;
            Some(Diagnostic::new(
                File::Spec,
                at(&marked.place),
                format!(
                    "test {} is marked run_only, which narrows the spec's checks for a reading: \
                     remove run_only before committing",
                    test.name
                ),
            ))
        })
        .collect()
}

/// The message of a PDK's descriptor, which `pdk()` reads, where the block's
/// descriptors hold it.
pub const PDK_MESSAGE: &str = "ledare.Pdk";

/// The enum of what a limit holds beside its use's requirement, a guideline
/// of the PDK's, whose values' names an expectation's `holds` writes, which
/// the condition's file imports (ledare/spec/holds.proto).
const HOLDS: &str = "ledare.Holds";

/// The MOSFETs' corners, and the resistors' and capacitors', by Ledare's
/// standard names (ledare/spec/conditions.py).
const CORNERS: &[&str] = &["tt", "ff", "ss", "fs", "sf"];
const PASSIVE_CORNERS: &[&str] = &["tt", "ll", "hh", "hl", "lh"];

/// A fixture, `name`, as `file` writes it: by its name in its bench, and as
/// the bench names it in a spec, `bench().follower`.
fn used_as(file: File, name: &str) -> String {
    match file {
        File::Bench => name.to_string(),
        File::Spec | File::Look => format!("bench().{name}"),
    }
}

/// The most combinations of the units of the axes of the block's own that
/// the checker types a bench and a spec at (`check`): a block sweeps an
/// axis in one unit or a few.
pub const MOST_UNIT_CHOICES: usize = 16;

/// What a typing of a bench and a spec reads the axes of the block's own,
/// the tables and the dicts by key in (`check`): each axis that it names in
/// its unit there, another than the first that a sweep of it states, and
/// each table or dict by key that it names at its case or entry of that
/// position, another than its first.
#[derive(Clone, Debug, Default)]
struct Choice {
    units: BTreeMap<String, String>,
    cases: BTreeMap<(File, String), usize>,
}

/// A table as the first typing typed it (`check`): its file, its name, its
/// place, its key's axis, and each case's key, its unit, and whether that
/// unit depends on another choice, as a case that reads a table or an axis
/// swept in several units, whose unit the first typing doesn't tell alone.
#[derive(Clone, Debug)]
struct TableUnits {
    file: File,
    name: String,
    at: Option<At>,
    axis: String,
    cases: Vec<(f64, String, bool)>,
}

/// A dict by key as the first typing typed it (`check`): its file, its
/// name, its place, and each entry's key, its unit, and whether that unit
/// depends on another choice, as a table's cases (`TableUnits`).
#[derive(Clone, Debug)]
struct KeyedUnits {
    file: File,
    name: String,
    at: Option<At>,
    entries: Vec<(String, String, bool)>,
}

/// What a typing reads a table at, as two keys compare (`check`): an
/// independent case's unit, or a dependent case itself.
#[derive(Clone, Debug, PartialEq)]
enum CaseUnit {
    Unit(String),
    Case(usize),
}

/// One way that `check` retypes the reads, what chooses it, an axis's units
/// or the key of the tables over an axis: where it is bound, the diagnostic
/// where the combinations are too many, and each option, the first the
/// first typing's, with what it sets of the choice and how a diagnostic
/// says it, of an axis's unit and of a table's case.
struct Dimension {
    file: File,
    at: Option<At>,
    refusal: String,
    options: Vec<(Choice, Vec<String>, Vec<String>)>,
}

/// Checks `bench` and `spec`, which reads it, against `schema`: every
/// diagnostic, the bench's then the spec's, each in the order of its file;
/// none where both check. Its expressions are typed with each axis of the
/// block's own in the first unit that a sweep of it states and each table
/// at its first case, and then again at each other combination of its
/// axes' units and its tables' cases, as the runner reads each condition's
/// value in its own unit and each table's case that the condition chooses,
/// so that every read, through formulas and tables too, types at each: an
/// operation that one unit takes past the bounds of a unit's expression,
/// as `(yV/V)^20`, where another doesn't, is refused where it stands,
/// saying in which unit or at which case, where the first typing found
/// nothing there. The tables over one axis take their cases of one key
/// together, as one condition chooses each one's, and two keys that type
/// every one of them alike are one; a case that reads a table or an axis
/// swept in several units is a choice of its own. The dicts by key are
/// typed so at each entry's unit, as the runner reads each key's: all of
/// them at their entries of one key together, as a value across a
/// collection reads each that it names at the collection's key.
pub fn check(bench: &Bench, spec: &Spec, schema: &Schema) -> Vec<Diagnostic> {
    check_typed(bench, spec, schema).0
}

/// The unit that the checker types each expectation's limit in, its first
/// bound's (the bound of `at_least` and `at_most`, the lower of `between`
/// and the target of `within`), by its test's name and its position among
/// the test's expectations: a field's declared unit, the unit of an axis's
/// first written value, a literal's own. A label is recorded in it where
/// its limits' units differ within a kind at the run (decisions/specs.md,
/// "A label is recorded in one unit, ...").
pub type TypedLimits = BTreeMap<(String, usize), String>;

/// As [`check`], with the unit that it types each expectation's limit in
/// (`TypedLimits`), of its first typing, at the first written unit of each
/// axis.
pub fn check_typed(bench: &Bench, spec: &Spec, schema: &Schema) -> (Vec<Diagnostic>, TypedLimits) {
    let (diagnostics, typed, _) = check_all(bench, spec, schema);
    (diagnostics, typed)
}

/// What the checker types each derived value of each test as, of those
/// that check, by its test's name and its own: its kind to a statistic's
/// arithmetic, a number, a quantity or a statistic of its kind, its unit
/// and, of a statistic, whether it is a difference (`arithmetic::Typed`),
/// and whether the run gives it in that unit (`Found::exact`), of its first
/// typing. The runner's tests hold the run's arithmetic of a statistic to
/// it (decisions/specs.md, "A statistic's arithmetic is defined once,
/// ...").
pub type TypedDerived = BTreeMap<(String, String), Found>;

/// As [`check`], with what it types each test's derived values as
/// (`TypedDerived`).
pub fn check_derived(
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
) -> (Vec<Diagnostic>, TypedDerived) {
    let (diagnostics, _, derived) = check_all(bench, spec, schema);
    (diagnostics, derived)
}

/// [`check`]'s diagnostics, with the units of its limits (`TypedLimits`)
/// and its derived values (`TypedDerived`) of its first typing.
fn check_all(
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
) -> (Vec<Diagnostic>, TypedLimits, TypedDerived) {
    let (mut diagnostics, axes, tables, keyed, (typed, derived)) =
        checked_at(bench, spec, schema, Choice::default());
    // The places that a diagnostic stands at, of the first typing and then
    // of each other, so that a fault that two units both meet is said once.
    let mut placed: Vec<(File, Option<At>)> = diagnostics.iter().map(|d| (d.file, d.at)).collect();
    let mut dimensions: Vec<Dimension> = Vec::new();
    for (name, swept) in &axes {
        let Swept::Typed(units) = swept else {
            continue;
        };
        if units.len() < 2 {
            continue;
        }
        dimensions.push(Dimension {
            file: File::Spec,
            at: units[0].1,
            refusal: format!(
                "the axes of the block's own are swept in more than {MOST_UNIT_CHOICES} combinations of their units, at each of which the checker types every read of them: state {name}'s values in fewer units, as in {}",
                units[0].0
            ),
            options: units
                .iter()
                .enumerate()
                .map(|(index, (unit, _))| {
                    if index == 0 {
                        return (Choice::default(), Vec::new(), Vec::new());
                    }
                    let mut choice = Choice::default();
                    choice.units.insert(name.clone(), unit.clone());
                    (
                        choice,
                        vec![format!("condition()[{q_name}] is in {unit}", q_name = crate::print::quote(name))],
                        Vec::new(),
                    )
                })
                .collect(),
        });
    }
    let mut over: BTreeMap<&str, Vec<&TableUnits>> = BTreeMap::new();
    for table in &tables {
        over.entry(&table.axis).or_default().push(table);
    }
    for (axis, over) in over {
        if let Some(dimension) = tables_dimension(axis, &over) {
            dimensions.push(dimension);
        }
    }
    if let Some(dimension) = keyed_dimension(&keyed.iter().collect::<Vec<_>>()) {
        dimensions.push(dimension);
    }
    let mut choices: Vec<(Choice, Vec<String>, Vec<String>)> =
        vec![(Choice::default(), Vec::new(), Vec::new())];
    for dimension in &dimensions {
        if choices.len() * dimension.options.len() > MOST_UNIT_CHOICES {
            diagnostics.push(Diagnostic::new(
                dimension.file,
                dimension.at,
                dimension.refusal.clone(),
            ));
            break;
        }
        choices = choices
            .into_iter()
            .flat_map(|(choice, units, cases)| {
                dimension.options.iter().map(move |(option, more, chosen)| {
                    let mut next = choice.clone();
                    next.units.extend(option.units.clone());
                    next.cases.extend(option.cases.clone());
                    (
                        next,
                        units.iter().chain(more).cloned().collect::<Vec<_>>(),
                        cases.iter().chain(chosen).cloned().collect::<Vec<_>>(),
                    )
                })
            })
            .collect();
    }
    for (choice, units, cases) in choices {
        // The first typing's, every axis in its first unit and every table
        // at its first case.
        if units.is_empty() && cases.is_empty() {
            continue;
        }
        let (found, _, _, _, _) = checked_at(bench, spec, schema, choice);
        for diagnostic in found {
            let place = (diagnostic.file, diagnostic.at);
            if !placed.contains(&place) {
                placed.push(place);
                // A table's phrase holds a comma, so that they are joined with
                // one before the last.
                let cases = match cases.as_slice() {
                    [] => String::new(),
                    [one] => one.clone(),
                    [rest @ .., last] => format!("{}, and {last}", rest.join(", ")),
                };
                let at = match (units.is_empty(), cases.is_empty()) {
                    (false, true) => format!("{}, as a sweep of it states", listed(&units)),
                    (true, false) => cases,
                    _ => format!("{}, as a sweep of it states, and {cases}", listed(&units)),
                };
                let message = format!("where {at}: {}", diagnostic.message);
                diagnostics.push(Diagnostic::new(diagnostic.file, diagnostic.at, message));
            }
        }
    }
    diagnostics.sort_by_key(|d| (d.file, d.at.map(|at| (at.start, at.end))));
    (diagnostics, typed, derived)
}

/// The tables over the axis `axis`, `over`, as one way to retype the reads
/// (`check`), where they have two: at the first typing's cases, each
/// table's first, and at each key of any of them, whether or not a test
/// sweeps the axis there, as a table means the same at each use, each table
/// at its case of the key, or its first where it has none, as a test that
/// sweeps the axis there doesn't read it; a key that reads every table as an
/// earlier one does, each case of one unit or the same dependent case, is the
/// earlier's.
fn tables_dimension(axis: &str, over: &[&TableUnits]) -> Option<Dimension> {
    let read = |indices: &[usize]| -> Vec<CaseUnit> {
        over.iter()
            .zip(indices)
            .map(|(table, &index)| match &table.cases[index] {
                (_, _, true) => CaseUnit::Case(index),
                (_, unit, false) => CaseUnit::Unit(unit.clone()),
            })
            .collect()
    };
    let first = vec![0; over.len()];
    let mut found: Vec<(Vec<usize>, Vec<CaseUnit>)> = vec![(first.clone(), read(&first))];
    let mut keys: Vec<f64> = over
        .iter()
        .flat_map(|table| table.cases.iter().map(|(key, _, _)| *key))
        .collect();
    keys.sort_by(f64::total_cmp);
    keys.dedup();
    for key in keys {
        let indices: Vec<usize> = over
            .iter()
            .map(|table| {
                table
                    .cases
                    .iter()
                    .position(|(found, _, _)| *found == key)
                    .unwrap_or(0)
            })
            .collect();
        let units = read(&indices);
        if !found.iter().any(|(_, earlier)| *earlier == units) {
            found.push((indices, units));
        }
    }
    if found.len() < 2 {
        return None;
    }
    let named = over[0];
    Some(Dimension {
        file: named.file,
        at: named.at,
        refusal: format!(
            "the axes of the block's own and the tables over them are read in more than {MOST_UNIT_CHOICES} combinations of their units and their cases, at each of which the checker types every read of them: state the cases of {}, a table of {axis}, in fewer units, as in {}",
            named.name, named.cases[0].1
        ),
        options: found
            .into_iter()
            .map(|(indices, _)| {
                let mut choice = Choice::default();
                let mut said = Vec::new();
                for (table, index) in over.iter().zip(indices) {
                    if index == 0 {
                        continue;
                    }
                    choice.cases.insert((table.file, table.name.clone()), index);
                    let (key, unit, dependent) = &table.cases[index];
                    said.push(if *dependent {
                        format!("{} is its case {key}", table.name)
                    } else {
                        format!("{} is its case {key}, in {unit}", table.name)
                    });
                }
                (choice, Vec::new(), said)
            })
            .collect(),
    })
}

/// The dicts by key, `over`, as one way to retype the reads (`check`),
/// where they have two: at the first typing's entries, each dict's first,
/// and at each key of any of them, each dict at its entry of the key, or
/// its first where it has none, as a value across a collection reads every
/// dict that it names at one key, the collection's; a key that reads every
/// dict as an earlier one does, each entry of one unit or the same
/// dependent entry, is the earlier's, as of the tables over one axis
/// (`tables_dimension`).
fn keyed_dimension(over: &[&KeyedUnits]) -> Option<Dimension> {
    let read = |indices: &[usize]| -> Vec<CaseUnit> {
        over.iter()
            .zip(indices)
            .map(|(keyed, &index)| match &keyed.entries[index] {
                (_, _, true) => CaseUnit::Case(index),
                (_, unit, false) => CaseUnit::Unit(unit.clone()),
            })
            .collect()
    };
    let first = vec![0; over.len()];
    let mut found: Vec<(Vec<usize>, Vec<CaseUnit>)> = vec![(first.clone(), read(&first))];
    let mut keys: Vec<&str> = over
        .iter()
        .flat_map(|keyed| keyed.entries.iter().map(|(key, _, _)| key.as_str()))
        .collect();
    keys.sort_unstable();
    keys.dedup();
    for key in keys {
        let indices: Vec<usize> = over
            .iter()
            .map(|keyed| {
                keyed
                    .entries
                    .iter()
                    .position(|(found, _, _)| found == key)
                    .unwrap_or(0)
            })
            .collect();
        let units = read(&indices);
        if !found.iter().any(|(_, earlier)| *earlier == units) {
            found.push((indices, units));
        }
    }
    if found.len() < 2 {
        return None;
    }
    let named = over[0];
    Some(Dimension {
        file: named.file,
        at: named.at,
        refusal: format!(
            "the axes of the block's own, the tables over them and the dicts by key are read in more than {MOST_UNIT_CHOICES} combinations of their units, their cases and their entries, at each of which the checker types every read of them: state the values of {}, a dict by key, in fewer units, as in {}",
            named.name, named.entries[0].1
        ),
        options: found
            .into_iter()
            .map(|(indices, _)| {
                let mut choice = Choice::default();
                let mut said = Vec::new();
                for (keyed, index) in over.iter().zip(indices) {
                    if index == 0 {
                        continue;
                    }
                    choice.cases.insert((keyed.file, keyed.name.clone()), index);
                    let (key, unit, dependent) = &keyed.entries[index];
                    said.push(if *dependent {
                        format!(
                            "{} is at its key {q_key}",
                            keyed.name,
                            q_key = crate::print::quote(key)
                        )
                    } else {
                        format!(
                            "{} is at its key {q_key}, in {unit}",
                            keyed.name,
                            q_key = crate::print::quote(key)
                        )
                    });
                }
                (choice, Vec::new(), said)
            })
            .collect(),
    })
}

/// Checks `bench` and `spec` against `schema`, each axis of the block's own
/// and each table and dict by key that `choice` names read in its unit or at
/// its case or entry there, and every other in the first unit that a sweep
/// of it states or at its first case or entry: the diagnostics, the spec's axes, and the tables and the
/// dicts by key as this typing typed them.
#[allow(clippy::type_complexity)]
fn checked_at(
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
    choice: Choice,
) -> (
    Vec<Diagnostic>,
    BTreeMap<String, Swept>,
    Vec<TableUnits>,
    Vec<KeyedUnits>,
    (TypedLimits, TypedDerived),
) {
    let mut checker = Checker {
        diagnostics: structure::bench(bench),
        choice,
        ..Checker::new(schema)
    };
    checker.diagnostics.extend(structure::spec(spec));
    // The axes of the block's own that the spec sweeps, which the bench's
    // expressions read as its own do.
    checker.sweeps(spec);
    checker.formulas(File::Bench, &bench.formulas);
    let facts = checker.bench(bench);
    checker.formulas(File::Spec, &spec.formulas);
    checker.spec(spec, &facts);
    checker.unused(
        File::Bench,
        &bench.formulas,
        &crate::formulas::read_in_bench(bench),
    );
    checker.unused(
        File::Spec,
        &spec.formulas,
        &crate::formulas::read_in_spec(spec),
    );
    let axes = std::mem::take(&mut checker.axes);
    let tables = std::mem::take(&mut checker.tables);
    let keyed = std::mem::take(&mut checker.keyed);
    let typed = std::mem::take(&mut checker.typed);
    let derived = std::mem::take(&mut checker.derived);
    (checker.sorted(), axes, tables, keyed, (typed, derived))
}

/// Checks `bench` alone against `schema`: with no spec, it sweeps no axis
/// of the block's own, so that a read of one is refused.
pub fn check_bench(bench: &Bench, schema: &Schema) -> Vec<Diagnostic> {
    let mut checker = Checker {
        diagnostics: structure::bench(bench),
        ..Checker::new(schema)
    };
    checker.formulas(File::Bench, &bench.formulas);
    checker.bench(bench);
    checker.unused(
        File::Bench,
        &bench.formulas,
        &crate::formulas::read_in_bench(bench),
    );
    checker.sorted()
}

/// Resolved `(element_name, connection_name) -> net_name` map for a fixture.
type ConnectionNets = BTreeMap<(String, String), String>;

/// What the checker knows of a fixture: its own parameters' dimensions, its
/// resolved fixture net names (when geometry connectivity validated), its
/// elements' kinds, and the axes of the block's own that its elements' values
/// read.
struct FixtureFacts {
    parameters: Vec<(String, String)>,
    nets: Option<BTreeSet<String>>,
    /// Resolved `(element_name, connection_name) -> net_name` when geometry
    /// connectivity succeeded.
    connection_nets: Option<ConnectionNets>,
    /// The single DUT element's name when the fixture places one DUT.
    dut_name: Option<String>,
    /// Its ground net, by its name, which a look's column can't read, as
    /// it is 0 V by definition and no simulation binds it.
    ground: String,
    elements: BTreeMap<String, ElementKind>,
    axes: Vec<AxisRead>,
}

/// What the checker knows of an instance: its type, where the schema has
/// it, the names that each role binds, and the axes of the block's own that
/// it reads, its fixture's, its fixture's parameters' values' and its
/// arguments'.
struct InstanceFacts {
    measurement: Option<Typed>,
    bindings: BTreeMap<String, Vec<String>>,
    axes: Vec<AxisRead>,
}

/// A unit of an axis of the block's own, and where the sweep that states
/// it names the axis.
type Stated = (String, Option<At>);

/// What a read of an axis of the block's own is typed in.
#[derive(Clone, Debug)]
enum Swept {
    /// Each unit that a sweep of it states, the first first, each with
    /// where its sweep names the axis, all of one dimension and one kind,
    /// pairwise, so that a read typed in one means what it does in the
    /// other; `check` types it in each.
    Typed(Vec<Stated>),
    /// Its sweeps' units are of two dimensions or kinds, which a diagnostic
    /// at a sweep says.
    Faulty,
}

/// How two units of what one read types can't both be read in one unit: of
/// two dimensions, or of one dimension and two kinds, each named.
enum Unlike {
    Dimension,
    Kind(&'static str, &'static str),
}

/// How `other` and `unit` are `Unlike`, if they are. Two units are of one
/// dimension where a value converts from one to the other, and of one kind
/// where they are both linear, both levels, both slopes or both absolute
/// temperatures (`quantity::kind`): a read typed in one is so typed in the
/// other, where `dBm` and `W`, of one dimension, aren't, as `dBm` times a
/// gain in dB is a level and `W` times one nothing. Each two are compared,
/// not each with the first.
fn unlike(other: &str, unit: &str) -> Option<Unlike> {
    if other == unit {
        return None;
    }
    if !quantity::same_dimension(other, unit).unwrap_or(false) {
        return Some(Unlike::Dimension);
    }
    let kind = |unit: &str| match quantity::kind(unit) {
        Ok("level") => "a level",
        Ok("slope") => "a slope",
        Ok("absolute") => "an absolute temperature",
        _ => "linear",
    };
    let (a, b) = (kind(other), kind(unit));
    (a != b).then_some(Unlike::Kind(a, b))
}

/// Why `unit`, a value's of the axis `name`, can't be swept beside `other`,
/// another of its units, which a sweep at `place` stated, or this one where
/// it is none, if it can't (`unlike`): as the first of the pair, whether the
/// fault is of dimension, not of kind.
fn unit_fault(name: &str, other: &str, place: Option<At>, unit: &str) -> Option<(bool, String)> {
    let where_other = match place {
        Some(place) => format!(" at {}:{}", place.line, place.column),
        None => String::new(),
    };
    match unlike(other, unit)? {
        Unlike::Dimension => Some((
            true,
            match place {
                None => format!(
                    "the axis {name} has values in {other} and in {unit}, of two dimensions: an axis's values are of one, as conditions.py's sweep holds them"
                ),
                Some(_) => format!(
                    "the axis {name} is swept in {other}{where_other} and here in {unit}, two dimensions: condition()[{q_name}] reads one quantity across the spec, the bench's reads too, so every sweep of it is of one dimension",
                    q_name = crate::print::quote(name)
                ),
            },
        )),
        Unlike::Kind(a, b) => Some((
            false,
            format!(
                "the axis {name} is swept in {other}{where_other}, {a}, and in {unit}, {b}: each read of condition()[{q_name}] is typed in one unit, which every value of the axis must be read as, and a level's arithmetic isn't a linear value's, as {other} and {unit} are of one dimension and not one kind: state every value in {unit}, or every one in {other}",
                q_name = crate::print::quote(name)
            ),
        )),
    }
}

/// Why `unit`, a value's of column `column` of `points(axis, ...)`, can't
/// stand beside `other`, another unit of `column` stated at `place`, or in
/// the same table where `place` is none, if it can't (`unlike`): as the
/// first of the pair, whether the fault is of dimension, not of kind.
fn column_unit_fault(
    axis: &str,
    column: &str,
    other: &str,
    place: Option<At>,
    unit: &str,
) -> Option<(bool, String)> {
    let where_other = match place {
        Some(place) => format!(" at {}:{}", place.line, place.column),
        None => String::new(),
    };
    let q_axis = crate::print::quote(axis);
    let q_col = crate::print::quote(column);
    match unlike(other, unit)? {
        Unlike::Dimension => Some((
            true,
            match place {
                None => format!(
                    "column {column} of points({q_axis}, ...) has values in {other} and in {unit}, of two dimensions: a column's values are of one dimension"
                ),
                Some(_) => format!(
                    "column {column} of points({q_axis}, ...) is in {other}{where_other} and here in {unit}, two dimensions: condition()[{q_col}] reads one quantity across the spec, the bench's reads too, so every value of it is of one dimension"
                ),
            },
        )),
        Unlike::Kind(a, b) => Some((
            false,
            format!(
                "column {column} of points({q_axis}, ...) is in {other}{where_other}, {a}, and in {unit}, {b}: each read of condition()[{q_col}] is typed in one unit, which every value of it must be read as, and a level's arithmetic isn't a linear value's, as {other} and {unit} are of one dimension and not one kind: state every value in {unit}, or every one in {other}"
            ),
        )),
    }
}

/// Where a read stands in a table's case: at the conditions whose value of
/// `axis`, the table's key, in `1`, is one of `keys`, as the runner reads a
/// case only where its key's value chooses it.
#[derive(Clone, Debug, PartialEq)]
struct Guard {
    axis: String,
    keys: Vec<f64>,
}

/// An axis of the block's own that a formula reads, itself or through the
/// formulas above it: at every condition, or, read in a table's case, at
/// those that its guards allow.
#[derive(Clone, Debug, PartialEq)]
struct AxisUse {
    axis: String,
    guards: Vec<Guard>,
}

/// A read of an axis of the block's own, `condition()["iin"]`: the axis's
/// name, the file and the place of the read, the formula through which it
/// reads it, where it reads it through one, and the cases of tables that it
/// stands in, which a test reads where its conditions reach them alone.
#[derive(Clone, Debug)]
struct AxisRead {
    axis: String,
    file: File,
    at: Option<At>,
    via: Option<String>,
    /// Of a table's key, the table's keys, among which is each value that
    /// the axis takes at a test's conditions that reach the read; `via`
    /// names the table.
    keys: Option<Vec<f64>>,
    guards: Vec<Guard>,
}

/// A read of an axis of the block's own by a table's key, which its uses
/// read through it: the axis, the table's keys, the table, and the cases of
/// other tables that it stands in.
#[derive(Clone, Debug)]
struct TableRead {
    axis: String,
    keys: Vec<f64>,
    table: String,
    guards: Vec<Guard>,
}

impl AxisRead {
    /// What reads the axis, as a message names it.
    fn reader(&self) -> String {
        let read = format!("condition()[{}]", crate::print::quote(&self.axis));
        match &self.via {
            Some(formula) => format!("{formula}, which reads {read},"),
            None => read,
        }
    }

    /// Where it reads it, as a message of the other file names it.
    fn where_in(&self) -> String {
        let file = match self.file {
            File::Bench => "the bench",
            File::Spec => "the spec",
            File::Look => "the look",
        };
        match self.at {
            Some(at) => format!("{file}'s {}:{}", at.line, at.column),
            None => file.to_string(),
        }
    }
}

struct BenchFacts {
    fixtures: BTreeMap<String, FixtureFacts>,
    instances: BTreeMap<String, InstanceFacts>,
}

/// What a test's measure reads: its instance, where the bench has it, and
/// the population around it.
struct MeasureFacts<'f> {
    name: &'f str,
    instance: Option<&'f InstanceFacts>,
    population: Option<Population>,
}

/// What a test's derived value above the current expression is typed as:
/// of a reduction over conditions of each sample of a population of Monte
/// Carlo samples, the population's measure, by its name, which a statistic
/// alone reads (proposals/done/spec_reductions.md, step 6).
struct DerivedFacts {
    unit: String,
    /// What it is to a statistic's arithmetic (`bounds::arithmetic`): a
    /// number or a quantity, of a reduction as its members are, or a
    /// statistic, a spread, another arithmetic estimate or a geometric one,
    /// which an expression that reads it takes so.
    operand: Operand,
    /// Of a statistic, whether it is a difference of values in its unit,
    /// which its arithmetic carries.
    difference: bool,
    /// Of a statistic, where its figures stand on its samples' axis.
    axis: Axis,
    fixed: bool,
    samples: Option<String>,
}

/// What a test's derived entry is, to expressions below it.
enum DerivedKind {
    Typed(DerivedFacts),
    /// Didn't check; earlier diagnostics say why.
    Unknown,
}

/// What a test's expressions read: its measures, all of its derived values'
/// names in written order, the derived entries typed so far (those above
/// `at`, or all of them when typing expectations), and which derived entries
/// have been read anywhere in the test.
struct TestScope<'f> {
    measures: &'f BTreeMap<String, MeasureFacts<'f>>,
    derived_names: &'f [&'f str],
    derived: &'f [DerivedKind],
    /// Index of the derived entry currently being typed, or `None` for an
    /// expectation.
    at: Option<usize>,
    read_derived: &'f RefCell<BTreeSet<usize>>,
}

/// Where an expression stands, and so what its names are.
enum Scope<'f> {
    /// A fixture's element's value: the block's messages, the condition,
    /// and the fixture's own parameters.
    Fixture(&'f [(String, String)]),
    /// An instance's parameter, a fixture's parameter's value, an
    /// activity's times: the block's messages and the condition.
    Bench,
    /// A derived value or an expectation of a test: the block's messages, the
    /// condition, the framework's figures, the test's measures and the
    /// derived values bound above it.
    Test(&'f TestScope<'f>),
    /// The formula of this index of its file: the block's messages, the
    /// condition, of a spec's the gradients that it assumes, and the
    /// formulas above it.
    Formula(usize),
}

/// What a formula is, to the uses that read it.
#[derive(Clone, Debug)]
enum Kind {
    /// A value: its unit, whether it is a number, the word that a spec's
    /// expectations alone read that it reads, the gradients, `process()`,
    /// or the PDK's descriptor, `pdk()`, if any, of a constant, its value
    /// where it evaluates, and whether the run gives it in `unit` itself,
    /// as its expression written in place (`expression_exact`).
    Value {
        unit: String,
        number: bool,
        process: Option<&'static str>,
        constant: Option<Value>,
        axes: Vec<AxisUse>,
        fixed: bool,
        /// The tables that it reads, itself or through formulas above it.
        tables: Vec<TableRead>,
    },
    /// A dict by key: its entries' unit, the first's, all of one
    /// dimension, the word that a spec's expectations alone read that they
    /// read, and the axes of the block's own and the tables that they read,
    /// itself or through formulas above it, which an expectation's value
    /// across a collection reads at each of its keys, as a value's are.
    Keyed {
        unit: String,
        process: Option<&'static str>,
        axes: Vec<AxisUse>,
        tables: Vec<TableRead>,
    },
    /// A product of conditions.
    Conditions,
    /// A list of axes' names, which a reduction over conditions' `over` and
    /// `per` alone read.
    Axes,
    /// What didn't check, whose diagnostics say why.
    Unknown,
}

/// What the checker knows of a file's formulas: each converted or
/// expanded, and each typed in its order, as those below it read it.
struct FormulaFacts {
    formulas: Formulas,
    kinds: Vec<Kind>,
}

/// Why a name doesn't resolve; none where an earlier diagnostic says it.
type Unresolved = Option<String>;

/// The framework's figures that are numbers, as Python reads a
/// float, not quantities: the condition's supply over the nominal one.
const NUMBERS: &[&str] = &["condition().supply_scale"];

/// What a name reads: its unit, whether it is a number, not a quantity
/// (`estimates`), the word that a spec's expectations alone read that it
/// reads, itself or through a formula, the gradients that every spec
/// assumes, `process()`, or the PDK's descriptor, `pdk()`, if any, of a
/// formula of a constant, its value, which the checker evaluates as it
/// would the constant written in place, the axes of the block's own that
/// it reads, itself or through a formula, the formula, if any, and whether
/// the runner gives its value in `unit` itself, as the condition's own
/// figures and a measure's result's quantity figures (`fixed`).
struct Named {
    unit: String,
    /// Its kind to a statistic's arithmetic: a number, as Python reads a
    /// float, or a quantity; or, of a name that reads a statistic of Monte
    /// Carlo samples, through a derived value, a spread, another arithmetic
    /// estimate or a geometric one, whose arithmetic is its own.
    operand: Operand,
    /// Of a statistic, whether it is a difference of values in its unit.
    difference: bool,
    /// Of a statistic, where its figures stand on its samples' axis.
    axis: Axis,
    process: Option<&'static str>,
    constant: Option<Value>,
    axes: Vec<AxisUse>,
    via: Option<String>,
    fixed: bool,
    /// The tables that it reads, through the formula that it is.
    tables: Vec<TableRead>,
}

/// A number where `number` says, else a quantity, to a statistic's
/// arithmetic.
fn number_or_quantity(number: bool) -> Operand {
    if number {
        Operand::Number
    } else {
        Operand::Quantity
    }
}

impl Named {
    /// Whether it is a number, as Python reads a float.
    fn number(&self) -> bool {
        self.operand == Operand::Number
    }

    /// A figure of `unit`, a number where `number` is, that reads nothing
    /// else.
    fn figure(unit: String, number: bool) -> Named {
        Named {
            unit,
            operand: number_or_quantity(number),
            difference: false,
            axis: Axis::Off,
            process: None,
            constant: None,
            axes: Vec::new(),
            via: None,
            fixed: false,
            tables: Vec::new(),
        }
    }
}

/// An expression checked: its unit, of an expression that reads no
/// statistic of Monte Carlo samples the quantity crate's typed tree, and of
/// one that reads a statistic none, as its value is the statistic's
/// arithmetic's (`estimates::typed`); what it is to a statistic's
/// arithmetic, a number, a quantity or a statistic of its kind, and of a
/// statistic whether it is a difference; whether it is a constant, which
/// reads no name but formulas of constants, where it reads each statistic
/// of Monte Carlo samples, by its marker or a derived value's name, the
/// statistics called directly in the expression, the word that a spec's
/// expectations alone read that it reads, `process()` or `pdk()`, itself or
/// through a formula, the values of the formulas of constants that it
/// reads, and whether its unit is the one that the run gives it across
/// every condition (`fixed`, computed from the expression's structure by
/// `expression_exact`: true only when every leaf outside
/// `to(..., "<unit>")` is exact — a literal, constant, number, the
/// condition's own figure, a single-unit fixed table, or a measure's
/// result's non-length figure).
struct TypedExpression {
    checked: Option<Checked<Location>>,
    unit: String,
    operand: Operand,
    difference: bool,
    axis: Axis,
    constant: bool,
    fixed: bool,
    /// Where it reads each statistic of Monte Carlo samples, by its path,
    /// which a refusal of one stands at: whether it is a statistic is its
    /// kind's (`operand`), which its arithmetic gives.
    statistic_places: BTreeMap<Vec<String>, Option<At>>,
    statistics: Vec<(&'static str, Option<At>)>,
    process: Option<&'static str>,
    constants: BTreeMap<Vec<String>, Value>,
}

/// What a limit that holds a guideline reads of the values that it holds:
/// their unit, the first's, which its bounds are held to, and each one,
/// a member (`Member`).
type Held = (String, Vec<Member>);

/// A value that a limit holds, as a guideline reads it: its key, of a
/// member of `each({...})`, which its label names (`bounds::keyed_label`),
/// its own unit and its kind.
type Member = (Option<String>, String, Operand);

/// A checked expectation or derived expression's value facts.
struct Valued {
    unit: String,
    /// What it is to a statistic's arithmetic: a number or a quantity, or a
    /// statistic, a spread, which is never negated, another arithmetic
    /// estimate, or a geometric one, of which a spread, a factor, holds no
    /// guideline.
    operand: Operand,
    /// Of a statistic, whether it is a difference of values in its unit.
    difference: bool,
    /// Of a statistic, where its figures stand on its samples' axis.
    axis: Axis,
    fixed: bool,
    /// The statistic called directly in the expression, if any (used to
    /// refuse a collection reduction wrapping a statistic in one expression).
    statistic: Option<(&'static str, Option<At>)>,
}

impl Valued {
    /// Whether it is a number, as Python reads a float.
    fn number(&self) -> bool {
        self.operand == Operand::Number
    }

    /// What a reduction of it, over a collection or the test's conditions,
    /// is to a statistic's arithmetic: a number where its members are, as
    /// the run reduces numbers to a number, else a quantity, as no
    /// statistic is reduced.
    fn reduced(&self) -> Operand {
        number_or_quantity(self.number())
    }

    /// What a limit that holds a guideline reads of it: its unit, and its
    /// kind, as its final operand says, through derived values too, which
    /// the core's `Statistic.spread` and `geometric` say alike and which the
    /// one definition of a statistic's arithmetic holds to the guideline
    /// (`arithmetic::holds`).
    fn held(&self) -> Held {
        (
            self.unit.clone(),
            vec![(None, self.unit.clone(), self.operand)],
        )
    }
}

/// A bound of an expectation's limit, checked: its unit, and whether the
/// run gives it in that unit (`exact`), as the expectation core holds a
/// limit's units, each a unit and not a dimension (ledare/spec/recording.rs):
/// a range's bounds in one, a tolerance in its target's differences' and a
/// relative one about a target whose 0 is a quantity's.
struct Bound {
    unit: String,
    exact: bool,
}

struct Checker<'s> {
    schema: &'s Schema,
    diagnostics: Vec<Diagnostic>,
    /// The unit that it types each expectation's limit in, its first
    /// bound's, by its test's name and its position there (`TypedLimits`).
    typed: TypedLimits,
    /// What it types each test's derived values as (`TypedDerived`).
    derived: TypedDerived,
    /// Each file's formulas, as far as they are typed.
    formulas: BTreeMap<File, FormulaFacts>,
    /// The axes and `points` columns of the block's own that the spec
    /// assigns, by name, and what an expression that reads one,
    /// `condition()["iin"]`, is typed in (`sweeps`).
    axes: BTreeMap<String, Swept>,
    /// The names of `sweep(...)` axes in the spec (`sweeps`).
    sweep_axes: BTreeSet<String>,
    /// Each `points(...)` axis's name and its columns (`sweeps`).
    points_axes: BTreeMap<String, Vec<String>>,
    /// Each column name assigned by a `points(...)` axis, mapped to the first
    /// `points` axis name that defines it (`sweeps`).
    points_columns: BTreeMap<String, String>,
    /// The unit that each axis that it names is read in, another than the
    /// first that a sweep of it states, and the case that each table that
    /// it names is read at, another than its first (`check`).
    choice: Choice,
    /// Each table that typed, in its file's order, the bench's first, with
    /// its cases' units (`check`).
    tables: Vec<TableUnits>,
    /// Each dict by key that typed, in its file's order, with its entries'
    /// units (`check`).
    keyed: Vec<KeyedUnits>,
    /// The reads of those axes by the expressions checked since it was last
    /// taken (`take_reads`), which the entry that holds them answers for.
    reads: Vec<AxisRead>,
    /// Whether a measure's figure may read across a collection, every
    /// element's, as the value of `each(...)` or `worst(...)` does, and the
    /// collections that the figures typed since read across, each by its
    /// whole path (`crossed_value`).
    crossable: Cell<bool>,
    crossings: RefCell<Vec<String>>,
    /// Of a reduction over conditions' argument, which reads a figure of
    /// each sample of a population of Monte Carlo samples as each sample's
    /// one value, the populations that the figures typed since read, each
    /// by its measure's name, once; none elsewhere, where a population is
    /// read through a statistic alone (`reduced_over`).
    sampled: RefCell<Option<Vec<String>>>,
    /// Whether the names typed are a statistic's argument's, which alone
    /// reads a derived value of each sample (`statistic`).
    in_statistic: Cell<bool>,
    /// The file whose entries read the bench's measures at conditions that
    /// they sweep, a spec's tests, or a look's queries that simulate
    /// (look_check.rs), where the axes that they sweep are checked.
    spec_file: File,
    /// Of an instance that a look writes or alters, which of its parts are
    /// the look's (`Owned`); none of a bench's own.
    owned: Option<Owned>,
}

/// Of an instance that a look writes whole or alters (look_check.rs), the
/// parts that are the look's, whose diagnostics stand in the look's file
/// and which read the look's formulas: every part of one written whole, and
/// of one altered, the parameters of its type and of its fixture and the
/// condition of its own that it replaces. The rest is the bench's, which
/// reads the bench's. The runner evaluates each part by its file's formulas
/// when it plans a pool of the look's own (`spec_lowered`; proposals/done/looks.md,
/// step 9).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Owned {
    pub whole: bool,
    pub arguments: BTreeSet<String>,
    pub parameters: BTreeSet<String>,
    pub at: bool,
}

impl Owned {
    /// The parts of an instance that a look writes whole: every one.
    pub fn whole() -> Owned {
        Owned {
            whole: true,
            ..Owned::default()
        }
    }

    /// Whether the parameter `name` of the instance's type is the look's.
    pub fn argument(&self, name: &str) -> bool {
        self.whole || self.arguments.contains(name)
    }

    /// Whether the parameter `name` of the instance's fixture is the look's.
    pub fn parameter(&self, name: &str) -> bool {
        self.whole || self.parameters.contains(name)
    }
}

/// The reductions that order a collection's figures or a test's
/// conditions' and reduce them to one, which `over` and `per` take, beside
/// `sum`, which only adds a collection's.
const ORDERED_REDUCTIONS: &[&str] = &["greatest", "least", "peak_to_peak", GREATEST_TO_LEAST_RATIO];

/// The word of `expectation`'s reduction of `ORDERED_REDUCTIONS`, if any.
fn ordered_reduction(expectation: &Expectation) -> Option<&'static str> {
    [
        expectation.greatest,
        expectation.least,
        expectation.peak_to_peak,
        expectation.greatest_to_least_ratio,
    ]
    .iter()
    .position(|set| *set)
    .map(|index| ORDERED_REDUCTIONS[index])
}

/// The word of `entry`'s reduction of `ORDERED_REDUCTIONS`, a derived
/// value's, if any.
fn derived_reduction(entry: &crate::model::Derived) -> Option<&'static str> {
    [
        entry.greatest,
        entry.least,
        entry.peak_to_peak,
        entry.greatest_to_least_ratio,
    ]
    .iter()
    .position(|set| *set)
    .map(|index| ORDERED_REDUCTIONS[index])
}

fn at(place: &crate::model::Place) -> Option<At> {
    At::of(place)
}

/// Whether an expression in `unit` may stand where a bench's value of
/// `dimension` does, a type's parameter, an element's value or a fixture's
/// parameter: where it converts to it, or where `dimension` is `any`. So a
/// level stands for a value of its linear unit, converted as a comparison
/// converts it, `q("-10 dBm")` for a parameter in `W`, and a value in dB for
/// none of a linear unit's, as dB converts to none: `q("20 dB")` for a
/// parameter in `V/V` is refused, and `amplitude_ratio(q("20 dB"))` states
/// the ratio. The loader holds a file's quantity to its field's kind too
/// (`quantity::of_dimension`).
fn converts(unit: &str, dimension: &str) -> bool {
    dimension == quantity::ANY || quantity::same_dimension(unit, dimension) == Ok(true)
}

/// Why an expression in `unit` doesn't stand where a value of `dimension`
/// does (`converts`): of a value in dB for a ratio's, what states it as
/// one, `amplitude_ratio(x)` for a parameter of `V/V` as of `1`, as like
/// units cancel and a conversion's number is of every ratio's dimension.
fn no_dimension(what: &str, dimension: &str, unit: &str) -> String {
    let hint = if quantity::unspecified_ratio_level(unit) == Ok(true)
        && bounds::logarithmic_compound(unit) == Ok(false)
        && quantity::is_ratio(dimension) == Ok(true)
    {
        ": a value in dB converts to no linear unit, and amplitude_ratio(x) or power_ratio(x) \
         states it as a ratio, of amplitudes or of powers"
    } else {
        ""
    };
    format!("{what} is of dimension {dimension}, and this is in {unit}{hint}")
}

impl<'s> Checker<'s> {
    /// A checker of `schema` that has checked nothing yet: no formulas, no
    /// axes swept, each axis read in its first unit.
    fn new(schema: &'s Schema) -> Checker<'s> {
        Checker {
            schema,
            diagnostics: Vec::new(),
            typed: TypedLimits::new(),
            derived: TypedDerived::new(),
            formulas: BTreeMap::new(),
            axes: BTreeMap::new(),
            sweep_axes: BTreeSet::new(),
            points_axes: BTreeMap::new(),
            points_columns: BTreeMap::new(),
            choice: Choice::default(),
            tables: Vec::new(),
            keyed: Vec::new(),
            reads: Vec::new(),
            crossable: Cell::new(false),
            crossings: RefCell::new(Vec::new()),
            sampled: RefCell::new(None),
            in_statistic: Cell::new(false),
            spec_file: File::Spec,
            owned: None,
        }
    }
}

impl Checker<'_> {
    fn error(&mut self, file: File, at: Option<At>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(file, at, message));
    }

    /// What an entry of `spec_file` is called, a spec's test or a look's
    /// query.
    fn entry(&self) -> &'static str {
        match self.spec_file {
            File::Look => "query",
            _ => "test",
        }
    }

    /// The file of the instance that the checker types: the bench's, or the
    /// look's where the look writes it whole (`Owned`).
    fn instance_file(&self) -> File {
        match &self.owned {
            Some(owned) if owned.whole => File::Look,
            _ => File::Bench,
        }
    }

    /// The file of the instance's argument `name`: the look's where the look
    /// writes the instance whole or replaces the argument (`Owned`).
    fn argument_file(&self, name: &str) -> File {
        match &self.owned {
            Some(owned) if owned.whole || owned.arguments.contains(name) => File::Look,
            _ => File::Bench,
        }
    }

    fn sorted(mut self) -> Vec<Diagnostic> {
        self.diagnostics
            .sort_by_key(|d| (d.file, d.at.map(|at| (at.start, at.end))));
        // One fault reported twice at one place is one; two without a
        // place, in a model that no file was read into, are two.
        self.diagnostics
            .dedup_by(|later, earlier| later.at.is_some() && later == earlier);
        self.diagnostics
    }

    // -----------------------------------------------------------------------
    // Expressions.
    // -----------------------------------------------------------------------

    /// The unit of `expression` in `scope`, where it checks; else none, each
    /// error a diagnostic.
    fn expression(&mut self, file: File, expression: &Expression, scope: &Scope) -> Option<String> {
        self.checked(file, expression, scope)
            .map(|typed| typed.unit)
    }

    /// `expression` checked in `scope`; else none, each error a diagnostic.
    fn checked(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
    ) -> Option<TypedExpression> {
        self.checked_reading(file, expression, scope, false)
    }

    /// As `checked`, refusing more than one statistic in the expression
    /// where `one_statistic` says so, as a derived value holds one, once its
    /// names resolve and before its arithmetic is typed.
    fn checked_reading(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
        one_statistic: bool,
    ) -> Option<TypedExpression> {
        let statistics = matches!(scope, Scope::Test(_));
        let mut converted = match expression::tree(expression, statistics) {
            Ok(converted) => converted,
            Err(errors) => {
                for (at, message) in errors {
                    self.error(file, at, message);
                }
                return None;
            }
        };
        // Each literal formula that the scope reads in its literal's place,
        // as the runner reads it (`Formulas::in_place`), in its statistics'
        // arguments too.
        if let Some(facts) = self.formulas.get(&file) {
            let visible = |name: &str| {
                self.formula_index(file, name, scope)
                    .is_some_and(|index| !matches!(scope, Scope::Formula(at) if index >= *at))
            };
            facts.formulas.in_place(&mut converted.tree, &visible);
            for read in &mut converted.statistics {
                facts.formulas.in_place(&mut read.argument, &visible);
            }
        }
        let mut units = BTreeMap::new();
        let mut numbers = BTreeSet::new();
        let mut statistic_places = BTreeMap::new();
        // What each name that reads a statistic of Monte Carlo samples is to
        // its arithmetic, by its path.
        let mut statistic_kinds: BTreeMap<Vec<String>, Found> = BTreeMap::new();
        let mut constants = BTreeMap::new();
        let mut named_fixed: BTreeMap<Vec<String>, bool> = BTreeMap::new();
        let mut resolved = true;
        let mut process = None;
        let mut formulas = BTreeSet::new();
        let names = expression::names(&converted.tree);
        // A constant reads no name but formulas of constants.
        let mut constant = converted.statistics.is_empty();
        for (path, location) in names {
            if self.formula_index(file, &path[0], scope).is_some() {
                formulas.insert(path[0].clone());
            }
            match self.resolve(file, path, scope) {
                Ok(named) => {
                    self.read_axes(file, expression::at(expression, location), &named);
                    if named.operand.estimated() {
                        statistic_places
                            .insert(path.to_vec(), expression::at(expression, location));
                        statistic_kinds.insert(
                            path.to_vec(),
                            Found {
                                typed: arithmetic::Typed {
                                    operand: named.operand,
                                    unit: named.unit.clone(),
                                    difference: named.difference,
                                    axis: named.axis,
                                },
                                exact: named.fixed,
                            },
                        );
                        named_fixed.insert(path.to_vec(), false);
                    } else {
                        named_fixed.insert(
                            path.to_vec(),
                            named.fixed || named.number() || named.constant.is_some(),
                        );
                    }
                    if named.number() {
                        numbers.insert(path.to_vec());
                    }
                    process = process.or(named.process);
                    match named.constant {
                        Some(value) => {
                            constants.insert(path.to_vec(), value);
                        }
                        None => constant = false,
                    }
                    units.insert(path.to_vec(), named.unit);
                }
                Err(why) => {
                    resolved = false;
                    if let Some(why) = why {
                        self.error(file, expression::at(expression, location), why);
                    }
                }
            }
        }
        let mut statistics_read: Vec<(&'static str, Option<At>)> = Vec::new();
        for read in &converted.statistics {
            statistics_read.push((read.statistic.name, read.at));
            for (path, _) in expression::names(&read.argument) {
                if self.formula_index(file, &path[0], scope).is_some() {
                    formulas.insert(path[0].clone());
                }
            }
            match self.statistic(file, expression, read, scope) {
                Some(found) => {
                    if found.typed.operand.estimated() {
                        statistic_places.insert(vec![read.marker.clone()], read.at);
                        statistic_kinds.insert(vec![read.marker.clone()], found.clone());
                    }
                    named_fixed.insert(vec![read.marker.clone()], false);
                    units.insert(vec![read.marker.clone()], found.typed.unit);
                }
                None => resolved = false,
            }
        }
        // A dimensioned value's exponent is read exactly, as the fraction
        // that its written numbers make; a formula's value, which isn't a
        // literal, the evaluator reads as a double, refusing it there in
        // words that don't say why. A dimensionless value's exponent, and a
        // value in dB's, whose unit no exponent changes, is evaluated,
        // written or named alike.
        if resolved {
            let trees = std::iter::once(&converted.tree)
                .chain(converted.statistics.iter().map(|read| &read.argument));
            for (base, location) in trees.flat_map(|tree| exponent_reads(tree, &formulas)) {
                let dimensioned = check_units(base, &units).is_ok_and(|checked| {
                    let unit = checked.unit();
                    quantity::convert(1.0, unit, "1").is_err()
                        && !(quantity::unspecified_ratio_level(unit) == Ok(true)
                            && bounds::logarithmic_compound(unit) == Ok(false))
                });
                if dimensioned {
                    self.error(
                        file,
                        expression::at(expression, &location),
                        "a dimensioned value's exponent is read exactly, as the fraction that its written numbers make, and a formula's computed value isn't: write the exponent in place, or bind a formula to a number alone",
                    );
                    return None;
                }
            }
        }
        if one_statistic
            && resolved
            && let [(first, _), (second, second_at), ..] = statistics_read.as_slice()
        {
            self.error(
                file,
                second_at.or_else(|| At::of(&expression.place)),
                format!(
                    "a derived value holds at most one reduction, and this reads both {first}(...) and {second}(...): derive one in derived = [...] and read it here"
                ),
            );
            return None;
        }
        // Of an expression that reads no statistic of Monte Carlo samples,
        // the quantity crate's typing; of one that reads a statistic, the
        // statistic's arithmetic, each step of which the one definition that
        // the core takes too says (`estimates::typed`), the parts that read
        // no statistic typed by the quantity crate.
        let found = if statistic_kinds.is_empty() {
            check_units(&converted.tree, &units)
                .map(|checked| {
                    let found = Found {
                        typed: arithmetic::Typed {
                            operand: number_or_quantity(number(&converted.tree, &numbers)),
                            unit: checked.unit().to_string(),
                            difference: false,
                            axis: Axis::Off,
                        },
                        exact: expression_exact(&converted.tree, &named_fixed),
                    };
                    (Some(checked), found)
                })
                .map_err(|errors| {
                    errors
                        .into_iter()
                        .map(|error| (error.at, error.message))
                        .collect()
                })
        } else {
            estimates::typed(
                &converted.tree,
                &statistic_kinds,
                &units,
                &numbers,
                &named_fixed,
            )
            .map(|found| (None, found))
        };
        match found {
            Ok((checked, found)) if resolved => Some(TypedExpression {
                checked,
                unit: found.typed.unit,
                operand: found.typed.operand,
                difference: found.typed.difference,
                axis: found.typed.axis,
                constant,
                fixed: found.exact,
                statistic_places,
                statistics: statistics_read,
                process,
                constants,
            }),
            Ok(_) => None,
            Err(errors) => {
                for (at, message) in errors {
                    // A name that didn't resolve has its own diagnostic.
                    if !message.starts_with("nothing is named") {
                        self.error(file, expression::at(expression, &at), message);
                    }
                }
                None
            }
        }
    }

    /// The unit of an expectation's value, `expression`, in `scope`, where it
    /// checks: of a statistic of Monte Carlo samples, by the statistic's
    /// arithmetic that the core takes too (`estimates::typed`), a quotient
    /// by a quantity in the quotient of their units; else none, each error a
    /// diagnostic.
    fn value(&mut self, file: File, expression: &Expression, scope: &Scope) -> Option<Held> {
        self.estimated_value(file, expression, scope, false)
            .map(|valued| valued.held())
    }

    /// As `value`, and its full typed facts (number, operand, difference,
    /// fixed, direct statistic call). When `max_one_statistic` is set (for a
    /// `derived` entry), refuses more than one statistic in the expression.
    fn estimated_value(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
        max_one_statistic: bool,
    ) -> Option<Valued> {
        let typed = self.checked_reading(file, expression, scope, max_one_statistic)?;
        Some(Valued {
            unit: typed.unit,
            operand: typed.operand,
            difference: typed.difference,
            axis: typed.axis,
            fixed: typed.fixed,
            statistic: typed.statistics.first().copied(),
        })
    }

    /// The unit of the figures of `each({...})`, `entries`, of the
    /// expectation `label`, in `scope`, a test's, and whether each is a
    /// spread of samples: each typed as an expectation's value is (`value`),
    /// all of one dimension, as one limit holds them; else none, each error
    /// a diagnostic.
    fn each_entries(
        &mut self,
        file: File,
        label: &str,
        entries: &[Binding],
        scope: &Scope,
    ) -> Option<Held> {
        let mut found: Option<(&str, String, Vec<Member>)> = None;
        let mut typed = true;
        for entry in entries {
            let Some((unit, members)) = self.value(file, &entry.value, scope) else {
                typed = false;
                continue;
            };
            // Each a member of its key.
            let members: Vec<Member> = members
                .into_iter()
                .map(|(_, unit, operand)| (Some(entry.name.clone()), unit, operand))
                .collect();
            match &mut found {
                None => found = Some((&entry.name, unit, members)),
                Some((first, first_unit, all)) => {
                    if !quantity::same_dimension(first_unit, &unit).unwrap_or(false) {
                        self.error(
                            file,
                            at(&entry.value.place),
                            format!(
                                "{label}'s figures are of one dimension, as one limit holds them: {first} is in {first_unit} and {} in {unit}",
                                entry.name
                            ),
                        );
                        typed = false;
                    }
                    all.extend(members);
                }
            }
        }
        let (_, unit, members) = found?;
        typed.then_some((unit, members))
    }

    /// The unit of an expectation's value of several figures, `each(...)`,
    /// `worst(...)`, `sum(...)`, `greatest(...)`, `least(...)`,
    /// `peak_to_peak(...)` or `greatest_to_least_ratio(...)` of `expression`,
    /// in `scope`, a test's, and
    /// whether each is a spread of samples: typed as an expectation's value
    /// is (`value`), with one path that reads across a collection, a map or
    /// a list, every element's figure, of a measure's result
    /// (`schema::Crossed`) or of the layout's coupling into a net
    /// (`coupling`), in its statistics too, each element's in turn, the
    /// path written whole, its slices and its fields after the crossing
    /// too, as the runner reads one path at each key; of a collection
    /// reduction (`sum`, `greatest`, `least`, `peak_to_peak`,
    /// `greatest_to_least_ratio`), of no
    /// statistic of Monte Carlo samples, which it doesn't reduce; else none,
    /// each error a diagnostic.
    fn crossed_value(
        &mut self,
        file: File,
        word: &str,
        expression: &Expression,
        scope: &Scope,
        one_reduction: bool,
    ) -> Option<Valued> {
        self.crossable.set(true);
        self.crossings.borrow_mut().clear();
        let valued = match self.estimated_value(file, expression, scope, false) {
            Some(valued) if valued.operand.estimated() && word == "sum" => {
                self.error(
                    file,
                    At::of(&expression.place),
                    "sum(...) adds quantities, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't add: hold each element's statistic to the limit apart, each(...)",
                );
                None
            }
            Some(valued) if valued.operand.estimated() && ORDERED_REDUCTIONS.contains(&word) => {
                self.error(
                    file,
                    At::of(&expression.place),
                    format!(
                        "{word}(...) reduces quantities across a collection, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't reduce: hold each element's statistic to the limit apart, each(...)"
                    ),
                );
                None
            }
            Some(valued) if one_reduction && valued.statistic.is_some() => {
                let (stat, stat_at) = valued.statistic.expect("checked above");
                self.error(
                    file,
                    stat_at.or_else(|| At::of(&expression.place)),
                    format!(
                        "a derived value holds at most one reduction, and {word}(...) holds {stat}(...)"
                    ),
                );
                None
            }
            // A sum or a peak-to-peak of values in dB, of levels or of a
            // compound unit with a logarithmic part, which compose by ratio
            // or take no arithmetic (`bounds::reduction_unit`).
            Some(valued) => match bounds::reduction_unit(word, &valued.unit) {
                Ok(()) => Some(valued),
                Err(why) => {
                    self.error(file, At::of(&expression.place), why.to_string());
                    None
                }
            },
            None => None,
        };
        self.crossable.set(false);
        let crossings = std::mem::take(&mut *self.crossings.borrow_mut());
        let mut paths: Vec<&String> = crossings.iter().collect();
        paths.sort();
        paths.dedup();
        let place = At::of(&expression.place);
        match paths.as_slice() {
            [] if valued.is_some() => {
                self.error(
                    file,
                    place,
                    if word == "sum" {
                        "sum(...) adds several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as sum(abs(layout().coupling[\"ibias\"])) or sum(curve.current_budget), each element's figure, or an expression of it".to_string()
                    } else if ORDERED_REDUCTIONS.contains(&word) {
                        format!(
                            "{word}(...) reduces several figures: a path across a map's or a list's elements, of a measure's result or of the layout's coupling into a net, as {word}(curve.current_budget) or {word}(cycles.cycles[1:].decision_time), each element's figure, or an expression of it"
                        )
                    } else {
                        format!(
                            "{word}(...) holds several figures: a path of a measure's result across a map's or a list's elements, as {word}(curve.linearity), {word}(curve.current_budget) or {word}(cycles.cycles[1:].decision_time), each element's figure{}",
                            if word == "each" {
                                ", or a dict of figures, as each({\"low\": low.dc_gain, \"high\": high.dc_gain})"
                            } else {
                                ""
                            }
                        )
                    },
                );
                None
            }
            [_, _, ..] => {
                self.error(
                    file,
                    place,
                    format!(
                        "{word}(...) reads one path across one collection, and this reads {}: each element's figure is named by its key, which two paths would each give",
                        listed(&paths)
                    ),
                );
                None
            }
            _ => valued,
        }
    }

    /// An expectation that holds its value's conditions true, `is_true(...)`,
    /// as the Python's `expect_true` does: its value a path of one of
    /// `measures`' results to a bool, or `worst(...)` of a path across a
    /// collection to a bool of each element; no guideline, and never
    /// `each(...)`, as the expectation core refuses it (several.rs,
    /// `functional`); else each error a diagnostic.
    fn condition(&mut self, file: File, expectation: &Expectation, test: &TestScope) {
        let measures = test.measures;
        const EXAMPLE: &str =
            "as is_true(worst(cycles.cycles.decided), label = \"correct_decisions\")";
        let label = &expectation.label;
        let place = at(&expectation.place);
        if expectation.each {
            self.error(
                file,
                place,
                format!("{label}: is_true holds every condition true, worst(...), as one measurement naming the first that is false, not each a measurement of its own: {EXAMPLE}"),
            );
            return;
        }
        if expectation.sum {
            self.error(
                file,
                place,
                format!("{label}: is_true holds every condition true, worst(...), not a sum of figures, sum(...): {EXAMPLE}"),
            );
            return;
        }
        if let Some(word) = ordered_reduction(expectation) {
            self.error(
                file,
                place,
                format!("{label}: is_true holds every condition true, worst(...), not a reduction of figures, {word}(...): {EXAMPLE}"),
            );
            return;
        }
        if expectation.holds.is_set() {
            self.error(
                file,
                place,
                format!(
                    "{label}: is_true holds conditions, not figures, and no guideline of the PDK's"
                ),
            );
        }
        let Some(value) = expectation.value.as_option() else {
            return;
        };
        let converted = match crate::expression::tree(value, true) {
            Ok(converted) => converted,
            Err(errors) => {
                for (at, message) in errors {
                    self.error(file, at, message);
                }
                return;
            }
        };
        let valued = at(&value.place);
        let Node::Name(path) = &converted.tree.node else {
            self.error(
                file,
                valued,
                format!("{label}: is_true holds a bool of a measure's result true, which a path reads, not an expression: {EXAMPLE}"),
            );
            return;
        };
        let [root, rest @ ..] = path.as_slice() else {
            return;
        };
        let Some(measure) = measures.get(root) else {
            if let Some(idx) = test.derived_names.iter().position(|n| *n == root.as_str()) {
                test.read_derived.borrow_mut().insert(idx);
                self.error(
                    file,
                    valued,
                    format!(
                        "{label}: is_true reads a bool of a measure's result, and {root} is a derived value, which holds a figure, not a bool"
                    ),
                );
            } else {
                self.error(
                    file,
                    valued,
                    format!(
                        "{label}: is_true reads a bool of a measure's result, and the test has no measure {root}: its measures are {}",
                        listed(&measures.keys().collect::<Vec<_>>())
                    ),
                );
            }
            return;
        };
        if let Some(population) = measure.population {
            self.error(
                file,
                valued,
                format!("{label}: {root} is a population of {}, and is_true reads one result's conditions", population.what()),
            );
            return;
        }
        let Some(instance) = measure.instance else {
            return;
        };
        let Some(typed) = &instance.measurement else {
            return;
        };
        let cross = if expectation.every {
            Across::Allowed
        } else {
            Across::Outside
        };
        match read_condition(&self.schema.pool, &typed.result, root, rest, cross) {
            Err(why) => self.error(file, valued, format!("{label}: {why}")),
            Ok(reading) if reading.crossed.is_none() && expectation.every => self.error(
                file,
                valued,
                format!("{label}: worst(...) holds several conditions, a path of a measure's result across a list's or a map's elements to a bool of each, {EXAMPLE}"),
            ),
            Ok(reading) => {
                if let Err(why) = self.bound(root, reading.keyed.as_ref(), instance, typed) {
                    self.error(file, valued, format!("{label}: {why}"));
                }
            }
        }
    }

    /// Checks a band about `target`, of `band`'s kind and its tolerance
    /// `by`, of `label`'s expectation, each at its
    /// place in `places`, the target's and the tolerance's, as the
    /// expectation core holds them (ledare/spec/bounds.rs): the band one that
    /// the target takes, where the target's kind is the run's, which of a
    /// level, `degC` and a compound unit with a logarithmic part every unit
    /// of its dimension shares, and of a linear unit only where it is exact;
    /// and the tolerance's unit one that the band takes about it, where both
    /// are exact, else its dimension, of the target's differences, as the run
    /// reads the tolerance in the target's unit. A unit that isn't exact can
    /// still give another kind through an expression's arithmetic where the
    /// spec writes it in two units: times `q("10 dB/%")`, an axis written
    /// `q("0.1 %")` and `q("0.001 1")` is in dB at the one and in dB/% at the
    /// other, which the checker types at each written unit, and which step
    /// 4's refusal of arithmetic on a slope removes
    /// (proposals/done/decibels_and_ratios.md). Planning holds such a band as the
    /// run gives it (`limit_units.rs`).
    fn band(
        &mut self,
        file: File,
        label: &str,
        target: &Bound,
        (band, by): (Band, Option<&Bound>),
        (at_target, at_by): (Option<At>, Option<At>),
    ) {
        if let Err(why) = bounds::band_target_unit(label, band, &target.unit) {
            self.error(file, at_target, why.to_string());
            return;
        }
        let Some(by) = by else {
            return;
        };
        let refusal = if target.exact && by.exact {
            bounds::band_tolerance_unit(label, band, &target.unit, &by.unit)
                .err()
                .map(|why| why.to_string())
        } else {
            // Where either isn't exact, the tolerance's dimension alone: a
            // difference of the target's, or of the target's own dimension,
            // which a difference of levels may give at the run, a number,
            // or of a factor any of these or one in dB.
            let unit = &by.unit;
            let target_unit = &target.unit;
            let differences =
                quantity::difference_unit(target_unit).unwrap_or_else(|_| target_unit.clone());
            // A temperature's differences are in K alone, never in `degC`.
            let temperature =
                matches!(bounds::target(target_unit), Ok(bounds::Target::Temperature));
            let difference = quantity::same_dimension(&differences, unit).unwrap_or(false)
                || (!temperature && quantity::same_dimension(target_unit, unit).unwrap_or(false));
            match band {
                Band::Absolute => (!difference).then(|| {
                    format!(
                        "{label}'s tolerance is a difference of its target's, in {differences}, and this is in {unit}"
                    )
                }),
                Band::Relative => bounds::band_tolerance_unit(label, band, target_unit, unit)
                    .err()
                    .map(|why| why.to_string()),
                Band::Factor => (!difference
                    && quantity::of_dimension(unit, "1").is_err()
                    && !quantity::same_dimension(unit, "dB").unwrap_or(false))
                .then(|| {
                    format!(
                        "{label}: a factor is a number of at least 1, factor = 1.1, or a tolerance in dB about a target in dB or a level, factor = q(\"0.05 dB\"), not a value in {unit}"
                    )
                }),
            }
        };
        if let Some(why) = refusal {
            self.error(file, at_by, why);
        }
    }

    /// A bound of an expectation's limit, `expression`, in `scope`, where it
    /// checks: a quantity, of no statistic of Monte Carlo samples, as
    /// Python's `expect` took one; and of each key's own, `each(...)`, a
    /// path of a measure's result across a collection, one, each element's
    /// figure typed, whose keys the runner holds to the value's; else none,
    /// each error a diagnostic.
    fn limit(&mut self, file: File, expression: &Expression, scope: &Scope) -> Option<Bound> {
        if expression.each {
            self.crossable.set(true);
            self.crossings.borrow_mut().clear();
        }
        let typed = self.checked(file, expression, scope);
        if expression.each {
            self.crossable.set(false);
            let crossings = std::mem::take(&mut *self.crossings.borrow_mut());
            let mut paths: Vec<&String> = crossings.iter().collect();
            paths.sort();
            paths.dedup();
            let place = at(&expression.place);
            match paths.as_slice() {
                [_] => {}
                [] => {
                    if typed.is_some() {
                        self.error(file, place, crate::names::EACH_LIMIT);
                    }
                    return None;
                }
                _ => {
                    self.error(
                        file,
                        place,
                        format!(
                            "a limit of each key's own reads one path across one collection, and this reads {}: each key's bound is named by its key, which two paths would each give",
                            listed(&paths)
                        ),
                    );
                    return None;
                }
            }
        }
        let typed = typed?;
        if typed.operand.estimated() {
            // At the first statistic that it reads.
            let at = typed.statistic_places.values().next().copied().flatten();
            self.error(
                file,
                at,
                "a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value",
            );
            return None;
        }
        Some(Bound {
            unit: typed.unit,
            exact: typed.fixed,
        })
    }

    /// `expression` checked in `scope`, of `dimension`, as `what` is.
    fn of_dimension(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
        dimension: &str,
        what: &str,
    ) -> Option<String> {
        let unit = self.expression(file, expression, scope)?;
        if !converts(&unit, dimension) {
            self.error(
                file,
                at(&expression.place),
                no_dimension(what, dimension, &unit),
            );
            return None;
        }
        Some(unit)
    }

    /// `expression`, the value of `name`, a type's repeated quantity or
    /// number parameter, `list` as a refusal names it and of `dimension`, a
    /// number's `1`, where it is one expression: a list of the block's
    /// parameters or requirements read whole, its path's alone, as
    /// `plates = r().plates`, whose elements are of `dimension`, quantities,
    /// exact lengths where it is of length, or numbers where it is `1`
    /// (`read_list`); `example` a list of expressions that it takes, and
    /// `whole` a list of the block's, `r().plates` or `r().codes`.
    #[allow(clippy::too_many_arguments)]
    fn whole_list(
        &mut self,
        file: File,
        expression: &Expression,
        name: &str,
        dimension: &str,
        list: &str,
        example: &str,
        whole: &str,
    ) {
        let converted = match expression::tree(expression, false) {
            Ok(converted) => converted,
            Err(errors) => {
                for (at, message) in errors {
                    self.error(file, at, message);
                }
                return;
            }
        };
        let place = expression::at(expression, &converted.tree.at);
        let message = match &converted.tree.node {
            Node::Name(path) => match path.as_slice() {
                [root, rest @ ..] if root == PARAMETERS && !rest.is_empty() => {
                    Some(&self.schema.parameters)
                }
                [root, rest @ ..] if root == REQUIREMENTS && !rest.is_empty() => {
                    Some(&self.schema.requirements)
                }
                _ => None,
            }
            .map(|message| (message.clone(), path.clone())),
            _ => None,
        };
        let Some((message, path)) = message else {
            self.error(
                file,
                place,
                format!(
                    "{name} is {list}: write it as a list of expressions, as {name} = {example}, or as a list of the block's whole, its path alone, as {name} = {whole}"
                ),
            );
            return;
        };
        let named = expression::shown(&path);
        let fits = |unit: &str| converts(unit, dimension);
        match read_list(&self.schema.pool, &message, &path[0], &path[1..]) {
            Err(why) => self.error(file, place, why),
            // One figure: as a list of one, where that would be of the
            // list's dimension.
            Ok((unit, false)) if fits(&unit) => self.error(
                file,
                place,
                format!(
                    "{named} is one figure, no list: a list parameter takes it as a list of one expression, [{named}]"
                ),
            ),
            Ok((unit, false)) => {
                self.error(
                    file,
                    place,
                    format!(
                        "{named} is one figure, in {unit}, no list: {name} is {list}, a list of the block's whole, as {whole}, or a list of expressions, as {example}"
                    ),
                );
            }
            Ok((unit, true)) if !fits(&unit) => {
                self.error(
                    file,
                    place,
                    format!("{name} is {list}, and {named} is of {unit}"),
                );
            }
            Ok(_) => {}
        }
    }

    /// The index of the formula named `root` of `file` that `scope` reads,
    /// where it reads one: where no name of its own, a fixture's parameter,
    /// a measure or a derived value, is so named, which the structure refuses
    /// besides.
    fn formula_index(&self, file: File, root: &str, scope: &Scope) -> Option<usize> {
        let local = match scope {
            Scope::Fixture(parameters) => parameters.iter().any(|(name, _)| name == root),
            Scope::Test(test) => {
                test.measures.contains_key(root) || test.derived_names.contains(&root)
            }
            Scope::Bench | Scope::Formula(_) => false,
        };
        if local {
            return None;
        }
        self.formulas.get(&file)?.formulas.index(root)
    }

    /// What the formula of `file` named `root`, with `rest` of its path,
    /// reads in `scope`, where it is one: its value, of its kind, read whole,
    /// of a formula above where `scope` is one's, and of `process()` in a
    /// spec's expectations and formulas alone.
    fn formula(
        &self,
        file: File,
        root: &str,
        rest: &[String],
        scope: &Scope,
    ) -> Option<Result<Named, Unresolved>> {
        let index = self.formula_index(file, root, scope)?;
        if let Scope::Formula(at) = scope
            && index >= *at
        {
            // `Formulas::new` refused it, at its place.
            return Some(Err(None));
        }
        Some(match self.formulas[&file].kinds.get(index)? {
            Kind::Conditions => Err(Some(format!(
                "{root} is a formula of conditions, which an expression doesn't read: a test's conditions read it, as conditions = {root}"
            ))),
            Kind::Unknown => Err(None),
            Kind::Axes => Err(Some(crate::names::axes_read(root))),
            Kind::Keyed { .. } if !rest.is_empty() => Err(Some(format!(
                "{root} is a dict by key, which has no fields: {}",
                crate::names::keyed_read(root)
            ))),
            Kind::Keyed { .. } if !self.crossable.get() => {
                Err(Some(crate::names::keyed_read(root)))
            }
            Kind::Keyed {
                unit,
                process,
                axes,
                tables,
            } => Ok(Named {
                unit: unit.clone(),
                operand: Operand::Quantity,
                difference: false,
                axis: Axis::Off,
                process: *process,
                constant: None,
                axes: axes.clone(),
                via: Some(root.to_string()),
                fixed: false,
                tables: tables.clone(),
            }),
            Kind::Value { .. } if !rest.is_empty() => Err(Some(format!(
                "{root} is a formula, which has no fields: read it whole, as {root}"
            ))),
            Kind::Value {
                process: Some(word),
                ..
            } if !matches!(scope, Scope::Test(_) | Scope::Formula(_)) => Err(Some(format!(
                "{root} reads {word}, which a spec's expectations alone read: a bench measures what is simulated"
            ))),
            Kind::Value {
                unit,
                number,
                process,
                constant,
                axes,
                fixed,
                tables,
            } => Ok(Named {
                unit: unit.clone(),
                operand: number_or_quantity(*number),
                difference: false,
                axis: Axis::Off,
                process: *process,
                constant: constant.clone(),
                axes: axes.clone(),
                via: Some(root.to_string()),
                fixed: *fixed,
                tables: tables.clone(),
            }),
        })
    }

    /// What `condition()[name]`, with `rest` of its path, reads: the axis of
    /// the block's own that the spec sweeps by that name, in the unit that
    /// its first sweep states, a quantity, as conditions.py's
    /// `condition[name]` gives one; else why not, saying what the spec
    /// sweeps, or what reads the condition's own.
    fn swept(&self, name: &str, rest: &[String]) -> Result<Named, Unresolved> {
        let read = format!("{CONDITION}[{q_name}]", q_name = crate::print::quote(name));
        if !rest.is_empty() {
            return Err(Some(format!(
                "{read} is a quantity, an axis's value, which has no fields"
            )));
        }
        match self.axes.get(name) {
            Some(Swept::Typed(units)) => {
                let unit = self.choice.units.get(name).unwrap_or(&units[0].0);
                return Ok(Named {
                    axes: vec![AxisUse {
                        axis: name.to_string(),
                        guards: Vec::new(),
                    }],
                    ..Named::figure(unit.clone(), false)
                });
            }
            Some(Swept::Faulty) => return Err(None),
            None => {}
        }
        if let Some(cols) = self.points_axes.get(name) {
            return Err(Some(format!(
                "{read} reads the points axis {name}, not one of its columns: read one of its columns, {}",
                listed(cols)
            )));
        }
        if crate::names::CONDITION_OWN.contains(&name) {
            return Err(Some(format!(
                "{read} reads an axis of the block's own, and {name} is the condition's: an expression reads its fields as {CONDITION}.vdd"
            )));
        }
        let sweep = format!(
            "sweep({q_name}, q(\"5 uA\"), q(\"20 uA\"))",
            q_name = crate::print::quote(name)
        );
        Err(Some(if self.axes.is_empty() {
            format!(
                "{read} reads an axis of the block's own, which no test of the spec sweeps: sweep it in the conditions of the tests that read it, as {sweep}"
            )
        } else {
            format!(
                "{read} reads an axis of the block's own, which no test of the spec sweeps: they sweep {}; sweep it in the conditions of the tests that read it, as {sweep}",
                listed(&self.axes.keys().collect::<Vec<_>>())
            )
        }))
    }

    /// The reads of axes of the block's own since the last take.
    fn take_reads(&mut self) -> Vec<AxisRead> {
        std::mem::take(&mut self.reads)
    }

    /// `named`'s reads of axes of the block's own, read at `at` of `file`,
    /// kept for the entry that holds them.
    fn read_axes(&mut self, file: File, at: Option<At>, named: &Named) {
        for used in &named.axes {
            self.reads.push(AxisRead {
                axis: used.axis.clone(),
                file,
                at,
                via: named.via.clone(),
                keys: None,
                guards: used.guards.clone(),
            });
        }
        for table in &named.tables {
            self.reads.push(AxisRead {
                axis: table.axis.clone(),
                file,
                at,
                via: Some(table.table.clone()),
                keys: Some(table.keys.clone()),
                guards: table.guards.clone(),
            });
        }
    }

    /// The unit of the figure that `path` names in `scope`, of `file`, and
    /// whether it is a number.
    fn resolve(&self, file: File, path: &[String], scope: &Scope) -> Result<Named, Unresolved> {
        let dotted = path.join(".");
        let test = matches!(scope, Scope::Test(_));
        let formula = matches!(scope, Scope::Formula(_));
        // A spec's formula reads the gradients that a spec's expectations
        // read, never its layout, which an expectation reads in place; a
        // look's formula, column or window none of what a spec's
        // expectations alone read, which a look's tables read no block of
        // (proposals/done/looks.md, step 13).
        let spec_formula = formula && file == File::Spec;
        let look_formula = formula && file == File::Look;
        if let Some((name, unit, _)) = FRAMEWORK.iter().find(|(name, _, spec_only)| {
            *name == dotted && (test || !spec_only || (spec_formula && !name.starts_with(LAYOUT)))
        }) {
            return Ok(Named {
                process: name.starts_with(PROCESS).then_some(PROCESS),
                ..Named::figure(unit.to_string(), NUMBERS.contains(&dotted.as_str()))
            });
        }
        let pool = &self.schema.pool;
        let [root, rest @ ..] = path else {
            return Err(Some("a name is empty".to_string()));
        };
        let read = |message: &str| {
            read_path(pool, message, root, rest, Across::Never)
                .map(|reading| Named::figure(reading.unit, reading.number))
                .map_err(Some)
        };
        match root.as_str() {
            CONDITION => {
                if let Some(name) = axis_of(path) {
                    return self.swept(name, &rest[1..]);
                }
                // The runner gives the condition's own figures in their
                // fields' dimensions, vdd in V and temperature in degC
                // (ledare/spec/runner/scope.rs).
                return read(&self.schema.condition).map(|named| Named {
                    fixed: true,
                    ..named
                });
            }
            PARAMETERS => return read(&self.schema.parameters),
            REQUIREMENTS => return read(&self.schema.requirements),
            SCHEMATIC => return self.schematic(rest),
            LAYOUT | PROCESS | PDK if look_formula => {
                return Err(Some(format!(
                    "a spec's expectations and formulas alone read {root}, of the block that its check reads, and a look's formulas, columns and windows read what was simulated: of the block's parameters, its requirements, the condition and its schematic"
                )));
            }
            PDK if test || spec_formula => {
                if pool.message_by_name(PDK_MESSAGE).is_none() {
                    return Err(Some(format!(
                        "{PDK} reads the PDK's descriptor, {PDK_MESSAGE}, which the block's descriptors lack: add //ledare/pdk:pdk_proto to its descriptor set"
                    )));
                }
                return read(PDK_MESSAGE).map(|named| Named {
                    process: Some(PDK),
                    ..named
                });
            }
            PDK => {
                return Err(Some(format!(
                    "a spec's expectations alone read {PDK}: a bench measures what is simulated"
                )));
            }
            LAYOUT if formula => {
                return Err(Some(format!(
                    "a formula reads no {LAYOUT}: an expectation reads it in place, so that what a test reads of the drawn layout, which only the check after layout reads, stands in the test"
                )));
            }
            LAYOUT if test && rest.first().map(String::as_str) == Some(COUPLING) => {
                return self.coupling(path);
            }
            LAYOUT | PROCESS if test || spec_formula => {
                let mut names: Vec<&str> = FRAMEWORK
                    .iter()
                    .filter(|(name, _, _)| name.starts_with(&format!("{root}.")))
                    .map(|(name, _, _)| *name)
                    .collect();
                if root == LAYOUT {
                    names.push("layout().coupling");
                }
                return Err(Some(format!(
                    "the framework gives no {dotted}: of {root} it gives {}",
                    listed(&names)
                )));
            }
            LAYOUT | PROCESS => {
                return Err(Some(format!(
                    "a spec's expectations alone read {root}: a bench measures what is simulated"
                )));
            }
            _ => {}
        }
        match scope {
            Scope::Fixture(parameters) => {
                if let Some((_, dimension)) = parameters.iter().find(|(name, _)| name == root) {
                    if !rest.is_empty() {
                        return Err(Some(format!("{root} is a quantity, which has no fields")));
                    }
                    return Ok(Named::figure(dimension.clone(), false));
                }
            }
            Scope::Bench | Scope::Formula(_) => {}
            Scope::Test(test) => {
                if let Some(measure) = test.measures.get(root) {
                    return self.measured(root, rest, measure);
                }
                if let Some(index) = test
                    .derived_names
                    .iter()
                    .position(|name| *name == root.as_str())
                {
                    test.read_derived.borrow_mut().insert(index);
                    if let Some(current) = test.at {
                        if index == current {
                            return Err(Some(format!(
                                "{root} reads itself: a derived value reads the derived values bound above it"
                            )));
                        }
                        if index > current {
                            let this = test.derived_names[current];
                            return Err(Some(format!(
                                "{root} is bound below {this}: a derived value reads the derived values bound above it"
                            )));
                        }
                    }
                    return match test.derived.get(index) {
                        Some(DerivedKind::Typed(_)) if !rest.is_empty() => Err(Some(format!(
                            "{root} is a derived value, which has no fields: read it whole, as {root}"
                        ))),
                        // A value of each sample is read through a
                        // statistic alone, as its population is.
                        Some(DerivedKind::Typed(DerivedFacts {
                            samples: Some(population),
                            ..
                        })) if !self.in_statistic.get() => Err(Some(format!(
                            "{root} is a value of each Monte Carlo sample of {population}, which an expression reads through a statistic, as sigma({root}) or mean({root})"
                        ))),
                        Some(DerivedKind::Typed(facts)) => Ok(Named {
                            unit: facts.unit.clone(),
                            operand: facts.operand,
                            difference: facts.difference,
                            axis: facts.axis,
                            process: None,
                            constant: None,
                            axes: Vec::new(),
                            via: Some(root.to_string()),
                            fixed: facts.fixed,
                            tables: Vec::new(),
                        }),
                        Some(DerivedKind::Unknown) | None => Err(None),
                    };
                }
            }
        }
        if let Some(found) = self.formula(file, root, rest, scope) {
            return found;
        }
        // A name of an earlier version of the format, unbound here: what
        // the words read now.
        if let Some((_, word)) = RENAMED.iter().find(|(old, _)| old == root) {
            let written = match rest {
                [] => expression::example(word),
                _ => format!("{word}.{}", expression::shown(rest)),
            };
            return Err(Some(format!(
                "nothing is named {root} here: write {written}, the word with its brackets"
            )));
        }
        if root == "pi" {
            return Err(Some(
                "nothing is named pi here: write pi(), the constant, a word with its brackets"
                    .to_string(),
            ));
        }
        let mut words = vec![PARAMETERS, REQUIREMENTS, CONDITION, SCHEMATIC];
        // The formulas of values that `scope` reads: those above a
        // formula, or every one of the file.
        let values: Vec<&str> = self.formulas.get(&file).map_or(Vec::new(), |facts| {
            let above = match scope {
                Scope::Formula(at) => *at,
                _ => facts.kinds.len(),
            };
            facts.formulas.names()[..above.min(facts.kinds.len())]
                .iter()
                .zip(&facts.kinds)
                .filter(|(_, kind)| matches!(kind, Kind::Value { .. }))
                .map(|(name, _)| *name)
                .collect()
        });
        let local: Vec<&str> = match scope {
            Scope::Fixture(parameters) => {
                parameters.iter().map(|(name, _)| name.as_str()).collect()
            }
            Scope::Bench => Vec::new(),
            Scope::Test(test) => {
                words.extend([LAYOUT, PROCESS, PDK]);
                test.measures.keys().map(String::as_str).collect()
            }
            Scope::Formula(_) => {
                if spec_formula {
                    words.extend([PROCESS, PDK]);
                }
                Vec::new()
            }
        };
        let derived_visible: Vec<&str> = match scope {
            Scope::Test(test) => {
                let above = test.at.unwrap_or(test.derived_names.len());
                test.derived_names[..above.min(test.derived.len())].to_vec()
            }
            _ => Vec::new(),
        };
        let what = match scope {
            Scope::Fixture(_) => "the fixture's parameters",
            Scope::Bench | Scope::Formula(_) => "",
            Scope::Test(_) => "the test's measures",
        };
        let mut message = format!(
            "nothing is named {root} here: an expression reads the fields of {}, as {}",
            listed(&words),
            expression::example(PARAMETERS)
        );
        if !local.is_empty() {
            message.push_str(&format!(", and the names of {what}, {}", listed(&local)));
        }
        if !derived_visible.is_empty() {
            let whose = if matches!(scope, Scope::Test(test) if test.at.is_some()) {
                "the derived values bound above it"
            } else {
                "the test's derived values"
            };
            message.push_str(&format!(", and {whose}, {}", listed(&derived_visible)));
        }
        if !values.is_empty() {
            let whose = if formula {
                "the formulas bound above it"
            } else {
                "the file's formulas"
            };
            message.push_str(&format!(", and {whose}, {}", listed(&values)));
        }
        Err(Some(message))
    }

    /// What `rest` reads of the block's source schematic, `schematic()`, in
    /// any expression, a bench's or a spec's, a hook's too: a MOSFET's
    /// multiplier, a number, by the MOSFET's name, which the schema's
    /// MOSFETs hold where it gives them (`Schema::with_mosfets`); else why
    /// not, saying what it reads.
    fn schematic(&self, rest: &[String]) -> Result<Named, Unresolved> {
        let example = expression::example(SCHEMATIC);
        let [field, key, attribute] = rest else {
            return Err(Some(format!(
                "{SCHEMATIC} reads the MOSFETs of the block's source schematic by their names, each its multiplier, a whole number, as {example}"
            )));
        };
        if field != "mosfets" {
            return Err(Some(format!(
                "{SCHEMATIC} reads the MOSFETs of the block's source schematic, {SCHEMATIC}.mosfets, not its {field}, as {example}"
            )));
        }
        let Some(name) = expression::key_of(key) else {
            return Err(Some(format!(
                "{SCHEMATIC}.mosfets is a map of the schematic's MOSFETs by their names, read by a name, a string, as {SCHEMATIC}.mosfets[\"M0\"]"
            )));
        };
        if let Some(mosfets) = &self.schema.mosfets
            && !mosfets.contains(name)
        {
            return Err(Some(if mosfets.is_empty() {
                format!("the block's schematic has no MOSFET {name}: it has none")
            } else {
                format!(
                    "the block's schematic has no MOSFET {name}: its MOSFETs are {}",
                    listed(&mosfets.iter().collect::<Vec<_>>())
                )
            }));
        }
        if attribute != "multiplier" {
            return Err(Some(format!(
                "of a MOSFET of the block's schematic, {SCHEMATIC} reads its multiplier, a whole number, as {SCHEMATIC}.mosfets[{q_name}].multiplier, not its {attribute}",
                q_name = crate::print::quote(name)
            )));
        }
        Ok(Named::figure("1".to_string(), true))
    }

    /// What `path` reads of the layout's coupling, `layout().coupling`, in a
    /// spec's expectation: the capacitance in F that the extracted block's
    /// wiring couples into a sensitive net of its source schematic, by the
    /// net, a map of it by aggressor, which `each(...)`, `worst(...)` and
    /// `sum(...)` read across, an expression of it too, or one aggressor's;
    /// else why not, saying what it reads. The runner holds the nets to the
    /// block's, which its schematic declares.
    fn coupling(&self, path: &[String]) -> Result<Named, Unresolved> {
        const READS: &str = "layout().coupling is a map by the sensitive nets of the block's schematic, each a map by aggressor of the capacitance that the extracted block's wiring couples into the net, in F: read a net's across its aggressors, sum(abs(layout().coupling[\"ibias\"])), or one aggressor's, layout().coupling[\"ibias\"][\"outa\"]";
        let net = |part: &String| expression::key_of(part).map(str::to_string);
        match &path[1..] {
            [_, victim] => {
                let Some(victim) = net(victim) else {
                    return Err(Some(READS.to_string()));
                };
                if !self.crossable.get() {
                    return Err(Some(format!(
                        "layout().coupling[{q_victim}] is a map by aggressor, read across in an expectation's value, sum(abs(layout().coupling[{q_victim}])), each(...) or worst(...), or one aggressor's, layout().coupling[{q_victim}][\"outa\"]",
                        q_victim = crate::print::quote(&victim)
                    )));
                }
                self.crossings
                    .borrow_mut()
                    .push(crate::expression::shown(path));
                Ok(Named::figure("F".to_string(), false))
            }
            [_, victim, aggressor] if net(victim).is_some() && net(aggressor).is_some() => {
                Ok(Named::figure("F".to_string(), false))
            }
            _ => Err(Some(READS.to_string())),
        }
    }

    /// The unit of `rest` of the result of `name`, a test's measure, and
    /// whether it is a number.
    fn measured(
        &self,
        name: &str,
        rest: &[String],
        measure: &MeasureFacts,
    ) -> Result<Named, Unresolved> {
        // A reduction over conditions' argument reads each sample's figure,
        // the population's, as one value (`reduced_over`).
        if measure.population == Some(Population::MonteCarlo)
            && let Some(sampled) = self.sampled.borrow_mut().as_mut()
        {
            if !sampled.iter().any(|found| found == name) {
                sampled.push(name.to_string());
            }
            return self.figure(name, rest, measure);
        }
        if let Some(population) = measure.population {
            let mut figure = vec![name.to_string()];
            figure.extend(rest.iter().cloned());
            if rest.is_empty() {
                figure.push("offset".to_string());
            }
            return Err(Some(format!(
                "{name} is a population of {}: an expression reads a statistic of its figures, as {}({})",
                population.what(),
                if population == Population::MonteCarlo {
                    "sigma"
                } else {
                    "threshold_sensitivity"
                },
                expression::shown(&figure),
            )));
        }
        self.figure(name, rest, measure)
    }

    /// The unit of the figure `rest` of `name`'s result, and whether it is
    /// a number.
    fn figure(
        &self,
        name: &str,
        rest: &[String],
        measure: &MeasureFacts,
    ) -> Result<Named, Unresolved> {
        let Some(instance) = measure.instance else {
            return Err(None);
        };
        let Some(measurement) = &instance.measurement else {
            return Err(None);
        };
        let reading = read_path(
            &self.schema.pool,
            &measurement.result,
            name,
            rest,
            if self.crossable.get() {
                Across::Allowed
            } else {
                Across::Outside
            },
        )
        .map_err(Some)?;
        // The whole path, as the runner compares crossings: its slices and
        // its fields after the crossing too, so that two paths across one
        // collection, errors[1:] and errors[:1], are two.
        if reading.crossed.is_some() {
            let whole: Vec<String> = std::iter::once(name.to_string())
                .chain(rest.iter().cloned())
                .collect();
            self.crossings
                .borrow_mut()
                .push(crate::expression::shown(&whole));
        }
        self.bound(name, reading.keyed.as_ref(), instance, measurement)
            .map_err(Some)?;
        // A measurement type returns each quantity field in the exact unit its
        // `(ledare.dimension)` states (enforced by `program.py`'s `_checked`
        // and by the runner's extraction boundary in `figures.rs`), and a
        // number in `1`. An exact length (`ledare.Length`) is typed here in
        // `m` while the runner gives it in `nm` (`scope.rs`), so it stays
        // unfixed.
        Ok(Named {
            fixed: !reading.length,
            ..Named::figure(reading.unit, reading.number)
        })
    }

    /// Whether `keyed`, the map of `name`'s result and the key that a path
    /// reads of it, is one that the instance binds: a map of the result
    /// keyed by a repeated role of the same name holds what the instance
    /// binds that role to; a singular role keys nothing. Else why not.
    fn bound(
        &self,
        name: &str,
        keyed: Option<&(String, String)>,
        instance: &InstanceFacts,
        measurement: &Typed,
    ) -> Result<(), String> {
        let Some((field, key)) = keyed else {
            return Ok(());
        };
        // The repeated role of that name, if the type has one.
        let role = self
            .schema
            .pool
            .message_by_name(&measurement.parameters)
            .and_then(|parameters| parameters.field_by_name(field))
            .and_then(|found| match field_type(&self.schema.pool, found) {
                FieldType::Role {
                    role,
                    repeated: true,
                } => Some(role),
                _ => None,
            });
        match (role, instance.bindings.get(field)) {
            (Some(role), Some(bound)) if bound.is_empty() => Err(format!(
                "{name}.{field} has no {q_key}: its instance reads no {field}; bind them in the bench, {field} = [{}]",
                role.kinds()[0].written(key),
                q_key = crate::print::quote(key)
            )),
            (Some(_), Some(bound)) if !bound.contains(key) => Err(format!(
                "{name}.{field} has no {q_key}: its instance reads {field} of {}",
                listed(bound),
                q_key = crate::print::quote(key)
            )),
            _ => Ok(()),
        }
    }

    /// What a statistic is, of what it reads of each sample or case of a
    /// population, its argument: a figure of the population, or an
    /// expression of its figures, of one population of the statistic's
    /// kind, and of the names that the test's expressions read but its
    /// measures, a quantity, as spec.py's statistics take quantities. A
    /// statistic of Monte Carlo samples is what the one definition of a
    /// statistic's arithmetic says, its kind, its unit and whether it is a
    /// difference (`arithmetic::of_samples`), of its samples in the unit
    /// that it reads them in (`arithmetic::samples_unit`), exact where that
    /// unit is made of what the checker knows the run's units of; a
    /// sensitivity to a gradient a quantity. Else none, each error a
    /// diagnostic at its place in `expression`.
    fn statistic(
        &mut self,
        file: File,
        expression: &Expression,
        read: &Read,
        scope: &Scope,
    ) -> Option<Found> {
        let Scope::Test(test) = scope else {
            self.error(file, read.at, "only a spec's expectations read a statistic");
            return None;
        };
        let measures = test.measures;
        let statistic = read.statistic;
        let mut units = BTreeMap::new();
        let mut numbers = BTreeSet::new();
        let mut named_fixed: BTreeMap<Vec<String>, bool> = BTreeMap::new();
        let mut population: Option<&str> = None;
        let mut resolved = true;
        for (path, location) in expression::names(&read.argument) {
            let at = expression::at(expression, location);
            let [root, rest @ ..] = path else {
                return None;
            };
            // A derived value of each sample of a population of Monte
            // Carlo samples, whose samples the run pairs by their numbers
            // across its group's conditions (proposals/done/spec_reductions.md,
            // step 6): of that population, as its figures are.
            let sampled = test
                .derived_names
                .iter()
                .position(|name| *name == root.as_str())
                .and_then(|index| match test.derived.get(index) {
                    Some(DerivedKind::Typed(DerivedFacts {
                        samples: Some(of), ..
                    })) => {
                        // Read, where it is refused too.
                        test.read_derived.borrow_mut().insert(index);
                        Some(of.as_str())
                    }
                    _ => None,
                });
            let named = match (measures.get(root), sampled) {
                (Some(measure), _) if measure.population != Some(statistic.population) => {
                    let is = match measure.population {
                        Some(population) => format!("a population of {}", population.what()),
                        None => "a measurement of one".to_string(),
                    };
                    Err(Some(format!(
                        "{} reads a population of {}, and {root} is {is}: measure {}",
                        statistic.name,
                        statistic.population.what(),
                        statistic.population.declared(measure.name)
                    )))
                }
                (Some(measure), _) => match population {
                    Some(other) if other != root => Err(Some(format!(
                        "{} reads the figures of one population, each sample's or case's, and {other} and {root} are two",
                        statistic.name
                    ))),
                    _ => {
                        population = Some(root.as_str());
                        self.figure(root, rest, measure)
                    }
                },
                (None, Some(of)) if statistic.population != Population::MonteCarlo => {
                    Err(Some(format!(
                        "{} reads a population of {}, and {root} is a value of each Monte Carlo sample of {of}",
                        statistic.name,
                        statistic.population.what(),
                    )))
                }
                (None, Some(of)) => match population {
                    Some(other) if other != of => Err(Some(format!(
                        "{} reads the figures of one population, each sample's or case's, and {other} and {of}, of which {root} is, are two",
                        statistic.name
                    ))),
                    _ => {
                        population = Some(of);
                        self.in_statistic.set(true);
                        let named = self.resolve(file, path, scope);
                        self.in_statistic.set(false);
                        named
                    }
                },
                (None, None) => self.resolve(file, path, scope).and_then(|named| {
                    if named.operand.estimated() {
                        Err(Some(format!(
                            "nothing reduces an estimate: {root} is a statistic of Monte Carlo samples"
                        )))
                    } else {
                        Ok(named)
                    }
                }),
            };
            match named {
                Ok(named) => {
                    self.read_axes(file, at, &named);
                    named_fixed.insert(
                        path.to_vec(),
                        named.fixed || named.number() || named.constant.is_some(),
                    );
                    if named.number() {
                        numbers.insert(path.to_vec());
                    }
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
            return None;
        }
        if population.is_none() {
            self.error(
                file,
                read.at,
                format!(
                    "{} reads a figure of a population of {}, of a measure of the test, of {}, as {}(offsets.offset)",
                    statistic.name,
                    statistic.population.what(),
                    listed(&measures.keys().collect::<Vec<_>>()),
                    statistic.name
                ),
            );
            return None;
        }
        let checked = match check_units(&read.argument, &units) {
            Ok(checked) => checked,
            Err(errors) => {
                for error in errors {
                    self.error(file, expression::at(expression, &error.at), error.message);
                }
                return None;
            }
        };
        if number(&read.argument, &numbers) {
            self.error(
                file,
                read.at,
                format!(
                    "{} reads quantities, and what {} reads of each sample or case is a number: a statistic's samples are quantities, each in the unit that it is in",
                    statistic.name, read.marker
                ),
            );
            return None;
        }
        let unit = checked.unit().to_string();
        // Samples in dB, levels or a compound unit with a logarithmic part,
        // which no statistic or sensitivity takes: the kind is the typing's,
        // whatever unit a file states, so this is refused before a run,
        // which the run and the core refuse alike (`bounds::statistic_unit`).
        if let Err(why) = bounds::statistic_unit(statistic.name, &unit) {
            self.error(file, read.at, why.to_string());
            return None;
        }
        // The unit that the statistic reads its samples in, as the one
        // definition of a statistic's arithmetic says for the checker and
        // the core alike (`arithmetic::samples_unit`), of the one unit that
        // the samples are typed in; refused where that unit is the run's,
        // as of samples in `g^34`, which have no normative unit, in the
        // core's words, and else left to the run, which reads their own
        // units, and typed in the samples' unit here.
        let argument_exact = expression_exact(&read.argument, &named_fixed);
        let samples = match arithmetic::samples_unit(statistic.name, &[unit.as_str()]) {
            Ok(samples) => Some(samples),
            Err(unitless) if argument_exact => {
                self.error(file, read.at, unitless.to_string());
                return None;
            }
            Err(_) => None,
        };
        // A statistic of Monte Carlo samples is what the core makes of them:
        // a mean in the unit that it reads them in, their normative unit, a
        // standard deviation a spread in the unit of its differences, `K` of
        // temperatures in `degC`, so that `to(sigma(t), "mK")` converts and
        // `to(sigma(t), "degC")` is refused, as the run does, and a
        // geometric sigma a factor, in `1` of linear samples and in dB of
        // samples in dB or of levels.
        if statistic.population == Population::MonteCarlo {
            let (stated, samples_of) = match samples {
                Some(samples) => (samples.unit, samples.unit_of),
                None => (unit, arithmetic::UnitOf::Own),
            };
            return match arithmetic::of_samples(statistic.name, &stated) {
                Ok(gives) => Some(Found {
                    exact: gives
                        .unit_of
                        .exact(samples_of.exact(argument_exact, false), false),
                    typed: gives.typed,
                }),
                Err(error) => {
                    self.error(file, read.at, error.to_string());
                    None
                }
            };
        }
        let sensitivity = |unit: String| Found {
            typed: arithmetic::Typed {
                operand: Operand::Quantity,
                unit,
                difference: false,
                axis: Axis::Off,
            },
            exact: false,
        };
        match statistic.per {
            None => Some(sensitivity(unit)),
            Some(per) => match quantity::quotient(&unit, per) {
                Ok(unit) => Some(sensitivity(unit)),
                Err(error) => {
                    self.error(file, read.at, error.to_string());
                    None
                }
            },
        }
    }

    // -----------------------------------------------------------------------
    // Formulas.
    // -----------------------------------------------------------------------

    /// `formulas`, of `file`, each converted or expanded, and typed in their
    /// order, so that each reads those above it as they are typed: a value
    /// in its unit, a number where it is one, as the estimate's arithmetic
    /// tells (`estimates`); a product of conditions, each of its axes
    /// checked.
    fn formulas(&mut self, file: File, formulas: &[Formula]) {
        let (found, faults) = Formulas::new(formulas);
        for (at, message) in faults {
            self.error(file, at, message);
        }
        self.formulas.insert(
            file,
            FormulaFacts {
                formulas: found,
                kinds: Vec::new(),
            },
        );
        for (index, bound) in formulas.iter().enumerate() {
            let kind = match &bound.value {
                Some(formula::Value::Expression(expression)) => {
                    self.reads.clear();
                    let checked = self.checked(file, expression, &Scope::Formula(index));
                    // The axes of the block's own that it reads, itself or
                    // through the formulas above it, which those that read
                    // it read through it.
                    let reads = self.take_reads();
                    let tables = table_reads(&reads);
                    let axes = axis_uses(&reads);
                    match checked {
                        Some(typed) => Kind::Value {
                            axes,
                            tables,
                            fixed: typed.fixed,
                            number: typed.operand == Operand::Number,
                            unit: typed.unit,
                            process: typed.process,
                            // A constant's value, which an integer
                            // parameter that reads it is held to here, as
                            // the constant written in place is; none where
                            // it fails, which the runner refuses where a
                            // use reads it.
                            constant: typed
                                .constant
                                .then(|| {
                                    let checked = typed.checked.as_ref()?;
                                    evaluate(checked, &typed.constants).ok()
                                })
                                .flatten(),
                        },
                        None => Kind::Unknown,
                    }
                }
                Some(formula::Value::Conditions(product)) => {
                    for each in &product.axes {
                        self.axis(file, each);
                    }
                    Kind::Conditions
                }
                Some(formula::Value::Table(table)) => self.table(file, index, &bound.name, table),
                Some(formula::Value::Keyed(keyed)) => self.keyed(file, index, &bound.name, keyed),
                Some(formula::Value::Axes(_)) => Kind::Axes,
                None => Kind::Unknown,
            };
            if let Some(facts) = self.formulas.get_mut(&file) {
                facts.kinds.push(kind);
            }
        }
    }

    /// What the dict by key `name`, the formula of `index` of `file`, is to
    /// the uses that read it: each entry typed as a formula's value is, in
    /// the formulas above it, a quantity, not a number, as a collection's
    /// figure is weighed by one; its entries of one dimension and one kind,
    /// each two, as a table's cases are (`unlike`), so that a level, `dBV`,
    /// stands beside no linear `V`; its unit its first entry's, or, as
    /// `check` retypes its uses, the entry's that the choice names
    /// (`Choice`), of its entries' units, which it records, each with
    /// whether it depends on another choice (`KeyedUnits`), so that a use is
    /// typed at every entry's unit, as the runner reads each key's; with the
    /// axes and the tables that they read, as a value's.
    fn keyed(&mut self, file: File, index: usize, name: &str, keyed: &Keyed) -> Kind {
        let scope = Scope::Formula(index);
        // Each entry typed: its key and its unit; and whether its unit
        // depends on another choice.
        let mut found: Vec<(String, String)> = Vec::new();
        let mut dependent: Vec<bool> = Vec::new();
        let mut process = None;
        let mut reads = Vec::new();
        let mut typed = true;
        for entry in &keyed.entries {
            self.reads.clear();
            let checked = self.checked(file, &entry.value, &scope);
            let read = self.take_reads();
            let Some(checked) = checked else {
                typed = false;
                continue;
            };
            let place = at(&entry.value.place);
            let number = checked.operand == Operand::Number;
            if number {
                self.error(
                    file,
                    place,
                    format!(
                        "{name}'s {} is a number, and a dict by key holds quantities, each weighing a figure: write it as one, as q(\"0.5 1\")",
                        crate::print::quote(&entry.name)
                    ),
                );
                typed = false;
                continue;
            }
            process = process.or(checked.process);
            let unit = checked.unit.clone();
            // Against each entry before it, not the first alone; a fault of
            // its dimension before one of its kind, which says less.
            let mut faults: Vec<(bool, String)> = Vec::new();
            for (key, other) in &found {
                match unlike(other, &unit) {
                    Some(Unlike::Dimension) => faults.push((
                        true,
                        format!(
                            "{name}'s values are of one dimension, as each use reads one: its {q_key} is in {other} and its {q_entry} in {unit}", q_key = crate::print::quote(key),
                            q_entry = crate::print::quote(&entry.name)
                        ),
                    )),
                    Some(Unlike::Kind(a, b)) => faults.push((
                        false,
                        format!(
                            "{name}'s values are of one kind, as each use is typed in one unit: its {q_key} is in {other}, {a}, and its {q_entry} in {unit}, {b}, of one dimension, whose arithmetic differs: state every value in {other}, or every one in {unit}", q_key = crate::print::quote(key),
                            q_entry = crate::print::quote(&entry.name)
                        ),
                    )),
                    None => {}
                }
            }
            faults.sort_by_key(|(first, _)| !first);
            if let Some((_, message)) = faults.into_iter().next() {
                self.error(file, place, message);
                typed = false;
            }
            found.push((entry.name.clone(), unit));
            dependent.push(read.iter().any(|read| {
                read.keys.is_some()
                    || matches!(self.axes.get(&read.axis), Some(Swept::Typed(units)) if units.len() > 1)
            }));
            reads.extend(read);
        }
        let tables = table_reads(&reads);
        let axes = axis_uses(&reads);
        if !typed {
            return Kind::Unknown;
        }
        let chosen = self
            .choice
            .cases
            .get(&(file, name.to_string()))
            .copied()
            .unwrap_or(0);
        let Some((_, unit)) = found.get(chosen).cloned() else {
            return Kind::Unknown;
        };
        self.keyed.push(KeyedUnits {
            file,
            name: name.to_string(),
            at: at(&keyed.place),
            entries: found
                .into_iter()
                .zip(dependent)
                .map(|((key, unit), dependent)| (key, unit, dependent))
                .collect(),
        });
        Kind::Keyed {
            unit,
            process,
            axes,
            tables,
        }
    }

    /// What the table `name`, the formula of `index` of `file`, is to the
    /// uses that read it: its key an axis of the block's own swept in `1`,
    /// `condition()["output_case"]`, read alone; its cases' values all
    /// numbers or all quantities, and of one dimension and one kind, each
    /// two, as an axis's units are (`unlike`): `dB`, a level of a ratio that
    /// doesn't say which, of the dimension of no linear unit, `V/V` and `1`
    /// alike, nor of another level, is beside `dB` alone;
    /// its unit its first case's, or, as `check` retypes its uses, the
    /// case's that the choice names (`Choice`), of its cases' units, which
    /// it records, each with whether it depends on another choice
    /// (`TableUnits`), so that a use is typed at every case's unit; its
    /// read of the axis, by its keys, among which is each value that the
    /// axis takes at a test's conditions that reach it (`TableRead`); and what each
    /// case reads, in its case (`in_cases`), which a test reads where its
    /// conditions reach the case alone.
    fn table(&mut self, file: File, index: usize, name: &str, table: &Table) -> Kind {
        const KEY: &str = "a table's key is an axis of the block's own swept in 1, read alone, as condition()[\"output_case\"] of sweep(\"output_case\", q(\"0 1\"), q(\"1 1\"))";
        self.reads.clear();
        let scope = Scope::Formula(index);
        let axis = match expression::tree(&table.key, false) {
            Ok(converted) => match &converted.tree.node {
                Node::Name(path) if path.len() == 2 && axis_of(path).is_some() => {
                    let axis = axis_of(path).expect("an axis").to_string();
                    match self.swept(&axis, &[]) {
                        Ok(_) if !self.sweep_axes.contains(&axis) => {
                            let from = self
                                .points_columns
                                .get(&axis)
                                .map(|p| format!(" of points({}, ...)", crate::print::quote(p)))
                                .unwrap_or_default();
                            self.error(
                                file,
                                at(&table.key.place),
                                format!(
                                    "a table's key is an axis swept with sweep(...), and {axis} is a column{from}: a column of points doesn't choose a table of cases"
                                ),
                            );
                            None
                        }
                        Ok(named) if quantity::of_dimension(&named.unit, "1").is_ok() => Some(axis),
                        Ok(named) => {
                            self.error(
                                file,
                                at(&table.key.place),
                                format!("{KEY}, and {axis} is swept in {}", named.unit),
                            );
                            None
                        }
                        Err(why) => {
                            if let Some(why) = why {
                                self.error(file, at(&table.key.place), why);
                            }
                            None
                        }
                    }
                }
                _ => {
                    self.error(file, at(&table.key.place), KEY);
                    None
                }
            },
            Err(errors) => {
                for (place, message) in errors {
                    self.error(file, place, message);
                }
                None
            }
        };
        // Each case typed: its key, its unit, whether it is a number, and
        // whether it is fixed; and whether its unit depends on another choice.
        let mut found: Vec<(f64, String, bool, bool)> = Vec::new();
        let mut dependent: Vec<bool> = Vec::new();
        let mut reads = self.take_reads();
        // Each case's key and what it reads, which a use reads in its case.
        let mut in_case: Vec<(f64, Vec<AxisRead>)> = Vec::new();
        let mut process = None;
        let mut typed = axis.is_some();
        let what = |number: bool, unit: &str| {
            if number {
                "a number".to_string()
            } else {
                format!("a quantity in {unit}")
            }
        };
        for case in &table.cases {
            let Some(checked) = self.checked(file, &case.value, &scope) else {
                typed = false;
                continue;
            };
            let unit = checked.unit.clone();
            let case_fixed = checked.fixed;
            let number = checked.operand == Operand::Number;
            process = process.or(checked.process);
            // Against each case before it, not the first alone; a fault of
            // what the value is, then of its dimension, before one of its
            // kind, which says less.
            let mut faults: Vec<(bool, String)> = Vec::new();
            for (key, other, other_number, _) in &found {
                if *other_number != number {
                    faults.push((
                        true,
                        format!(
                            "{name}'s cases are all numbers or all quantities, as each use reads one: its case {key} is {} and its case {} {}",
                            what(*other_number, other),
                            case.key,
                            what(number, &unit)
                        ),
                    ));
                }
                match unlike(other, &unit) {
                    Some(Unlike::Dimension) => faults.push((
                        true,
                        format!(
                            "{name}'s cases are of one dimension, as each use reads one: its case {key} is in {other} and its case {} in {unit}",
                            case.key
                        ),
                    )),
                    Some(Unlike::Kind(a, b)) => faults.push((
                        false,
                        format!(
                            "{name}'s cases are of one kind, as each use is typed in one unit: its case {key} is in {other}, {a}, and its case {} in {unit}, {b}, of one dimension, whose arithmetic differs: state every case in {other}, or every one in {unit}",
                            case.key
                        ),
                    )),
                    None => {}
                }
            }
            faults.sort_by_key(|(first, _)| !first);
            if let Some((_, message)) = faults.into_iter().next() {
                self.error(file, at(&case.value.place), message);
                typed = false;
            }
            found.push((case.key, unit, number, case_fixed));
            let read = self.take_reads();
            dependent.push(read.iter().any(|read| {
                read.keys.is_some()
                    || matches!(self.axes.get(&read.axis), Some(Swept::Typed(units)) if units.len() > 1)
            }));
            in_case.push((case.key, read));
        }
        let (Some(axis), true) = (axis, typed) else {
            return Kind::Unknown;
        };
        reads.extend(in_cases(&axis, in_case));
        let mut tables = table_reads(&reads);
        let mut axes = axis_uses(&reads);
        let chosen = self
            .choice
            .cases
            .get(&(file, name.to_string()))
            .copied()
            .unwrap_or(0);
        let Some((_, unit, number, _)) = found.get(chosen).cloned() else {
            return Kind::Unknown;
        };
        let fixed = found
            .iter()
            .all(|(_, other, _, case_fixed)| *case_fixed && other == &unit);
        self.tables.push(TableUnits {
            file,
            name: name.to_string(),
            at: at(&table.place),
            axis: axis.clone(),
            cases: found
                .iter()
                .zip(&dependent)
                .map(|((key, unit, _, _), dependent)| (*key, unit.clone(), *dependent))
                .collect(),
        });
        axes.push(AxisUse {
            axis: axis.clone(),
            guards: Vec::new(),
        });
        tidy(&mut axes);
        tables.push(TableRead {
            axis,
            keys: table.cases.iter().map(|case| case.key).collect(),
            table: name.to_string(),
            guards: Vec::new(),
        });
        Kind::Value {
            unit,
            number,
            process,
            constant: None,
            axes,
            fixed,
            tables,
        }
    }

    /// That each of `formulas`, of `file`, is read somewhere, of `read`, the
    /// bare names that the file's expressions and products of conditions
    /// read, as Stick refuses a formula that nothing uses.
    fn unused(&mut self, file: File, formulas: &[Formula], read: &BTreeSet<String>) {
        for bound in formulas {
            if !read.contains(&bound.name) {
                self.error(
                    file,
                    at(&bound.place),
                    format!(
                        "the formula {} is read nowhere: read it, or remove it",
                        bound.name
                    ),
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // A bench.
    // -----------------------------------------------------------------------

    fn bench(&mut self, bench: &Bench) -> BenchFacts {
        let mut fixtures = BTreeMap::new();
        for fixture in &bench.fixtures {
            let facts = self.fixture(fixture);
            fixtures.entry(fixture.name.clone()).or_insert(facts);
        }
        let mut instances = BTreeMap::new();
        for instance in &bench.measurements {
            let facts = self.instance(instance, &fixtures);
            instances.entry(instance.name.clone()).or_insert(facts);
        }
        BenchFacts {
            fixtures,
            instances,
        }
    }

    fn fixture(&mut self, fixture: &Fixture) -> FixtureFacts {
        let file = File::Bench;
        let parameters: Vec<(String, String)> = fixture
            .parameters
            .iter()
            .map(|parameter| (parameter.name.clone(), parameter.dimension.clone()))
            .collect();
        let mut elements = BTreeMap::new();
        let mut duts = Vec::new();
        self.reads.clear();
        for element in &fixture.elements {
            let Some(kind) = kind(element) else {
                self.error(
                    file,
                    at(&element.place),
                    format!("element {} has no kind", element.name),
                );
                continue;
            };
            if kind == ElementKind::Dut {
                duts.push(element);
            }
            elements.entry(element.name.clone()).or_insert(kind);
            self.element(element, &parameters);
        }
        let axes = self.take_reads();
        self.connections(fixture, &elements);
        let dut_name = match duts.as_slice() {
            [only] => Some(only.name.clone()),
            [] => {
                self.error(
                    file,
                    at(&fixture.place),
                    format!(
                        "fixture {} places no block under test: draw it, and give it as \"DUT\": dut()",
                        fixture.name
                    ),
                );
                None
            }
            [_, extra @ ..] => {
                for element in extra {
                    self.error(
                        file,
                        at(&element.place),
                        "a fixture places the block under test once",
                    );
                }
                None
            }
        };
        let (nets, connection_nets) = match self.geometry(fixture) {
            Some((nets, connection_nets)) => (Some(nets), Some(connection_nets)),
            None => (None, None),
        };
        if let Some(nets) = &nets
            && !nets.contains(&fixture.ground.name)
        {
            let message = format!(
                "fixture {} has no net {}: ground is one of its nets, {}",
                fixture.name,
                fixture.ground.name,
                listed(&nets.iter().collect::<Vec<_>>())
            );
            self.error(file, at(&fixture.ground.place), message);
        }
        FixtureFacts {
            parameters,
            nets,
            connection_nets,
            dut_name,
            ground: fixture.ground.name.clone(),
            elements,
            axes,
        }
    }

    /// Holds the word of each connection that the wires and labels of
    /// `fixture` name to what its element is: the block under test and a
    /// driver have ports, and a device has terminals. An element that the
    /// fixture hasn't is refused where its geometry is resolved.
    fn connections(&mut self, fixture: &Fixture, elements: &BTreeMap<String, ElementKind>) {
        let of_wires = (fixture.wires.iter())
            .flat_map(|wire| &wire.steps)
            .filter_map(|step| match &step.kind {
                Some(crate::model::wire_step::Kind::Connection(connection)) => Some(&**connection),
                _ => None,
            });
        let of_labels = fixture.labels.iter().filter_map(|label| match &label.at {
            Some(crate::model::label::At::Connection(connection)) => Some(&**connection),
            _ => None,
        });
        for connection in of_wires.chain(of_labels) {
            let Some(kind) = elements.get(&connection.part) else {
                continue;
            };
            let name = circuit_references::connection(&connection.part, &connection.name);
            if let Some(why) =
                written_kind(connection).mistaken(&name, &connection.part, kind.is_block())
            {
                self.error(File::Bench, at(&connection.place), why);
            }
        }
    }

    fn element(&mut self, element: &Element, parameters: &[(String, String)]) {
        let scope = Scope::Fixture(parameters);
        let name = &element.name;
        let file = File::Bench;
        match &element.kind {
            Some(element::Kind::VoltageSource(source)) => {
                self.source(name, source, &scope, "V", "a voltage source");
            }
            Some(element::Kind::CurrentSource(source)) => {
                self.source(name, source, &scope, "A", "a current source");
            }
            Some(element::Kind::Resistor(passive)) => {
                self.of_dimension(
                    file,
                    &passive.value,
                    &scope,
                    "ohm",
                    &format!("{name}'s resistance"),
                );
            }
            Some(element::Kind::Capacitor(passive)) => {
                self.of_dimension(
                    file,
                    &passive.value,
                    &scope,
                    "F",
                    &format!("{name}'s capacitance"),
                );
            }
            Some(element::Kind::Inductor(passive)) => {
                self.of_dimension(
                    file,
                    &passive.value,
                    &scope,
                    "H",
                    &format!("{name}'s inductance"),
                );
            }
            // Each of its values written, as the reader holds them, and of
            // its dimension.
            Some(element::Kind::Switch(switch)) => {
                let missing: Vec<&str> = elements::switch_values(switch)
                    .into_iter()
                    .filter(|(_, written)| !written.is_set())
                    .map(|(value, _)| value.keyword)
                    .collect();
                if !missing.is_empty() {
                    let keywords: Vec<String> = SWITCH_VALUES
                        .iter()
                        .map(|value| format!("{} = ...", value.keyword))
                        .collect();
                    self.error(
                        file,
                        at(&element.place),
                        format!(
                            "{name} is a switch without its {}: a switch writes {}, none of which has a default",
                            listed(&missing),
                            listed(&keywords)
                        ),
                    );
                }
                for (value, written) in elements::switch_values(switch) {
                    if let Some(written) = written.as_option() {
                        self.of_dimension(
                            file,
                            written,
                            &scope,
                            value.dimension,
                            &format!("{name}'s {}, of a switch,", value.what),
                        );
                    }
                }
            }
            Some(element::Kind::Vcvs(controlled)) => {
                let (dimension, what) = elements::GAIN;
                self.of_dimension(
                    file,
                    &controlled.value,
                    &scope,
                    dimension,
                    &format!("{name}'s {what}, of a voltage-controlled voltage source,"),
                );
            }
            Some(element::Kind::Vccs(controlled)) => {
                let (dimension, what) = elements::TRANSCONDUCTANCE;
                self.of_dimension(
                    file,
                    &controlled.value,
                    &scope,
                    dimension,
                    &format!("{name}'s {what}, of a voltage-controlled current source,"),
                );
            }
            // Its copies of the block under test are chained by a logic
            // gate's ports, which the block's are to be, through its one
            // input or the one that the driver names, and as its
            // interface, each by its direction and role, where the schema
            // carries them (`chained_input`).
            Some(element::Kind::Driver(driver)) => {
                // A child is refused at its own place, its name.
                let place = driver
                    .child
                    .as_option()
                    .map_or(&element.place, |child| &child.place);
                let child = match driver_child(driver) {
                    Ok(child) => child,
                    Err(why) => {
                        self.error(file, at(place), format!("{name}'s {why}"));
                        return;
                    }
                };
                // The gate: the block under test, or its child, whose ports
                // the schema carries where its maker gives them; without
                // them the runner holds the child to the same, as it
                // builds the chain.
                let (gate, owner, ports, kinds) = if child.is_empty() {
                    (
                        "the block under test".to_string(),
                        "the block's".to_string(),
                        self.schema.ports.clone(),
                        self.schema.port_kinds.clone(),
                    )
                } else {
                    let Some(children) = &self.schema.children else {
                        return;
                    };
                    let Some(found) = children.get(child) else {
                        let names: Vec<&String> = children.keys().collect();
                        self.error(
                            file,
                            at(place),
                            format!(
                                "{name}'s gate is the block under test's child {child}, which it doesn't place: its children are {}",
                                listed(&names)
                            ),
                        );
                        return;
                    };
                    (
                        format!("the block under test's child {child}"),
                        format!("{child}'s"),
                        found.iter().map(|(port, _, _)| port.clone()).collect(),
                        found
                            .iter()
                            .map(|(port, direction, role)| {
                                (port.clone(), (direction.clone(), role.clone()))
                            })
                            .collect(),
                    )
                };
                if let Err(why) = chained_input(
                    name,
                    &gate,
                    &owner,
                    &ports,
                    &kinds,
                    driver.input.as_option().map(|input| input.name.as_str()),
                ) {
                    self.error(file, at(&element.place), why);
                }
            }
            Some(element::Kind::Dut(_)) | None => {}
        }
    }

    /// The values of `source`, the element `name`'s, of `dimension`, as
    /// `what` is: its DC value, its AC drive and its waveform in a
    /// transient.
    fn source(&mut self, name: &str, source: &Source, scope: &Scope, dimension: &str, what: &str) {
        let file = File::Bench;
        self.of_dimension(
            file,
            &source.dc,
            scope,
            dimension,
            &format!("{name}'s DC value, of {what},"),
        );
        if source.ac.is_set() {
            self.of_dimension(
                file,
                &source.ac,
                scope,
                dimension,
                &format!("{name}'s AC magnitude, of {what},"),
            );
        }
        if let Some(phase) = source.ac_phase.as_option() {
            self.of_dimension(file, phase, scope, "rad", &format!("{name}'s AC phase"));
            if !source.ac.is_set() {
                self.error(
                    file,
                    at(&phase.place),
                    format!(
                        "{name} has an AC phase and no AC magnitude: give ac = ..., the drive whose phase it is"
                    ),
                );
            }
        }
        match &source.transient {
            Some(source::Transient::Pulse(pulse)) => {
                let levels = transient::pulse_levels(pulse);
                for (level, which) in levels.into_iter().zip(["initial", "pulsed"]) {
                    self.of_dimension(
                        file,
                        level,
                        scope,
                        dimension,
                        &format!("{name}'s pulse's {which} level, of {what},"),
                    );
                }
                for (keyword, time) in transient::pulse_times(pulse) {
                    self.of_dimension(
                        file,
                        time,
                        scope,
                        "s",
                        &format!("{name}'s pulse's {keyword}, a time,"),
                    );
                }
            }
            Some(source::Transient::PiecewiseLinear(waveform)) => {
                for (k, (time, value)) in transient::piecewise_linear_points(waveform)
                    .into_iter()
                    .enumerate()
                {
                    self.of_dimension(
                        file,
                        time,
                        scope,
                        "s",
                        &format!("{name}'s piecewise linear waveform's time of point {k}, a time,"),
                    );
                    self.of_dimension(
                        file,
                        value,
                        scope,
                        dimension,
                        &format!(
                            "{name}'s piecewise linear waveform's value of point {k}, of {what},"
                        ),
                    );
                }
            }
            None => {}
        }
    }

    /// The nets of `fixture` and each of its connections' net, resolved through
    /// `schematic_geometry::resolve_connectivity`, with floating-net, SPICE
    /// ground-name, and case-collision checking.
    fn geometry(&mut self, fixture: &Fixture) -> Option<(BTreeSet<String>, ConnectionNets)> {
        // A driver's connections are its gate's ports: the block's, or a child's
        // where the schema carries the block's children; of a child that
        // it doesn't, those that the fixture names, which the runner holds.
        let schema = self.schema;
        let gates = |child: &str| -> Option<Vec<String>> {
            if child.is_empty() {
                return Some(schema.ports.clone());
            }
            let ports = schema.children.as_ref()?.get(child)?;
            Some(ports.iter().map(|(port, _, _)| port.clone()).collect())
        };
        let input = crate::geometry::connectivity_input(fixture, &self.schema.ports, &gates);
        let connectivity = match schematic_geometry::resolve_connectivity(&input) {
            Ok(connectivity) => connectivity,
            Err(errors) => {
                self.diagnostics
                    .extend(crate::geometry::map_geometry_errors(errors, fixture));
                return None;
            }
        };
        self.diagnostics
            .extend(crate::geometry::validate_fixture_nets(
                fixture,
                &connectivity.pin_nets,
                false,
            ));
        let mut connection_nets = BTreeMap::new();
        for (part, connections) in &connectivity.pin_nets {
            for (connection, net) in connections {
                connection_nets.insert((part.clone(), connection.clone()), net.clone());
            }
        }
        Some((connectivity.nets.keys().cloned().collect(), connection_nets))
    }

    fn instance(
        &mut self,
        instance: &Instance,
        fixtures: &BTreeMap<String, FixtureFacts>,
    ) -> InstanceFacts {
        let file = self.instance_file();
        self.reads.clear();
        let fixture = self.fixture_use(file, &instance.fixture, fixtures);
        // The axes of the block's own that it reads: its fixture's, then its
        // fixture's parameters' values' and its arguments', as checked.
        let mut axes: Vec<AxisRead> = fixture.map_or(Vec::new(), |found| found.axes.clone());
        self.condition_override(instance);
        let type_name = &instance.r#type.name;
        let Some(measurement) = self.schema.types.get(type_name).cloned() else {
            self.error(
                file,
                at(&instance.r#type.place),
                format!(
                    "no measurement type is named {type_name}: the bench's types are {}",
                    listed(&self.schema.types.keys().collect::<Vec<_>>())
                ),
            );
            axes.extend(self.take_reads());
            return InstanceFacts {
                measurement: None,
                bindings: BTreeMap::new(),
                axes,
            };
        };
        let schema = self.schema;
        let pool = &schema.pool;
        let parameters = schema.message(&measurement.parameters);
        let mut bindings = BTreeMap::new();
        for argument in &instance.arguments {
            // The argument's file, the look's where the look writes it,
            // which its every diagnostic stands in.
            let file = self.argument_file(&argument.name);
            let Some(field) = parameters.field_by_name(&argument.name) else {
                self.error(
                    file,
                    at(&argument.place),
                    format!(
                        "{type_name} has no parameter {}: its parameters are {}",
                        argument.name,
                        listed(&field_names(parameters))
                    ),
                );
                continue;
            };
            let name = &argument.name;
            let value_at = argument_at(argument);
            let fixture_name = &instance.fixture.fixture.name;
            match (field_type(pool, field), &argument.value) {
                (
                    FieldType::Role {
                        role,
                        repeated: false,
                    },
                    Some(argument::Value::Reference(reference)),
                ) => {
                    self.role(file, role, name, reference, fixture, fixture_name);
                    bindings.insert(name.clone(), vec![reference.name.clone()]);
                }
                (
                    FieldType::Role {
                        role,
                        repeated: true,
                    },
                    Some(argument::Value::References(references)),
                ) => {
                    let mut seen = BTreeSet::new();
                    for reference in &references.names {
                        if !seen.insert(reference.name.as_str()) {
                            self.error(
                                file,
                                at(&reference.place),
                                format!("{name} binds {} twice", reference.name),
                            );
                        }
                        self.role(file, role, name, reference, fixture, fixture_name);
                    }
                    bindings.insert(
                        name.clone(),
                        references.names.iter().map(|r| r.name.clone()).collect(),
                    );
                }
                (
                    FieldType::Role {
                        role,
                        repeated: true,
                    },
                    Some(argument::Value::SourcesFor(sf)),
                ) if matches!(
                    role.binds,
                    Binds::Element(ElementKind::VoltageSource | ElementKind::CurrentSource)
                ) =>
                {
                    self.sources_for(file, role, name, sf, fixture, fixture_name);
                    bindings.insert(
                        name.clone(),
                        sf.sources.iter().map(|r| r.name.clone()).collect(),
                    );
                }
                (FieldType::Role { role, repeated }, Some(argument::Value::SourcesFor(_))) => {
                    let message = if repeated {
                        format!(
                            "{name} binds {}, not sources: sources_for(...) binds a repeated source role, write {name} = [{}]",
                            role.what(),
                            role.example()
                        )
                    } else {
                        format!(
                            "{name} is a singular role, which binds {}: sources_for(...) binds a repeated source role, write {name} = {}",
                            role.what(),
                            role.example()
                        )
                    };
                    self.error(file, value_at, message);
                }
                (FieldType::Role { role, repeated }, _) => {
                    let form = if repeated {
                        format!("{name} = [{}]", role.example())
                    } else {
                        format!("{name} = {}", role.example())
                    };
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a role, which binds {}: write {form}",
                            role.what()
                        ),
                    );
                }
                (FieldType::Quantity(dimension), Some(argument::Value::Expression(expression))) => {
                    let dimension = dimension.unwrap_or_else(|| quantity::ANY.to_string());
                    if dimension == quantity::ANY {
                        self.expression(file, expression, &Scope::Bench);
                    } else {
                        self.of_dimension(file, expression, &Scope::Bench, &dimension, name);
                    }
                }
                (FieldType::Quantity(dimension), _) => {
                    let dimension = dimension.unwrap_or_else(|| quantity::ANY.to_string());
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a quantity of dimension {dimension}: write it as an expression, as q(\"1 {}\")",
                            if dimension == quantity::ANY { "V" } else { &dimension }
                        ),
                    );
                }
                (
                    field_type @ (FieldType::Real | FieldType::Integer(_)),
                    Some(argument::Value::Expression(expression)),
                ) => {
                    self.number(file, expression, name, &field_type);
                }
                (FieldType::Real, _) => {
                    self.error(
                        file,
                        value_at,
                        format!("{name} is a number, as {name} = 0.5"),
                    );
                }
                (FieldType::Integer(integer), _) => {
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is {}, a whole number, as {name} = 20",
                            integer.name()
                        ),
                    );
                }
                (FieldType::Bool, Some(argument::Value::Flag(_))) => {}
                (FieldType::Bool, _) => {
                    self.error(file, value_at, format!("{name} is True or False"));
                }
                (FieldType::String, Some(argument::Value::Reference(given)))
                    if references::kind(given).is_none() => {}
                (FieldType::String, _) => {
                    self.error(
                        file,
                        value_at,
                        format!("{name} is a string, as {name} = \"...\""),
                    );
                }
                (FieldType::Message(message), _) => {
                    self.error(
                        file,
                        value_at,
                        format!("{name} is a message, {message}, which the format doesn't set yet"),
                    );
                }
                // Of none, the structure refuses: a file writes it as [], a
                // list of names.
                (
                    FieldType::QuantityList(dimension),
                    Some(argument::Value::Expressions(expressions)),
                ) => {
                    let dimension = dimension.unwrap_or_else(|| quantity::ANY.to_string());
                    for expression in &expressions.values {
                        if dimension == quantity::ANY {
                            self.expression(file, expression, &Scope::Bench);
                        } else {
                            self.of_dimension(file, expression, &Scope::Bench, &dimension, name);
                        }
                    }
                }
                // An empty list, which reads as one of names, of none.
                (FieldType::QuantityList(_), Some(argument::Value::References(references)))
                    if references.names.is_empty() => {}
                // A list of the block's read whole, `plates = r().plates`.
                (
                    FieldType::QuantityList(dimension),
                    Some(argument::Value::Expression(expression)),
                ) => {
                    let dimension = dimension.unwrap_or_else(|| quantity::ANY.to_string());
                    let example = if dimension == quantity::ANY {
                        "V"
                    } else {
                        &dimension
                    };
                    self.whole_list(
                        file,
                        expression,
                        name,
                        &dimension,
                        &format!("a list of quantities of dimension {dimension}"),
                        &format!("[q(\"1 {example}\")]"),
                        "r().plates",
                    );
                }
                (FieldType::QuantityList(dimension), _) => {
                    let dimension = dimension.unwrap_or_else(|| quantity::ANY.to_string());
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a list of quantities of dimension {dimension}: write it as a list of expressions, as {name} = [q(\"1 {}\")], or as a list of the block's whole, its path alone, as {name} = r().plates",
                            if dimension == quantity::ANY { "V" } else { &dimension }
                        ),
                    );
                }
                (
                    field_type @ (FieldType::RealList | FieldType::IntegerList(_)),
                    Some(argument::Value::Expressions(expressions)),
                ) => {
                    let each = format!("each of {name}");
                    for expression in &expressions.values {
                        self.number(file, expression, &each, &field_type);
                    }
                }
                // An empty list, which reads as one of names, of none.
                (
                    FieldType::RealList | FieldType::IntegerList(_),
                    Some(argument::Value::References(references)),
                ) if references.names.is_empty() => {}
                // A list of the block's numbers read whole, `codes =
                // r().codes`, each held to an integer's range where the
                // runner binds it.
                (FieldType::RealList, Some(argument::Value::Expression(expression))) => {
                    self.whole_list(
                        file,
                        expression,
                        name,
                        "1",
                        "a list of numbers",
                        "[0.5]",
                        "r().codes",
                    );
                }
                (
                    FieldType::IntegerList(integer),
                    Some(argument::Value::Expression(expression)),
                ) => {
                    self.whole_list(
                        file,
                        expression,
                        name,
                        "1",
                        &format!("a list of {}s, whole numbers", integer.type_name()),
                        "[20]",
                        "r().codes",
                    );
                }
                (FieldType::RealList, _) => {
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a list of numbers, as {name} = [0.5], or a list of the block's whole, as {name} = r().codes"
                        ),
                    );
                }
                (FieldType::IntegerList(integer), _) => {
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a list of {}s, whole numbers, as {name} = [20], or a list of the block's whole, as {name} = r().codes",
                            integer.type_name()
                        ),
                    );
                }
                (FieldType::QuantityMap(_) | FieldType::MessageMap(_), _) => {
                    self.error(
                        file,
                        value_at,
                        format!("{name} is a map, which the format doesn't set yet"),
                    );
                }
                (FieldType::MessageList(message), _) => {
                    self.error(
                        file,
                        value_at,
                        format!(
                            "{name} is a list of messages, {message}, which the format doesn't set yet"
                        ),
                    );
                }
                (FieldType::Other(what), _) => {
                    self.error(
                        file,
                        value_at,
                        format!("{name} is {what}, which the format doesn't set yet"),
                    );
                }
            }
        }
        for field in parameters.fields() {
            let name = field.name();
            if instance
                .arguments
                .iter()
                .any(|argument| argument.name == name)
            {
                continue;
            }
            // A repeated role left out binds nothing, as `[]` does.
            if let FieldType::Role { repeated: true, .. } = field_type(pool, field) {
                bindings.insert(name.to_string(), Vec::new());
            }
            let needed = match field_type(pool, field) {
                FieldType::Role {
                    role,
                    repeated: false,
                } => Some(role.what()),
                other if is_required(pool, &measurement.parameters, field) => Some(match other {
                    FieldType::Quantity(Some(dimension)) => {
                        format!("a quantity of dimension {dimension}")
                    }
                    FieldType::Integer(integer) => format!("{}, a whole number", integer.name()),
                    FieldType::Real => "a number".to_string(),
                    _ => "a value".to_string(),
                }),
                _ => None,
            };
            if let Some(needed) = needed {
                self.error(
                    file,
                    at(&instance.place),
                    format!("{type_name} needs {name}, {needed}: give {name} = ..."),
                );
            }
        }
        // A type gives a probe's figure by its path inside its instance,
        // `R1.b` of `DUT/R1.b` and `X1/mid` of `DUT/X1/mid`, beside the
        // nets' (`ledare.Probe`, roles.proto; measurement_type.py,
        // `ProbedNet.name`), so a map keyed by a role of nets holds the
        // probes' too, as OperatingPoint's voltages do.
        let mut nets = Vec::new();
        let mut probed = Vec::new();
        for field in parameters.fields() {
            if let FieldType::Role { role, .. } = field_type(pool, field) {
                match role.binds {
                    Binds::Net => nets.push(field.name().to_string()),
                    Binds::Probe => probed.extend(
                        bindings
                            .get(field.name())
                            .into_iter()
                            .flatten()
                            .filter_map(|path| path.split_once('/'))
                            .map(|(_, inside)| inside.to_string()),
                    ),
                    Binds::Element(_) | Binds::Terminal => {}
                }
            }
        }
        for field in &nets {
            if let Some(bound) = bindings.get_mut(field) {
                bound.extend(probed.iter().cloned());
            }
        }
        axes.extend(self.take_reads());
        InstanceFacts {
            measurement: Some(measurement),
            bindings,
            axes,
        }
    }

    /// `expression`, the value of `name` or of one of its elements, a number
    /// of no dimension, whole and in its range where `field_type` is an
    /// integer's.
    fn number(&mut self, file: File, expression: &Expression, name: &str, field_type: &FieldType) {
        if let FieldType::Integer(integer) | FieldType::IntegerList(integer) = *field_type {
            self.integer(file, expression, name, integer);
        } else if let Some(unit) = self.expression(file, expression, &Scope::Bench)
            && quantity::of_dimension(&unit, "1").is_err()
        {
            self.error(
                file,
                at(&expression.place),
                format!("{name} is a number, and this is in {unit}"),
            );
        }
    }

    /// `expression`, the value of `name`, an integer field of `integer`'s
    /// range: a number, and where it is a constant, which the checker
    /// evaluates, a whole one in its range; the runner holds every other
    /// value to the range where it binds the parameter (`Integer::refusal`).
    fn integer(&mut self, file: File, expression: &Expression, name: &str, integer: Integer) {
        let Some(TypedExpression {
            checked,
            unit,
            constant,
            constants,
            ..
        }) = self.checked(file, expression, &Scope::Bench)
        else {
            return;
        };
        if quantity::of_dimension(&unit, "1").is_err() {
            self.error(
                file,
                at(&expression.place),
                format!("{name} is a number, and this is in {unit}"),
            );
            return;
        }
        // A bench's expression reads no statistic, so its tree is typed.
        let (true, Some(checked)) = (constant, checked) else {
            return;
        };
        let value = evaluate(&checked, &constants)
            .map_err(|error| error.message)
            .and_then(|value| {
                quantity::convert(value.value, &value.unit, "1").map_err(|error| error.to_string())
            });
        let why = match value {
            Ok(value) => integer.refusal(value),
            Err(why) => Some(why),
        };
        if let Some(why) = why {
            self.error(
                file,
                at(&expression.place),
                format!("{name} is {}, {why}", integer.name()),
            );
        }
    }

    /// Checks `sources_for(group, sources, terminal = "p" | "n")` bound to a
    /// repeated source role `field` against the DUT's declared port group and
    /// `fixture`'s resolved connectivity.
    fn sources_for(
        &mut self,
        file: File,
        role: &Role,
        field: &str,
        sf: &SourcesFor,
        fixture: Option<&FixtureFacts>,
        fixture_name: &str,
    ) {
        let terminal_name = sf.terminal.name.as_str();
        let terminal_valid = matches!(terminal_name, "p" | "n");
        if !terminal_valid {
            self.error(
                file,
                at(&sf.terminal.place),
                format!(
                    "sources_for's terminal is {}: expected \"p\" or \"n\"",
                    crate::print::quote(terminal_name)
                ),
            );
        }
        let mut seen = BTreeSet::new();
        let mut sources_ok = true;
        for reference in &sf.sources {
            if !seen.insert(reference.name.as_str()) {
                self.error(
                    file,
                    at(&reference.place),
                    format!("{field} binds {} twice", reference.name),
                );
                sources_ok = false;
            }
            if !self.role(file, role, field, reference, fixture, fixture_name) {
                sources_ok = false;
            }
        }
        let group_name = sf.group.name.as_str();
        let Some(members) = self.schema.port_group(group_name) else {
            let message = if self.schema.port_groups.is_empty() {
                format!(
                    "the block under test has no port group {} (no port groups are declared)",
                    crate::print::quote(group_name)
                )
            } else {
                let available: Vec<&str> = self
                    .schema
                    .port_groups
                    .iter()
                    .map(|(g, _)| g.as_str())
                    .collect();
                format!(
                    "the block under test has no port group {}: its port groups are {}",
                    crate::print::quote(group_name),
                    listed(&available)
                )
            };
            self.error(file, at(&sf.group.place), message);
            return;
        };
        if sf.sources.len() != members.len() {
            let place = sf.sources_place.as_option().unwrap_or(&*sf.place);
            self.error(
                file,
                at(place),
                format!(
                    "{field}: port group {} has {} {} ({}), but {} {} given",
                    crate::print::quote(group_name),
                    members.len(),
                    if members.len() == 1 {
                        "member"
                    } else {
                        "members"
                    },
                    listed(members),
                    sf.sources.len(),
                    if sf.sources.len() == 1 {
                        "source was"
                    } else {
                        "sources were"
                    },
                ),
            );
            return;
        }
        if !terminal_valid || !sources_ok {
            return;
        }
        let Some(fixture) = fixture else {
            return;
        };
        let (Some(connection_nets), Some(dut)) = (&fixture.connection_nets, &fixture.dut_name)
        else {
            return;
        };
        let mut dut_nets: Vec<(&str, &str)> = Vec::with_capacity(members.len());
        let mut seen_dut_nets: BTreeMap<&str, &str> = BTreeMap::new();
        let mut dut_ok = true;
        for member in members {
            let Some(dut_net) = connection_nets.get(&(dut.clone(), member.clone())) else {
                self.error(
                    file,
                    at(&sf.group.place),
                    format!(
                        "{field}: port group {} member {member} ({dut}.{member}) is not connected to a net in fixture {fixture_name}",
                        crate::print::quote(group_name),
                    ),
                );
                dut_ok = false;
                continue;
            };
            if let Some(first) = seen_dut_nets.insert(dut_net.as_str(), member.as_str()) {
                self.error(
                    file,
                    at(&sf.group.place),
                    format!(
                        "{field}: port group {} members {first} and {member} are both connected to net {dut_net} in fixture {fixture_name}: sources_for requires distinct DUT nets: write an explicit source list for shared excitation",
                        crate::print::quote(group_name),
                    ),
                );
                dut_ok = false;
            }
            dut_nets.push((member.as_str(), dut_net.as_str()));
        }
        if !dut_ok {
            return;
        }
        for ((member, dut_net), source) in dut_nets.iter().zip(&sf.sources) {
            match connection_nets.get(&(source.name.clone(), terminal_name.to_string())) {
                Some(actual) if actual == dut_net => {}
                Some(actual) => {
                    self.error(
                        file,
                        at(&source.place),
                        format!(
                            "{field}: port group {} member {member} expects a source on {dut}.{member} (net {dut_net}), but {}.{terminal_name} is on net {actual}",
                            crate::print::quote(group_name),
                            source.name,
                        ),
                    );
                }
                None => {
                    self.error(
                        file,
                        at(&source.place),
                        format!(
                            "{field}: port group {} member {member} expects a source on {dut}.{member} (net {dut_net}), but {}.{terminal_name} is not connected to a net in fixture {fixture_name}",
                            crate::print::quote(group_name),
                            source.name,
                        ),
                    );
                }
            }
        }
    }

    /// `reference`, which binds `role` as `field`, checked against the
    /// fixture, where its drawing parsed. Returns `true` when no diagnostic
    /// was emitted.
    fn role(
        &mut self,
        file: File,
        role: &Role,
        field: &str,
        reference: &Reference,
        fixture: Option<&FixtureFacts>,
        fixture_name: &str,
    ) -> bool {
        let name = &reference.name;
        let place = at(&reference.place);
        if let Err(why) = references::bound_by(role, field, reference) {
            self.error(file, place, why);
            return false;
        }
        let Some(fixture) = fixture else {
            return true;
        };
        match role.binds {
            Binds::Net => {
                let Some(nets) = &fixture.nets else {
                    return true;
                };
                if nets.contains(name) {
                    return true;
                }
                let is = match fixture.elements.get(name) {
                    Some(kind) => format!("{name} is {} of {fixture_name}", kind.what()),
                    None => format!("{fixture_name} has no net {name}"),
                };
                self.error(
                    file,
                    place,
                    format!(
                        "{is}, where {field} binds {}: its nets are {}",
                        role.what(),
                        listed(&nets.iter().collect::<Vec<_>>())
                    ),
                );
                false
            }
            Binds::Element(kind) => {
                let found = fixture.elements.get(name);
                if found == Some(&kind) {
                    return true;
                }
                let of_kind: Vec<&String> = fixture
                    .elements
                    .iter()
                    .filter(|(_, k)| **k == kind)
                    .map(|(name, _)| name)
                    .collect();
                let is = match found {
                    Some(other) => format!("{name} is {} of {fixture_name}", other.what()),
                    None if fixture
                        .nets
                        .as_ref()
                        .is_some_and(|nets| nets.contains(name)) =>
                    {
                        format!("{name} is a net of {fixture_name}")
                    }
                    None => format!("{fixture_name} has no element {name}"),
                };
                self.error(
                    file,
                    place,
                    format!(
                        "{is}, where {field} binds {}: of its elements, {} {}",
                        role.what(),
                        listed(&of_kind),
                        if of_kind.len() == 1 { "is one" } else { "are" }
                    ),
                );
                false
            }
            // A terminal inside the block, whose device the checker doesn't
            // know, which the runner's planning finds in the block's
            // schematic (ledare/sim/compile/terminal.rs): the block under
            // test's element and any instances inside it, joined by a slash,
            // then the device's name and the terminal's, joined by a dot.
            Binds::Terminal => {
                let duts: Vec<&String> = fixture
                    .elements
                    .iter()
                    .filter(|(_, k)| **k == ElementKind::Dut)
                    .map(|(name, _)| name)
                    .collect();
                let found = name.split_once('/').filter(|(dut, rest)| {
                    duts.iter().any(|name| name.as_str() == *dut)
                        && rest.split('/').all(|part| !part.is_empty())
                        && rest
                            .rsplit('/')
                            .next()
                            .and_then(|last| last.split_once('.'))
                            .is_some_and(|(device, connection)| {
                                !device.is_empty() && !connection.is_empty()
                            })
                });
                if found.is_none() {
                    self.error(
                        file,
                        place,
                        format!(
                            "{name} isn't a terminal inside {fixture_name}'s block under test, where {field} binds {}: its block under test is {}",
                            role.what(),
                            listed(&duts)
                        ),
                    );
                    return false;
                }
                true
            }
            // The net, the device's terminal or the instance's port inside
            // the block that the checker doesn't know, which the runner
            // finds in the testbench, and the simulation saves or reads.
            Binds::Probe => {
                let duts: Vec<&String> = fixture
                    .elements
                    .iter()
                    .filter(|(_, k)| **k == ElementKind::Dut)
                    .map(|(name, _)| name)
                    .collect();
                let found = name.split_once('/').filter(|(dut, net)| {
                    !net.is_empty() && duts.iter().any(|name| name.as_str() == *dut)
                });
                if found.is_none() {
                    self.error(
                        file,
                        place,
                        format!(
                            "{name} isn't inside {fixture_name}'s block under test, where {field} binds {}: its block under test is {}",
                            role.what(),
                            listed(&duts)
                        ),
                    );
                    return false;
                }
                true
            }
        }
    }

    /// The facts of the fixture that `used` names, given each of its
    /// parameters, each of its dimension; none where the bench has none.
    fn fixture_use<'f>(
        &mut self,
        file: File,
        used: &FixtureUse,
        fixtures: &'f BTreeMap<String, FixtureFacts>,
    ) -> Option<&'f FixtureFacts> {
        let name = &used.fixture.name;
        let Some(fixture) = fixtures.get(name) else {
            self.error(
                file,
                at(&used.fixture.place),
                format!(
                    "the bench has no fixture {name}: its fixtures are {}",
                    listed(&fixtures.keys().collect::<Vec<_>>())
                ),
            );
            return None;
        };
        for binding in &used.parameters {
            // A parameter that a look replaces is the look's.
            let file = match &self.owned {
                Some(owned) if owned.parameters.contains(&binding.name) => File::Look,
                _ => file,
            };
            match fixture
                .parameters
                .iter()
                .find(|(parameter, _)| *parameter == binding.name)
            {
                Some((_, dimension)) => {
                    let what = format!("{name}'s parameter {}", binding.name);
                    self.of_dimension(file, &binding.value, &Scope::Bench, dimension, &what);
                }
                None => {
                    let takes = if fixture.parameters.is_empty() {
                        format!("it takes none: write {} alone", used_as(file, name))
                    } else {
                        let names: Vec<&str> =
                            fixture.parameters.iter().map(|(n, _)| n.as_str()).collect();
                        format!("it takes {}", listed(&names))
                    };
                    self.error(
                        file,
                        at(&binding.place),
                        format!("fixture {name} has no parameter {}: {takes}", binding.name),
                    );
                }
            }
        }
        for (parameter, dimension) in &fixture.parameters {
            if !used
                .parameters
                .iter()
                .any(|binding| binding.name == *parameter)
            {
                self.error(
                    file,
                    at(&used.fixture.place),
                    format!(
                        "fixture {name} takes {parameter}, of dimension {dimension}: write testbench({}, {parameter} = ...)",
                        used_as(file, name)
                    ),
                );
            }
        }
        Some(fixture)
    }

    fn condition_override(&mut self, instance: &Instance) {
        let Some(over) = instance.at.as_option() else {
            return;
        };
        let file = match &self.owned {
            Some(owned) if owned.whole || owned.at => File::Look,
            _ => File::Bench,
        };
        if let Some(corner) = over.corner.as_option()
            && !CORNERS.contains(&corner.name.as_str())
        {
            self.error(
                file,
                at(&corner.place),
                format!(
                    "{} is no corner: the corners are {}",
                    crate::print::quote(&corner.name),
                    listed(CORNERS)
                ),
            );
        }
        if let Some(supply) = over.supply
            && supply <= 0.0
        {
            self.error(
                file,
                at(&over.place),
                format!("a supply is a fraction of the nominal one, above 0, not {supply}"),
            );
        }
    }

    // -----------------------------------------------------------------------
    // A spec.
    // -----------------------------------------------------------------------

    fn spec(&mut self, spec: &Spec, facts: &BenchFacts) {
        let file = File::Spec;
        let ports = self.schema.ports.clone();
        let mut steered = false;
        for state in &spec.dc_states {
            self.reads.clear();
            let fixture = self.fixture_use(file, &state.fixture, &facts.fixtures);
            self.unswept_hook(
                &format!("the DC state {}", state.name),
                &state.fixture,
                fixture,
            );
            if let Some(input) = state.steered.as_option() {
                steered = true;
                self.port(input, &ports);
                if state.typical {
                    self.error(
                        file,
                        at(&state.place),
                        "a typical state is where the block typically runs, and a steered one runs its pair's tail through one side: declare the steered state beside it",
                    );
                }
            }
        }
        let typical: Vec<&crate::model::DcState> = spec
            .dc_states
            .iter()
            .filter(|state| state.typical)
            .collect();
        if !spec.dc_states.is_empty() && typical.len() != 1 {
            let place = typical
                .get(1)
                .map_or(at(&spec.dc_states[0].place), |state| at(&state.place));
            self.error(
                file,
                place,
                "exactly one DC state is typical = True: the one at which the block typically runs, where the symmetry test takes the drops",
            );
        }
        self.answered(
            file,
            !spec.dc_states.is_empty(),
            spec.no_dc_state.as_option(),
            "DC states",
            "dc_states",
            "no_dc_state",
        );
        for activity in &spec.activities {
            self.reads.clear();
            let fixture = self.fixture_use(file, &activity.fixture, &facts.fixtures);
            for (expression, what) in [
                (&activity.stop, "an activity's stop"),
                (&activity.step, "an activity's step"),
                (&activity.period, "an activity's period"),
            ] {
                self.of_dimension(file, expression, &Scope::Bench, "s", what);
            }
            if let Some(max_step) = activity.max_step.as_option() {
                self.of_dimension(
                    file,
                    max_step,
                    &Scope::Bench,
                    "s",
                    "an activity's most step",
                );
            }
            self.unswept_hook(
                &format!("the activity {}", activity.name),
                &activity.fixture,
                fixture,
            );
            for input in &activity.steered {
                steered = true;
                self.port(input, &ports);
            }
        }
        self.answered(
            file,
            !spec.activities.is_empty(),
            spec.no_activity.as_option(),
            "activities",
            "activities",
            "no_activity",
        );
        if steered && let Some(reason) = spec.no_steering.as_option() {
            self.error(
                file,
                at(&reason.place),
                "a state or an activity is steered, so the spec doesn't say why its use holds no input above the other: leave out no_steering",
            );
        }
        for test in &spec.tests {
            self.test(test, facts);
        }
    }

    /// That `hook`, a DC state or an activity, of the fixture that `used`
    /// names, `fixture`, reads no axis of the block's own, itself or through
    /// its fixture, by the reads taken: a check builds it at a condition of
    /// its own, the nominal one or its use's, which sweeps none, so that the
    /// axis would have no value there. Each refusal stands at the read in the
    /// spec, or of the fixture's, at the hook's fixture.
    fn unswept_hook(&mut self, hook: &str, used: &FixtureUse, fixture: Option<&FixtureFacts>) {
        let why = "a check builds it at a condition of its own, the nominal one or its use's, which sweeps no axis of the block's own";
        for read in self.take_reads() {
            let message = format!(
                "{hook} reads {}, and {why}: give it a value of its own",
                read.reader()
            );
            self.error(read.file, read.at, message);
        }
        let name = &used.fixture.name;
        for read in fixture.map_or(&[][..], |found| found.axes.as_slice()) {
            let message = format!(
                "{hook} builds {}, which reads {} at {}, and {why}: make the value a parameter of the fixture's, which {hook} gives",
                used_as(File::Spec, name),
                read.reader(),
                read.where_in()
            );
            self.error(File::Spec, at(&used.fixture.place), message);
        }
    }

    /// The axes and `points` columns of the block's own that `spec` assigns,
    /// in its tests' conditions and its formulas of conditions, each checked
    /// once where it is written: its values expressions that convert, which
    /// the structure holds to quantities written in place
    /// (`expression::written_quantity`); each axis's name is a sweep's or a
    /// table of points', never both; every table of one `points` axis's name
    /// has the same columns; no column has a `points` axis's name; and every
    /// unit of every sweep or column of a name, across the spec, is of one
    /// dimension and of one kind with every other, pairwise (`unit_fault`,
    /// `column_unit_fault`), so that a read of it, typed in the first unit
    /// (`swept`), types in each that a condition states it in.
    fn sweeps(&mut self, spec: &Spec) {
        let file = self.spec_file;
        let products = crate::formulas::products(spec);
        let where_at = |place: Option<At>| match place {
            Some(place) => format!(" at {}:{}", place.line, place.column),
            None => String::new(),
        };
        // Each readable name's units, in the order that its sweeps and
        // `points` columns state them, each with where it was stated; and
        // the names of a fault.
        let mut found: BTreeMap<String, Vec<(String, Option<At>)>> = BTreeMap::new();
        let mut faulty: BTreeSet<String> = BTreeSet::new();
        let mut sweep_first: BTreeMap<String, Option<At>> = BTreeMap::new();
        let mut points_first: BTreeMap<String, (Option<Vec<String>>, Option<At>)> = BTreeMap::new();
        let mut points_columns: BTreeMap<String, String> = BTreeMap::new();
        for axis in products.iter().flat_map(|p| p.iter()) {
            match &axis.kind {
                Some(axis::Kind::Sweep(sweep)) => {
                    let name = &sweep.name.name;
                    let here = at(&sweep.name.place);
                    sweep_first.entry(name.clone()).or_insert(here);
                    if let Some((_, p_place)) = points_first.get(name) {
                        self.error(
                            file,
                            here,
                            format!(
                                "the axis {name} is a points axis{} and here a sweep: an axis's name is a sweep's or a table of points', never both in a spec",
                                where_at(*p_place)
                            ),
                        );
                    }
                    // A value that isn't a quantity written in place the
                    // structure refuses, or, where it doesn't convert, the
                    // checker as it checks the expression.
                    let mut units: Vec<String> = Vec::new();
                    for value in &sweep.values {
                        match expression::written_quantity(value) {
                            Ok((_, unit)) => units.push(unit),
                            Err((at, why)) if expression::tree(value, false).is_err() => {
                                self.error(file, at, why);
                            }
                            Err(_) => {}
                        }
                    }
                    if units.len() != sweep.values.len() || units.is_empty() {
                        continue;
                    }
                    let earlier = found.entry(name.clone()).or_default();
                    // Each two units, not each against the first: a unit of
                    // one kind with the first and of another with a later
                    // one is a fault of its own. A fault of dimension before
                    // one of kind, which says more.
                    let mut faults: Vec<(bool, String)> = Vec::new();
                    for (index, unit) in units.iter().enumerate() {
                        for (other, place) in earlier.iter() {
                            if let Some(fault) = unit_fault(name, other, *place, unit) {
                                faults.push(fault);
                            }
                        }
                        for other in &units[..index] {
                            if let Some(fault) = unit_fault(name, other, None, unit) {
                                faults.push(fault);
                            }
                        }
                    }
                    faults.sort_by_key(|(dimension, _)| !dimension);
                    if let Some((_, message)) = faults.into_iter().next() {
                        self.error(file, here, message);
                        faulty.insert(name.clone());
                    }
                    for unit in units {
                        if !earlier.iter().any(|(known, _)| *known == unit) {
                            earlier.push((unit, here));
                        }
                    }
                }
                Some(axis::Kind::Points(points)) => {
                    let axis_name = &points.name.name;
                    let axis_at = at(&points.name.place);
                    if let Some(&s_place) = sweep_first.get(axis_name) {
                        self.error(
                            file,
                            axis_at,
                            format!(
                                "the axis {axis_name} is a sweep{} and here a points axis: an axis's name is a sweep's or a table of points', never both in a spec",
                                where_at(s_place)
                            ),
                        );
                    }
                    let cols: Vec<String> = points.columns.iter().map(|c| c.name.clone()).collect();
                    let unique_cols = {
                        let mut seen = BTreeSet::new();
                        cols.iter().all(|c| seen.insert(c.as_str()))
                    };
                    let valid_cols = !cols.is_empty() && unique_cols;
                    match points_first.get_mut(axis_name) {
                        Some((Some(first_cols), first_place)) if valid_cols => {
                            if *first_cols != cols {
                                let show = |names: &[String]| {
                                    names
                                        .iter()
                                        .map(|n| crate::print::quote(n))
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                };
                                self.error(
                                    file,
                                    axis_at,
                                    format!(
                                        "the points axis {axis_name} has columns [{}]{} and here [{}]: every table of one axis's name has the same columns",
                                        show(first_cols),
                                        where_at(*first_place),
                                        show(&cols)
                                    ),
                                );
                            }
                        }
                        Some((slot @ None, _)) if valid_cols => {
                            *slot = Some(cols.clone());
                        }
                        Some(_) => {}
                        None => {
                            points_first.insert(
                                axis_name.clone(),
                                (valid_cols.then_some(cols.clone()), axis_at),
                            );
                        }
                    }
                    // Parse-error check on every row's values, matching Sweep.
                    for row in &points.rows {
                        for value in &row.values {
                            if expression::tree(value, false).is_err()
                                && let Err((at, why)) = expression::written_quantity(value)
                            {
                                self.error(file, at, why);
                            }
                        }
                    }
                    let mut seen_cols = BTreeSet::new();
                    for (col_idx, col) in points.columns.iter().enumerate() {
                        if !seen_cols.insert(col.name.as_str()) {
                            continue;
                        }
                        points_columns
                            .entry(col.name.clone())
                            .or_insert_with(|| axis_name.clone());
                        let col_at = at(&col.place);
                        let mut units: Vec<(String, Option<At>)> = Vec::new();
                        let mut valid_rows = 0usize;
                        for row in &points.rows {
                            if row.values.len() != points.columns.len() {
                                continue;
                            }
                            valid_rows += 1;
                            if let Ok((_, unit)) =
                                expression::written_quantity(&row.values[col_idx])
                            {
                                units.push((unit, at(&row.values[col_idx].place)));
                            }
                        }
                        if units.len() != valid_rows || units.is_empty() {
                            continue;
                        }
                        let earlier = found.entry(col.name.clone()).or_default();
                        let mut faults: Vec<(bool, Option<At>, String)> = Vec::new();
                        for (index, (unit, value_at)) in units.iter().enumerate() {
                            let place = value_at.or(col_at);
                            for (other, other_place) in earlier.iter() {
                                if let Some((dim, msg)) = column_unit_fault(
                                    axis_name,
                                    &col.name,
                                    other,
                                    *other_place,
                                    unit,
                                ) {
                                    faults.push((dim, place, msg));
                                }
                            }
                            for (other, _) in &units[..index] {
                                if let Some((dim, msg)) =
                                    column_unit_fault(axis_name, &col.name, other, None, unit)
                                {
                                    faults.push((dim, place, msg));
                                }
                            }
                        }
                        faults.sort_by_key(|(dimension, _, _)| !dimension);
                        if let Some((_, place, message)) = faults.into_iter().next() {
                            self.error(file, place, message);
                            faulty.insert(col.name.clone());
                        }
                        for (unit, value_at) in units {
                            if !earlier.iter().any(|(known, _)| *known == unit) {
                                earlier.push((unit, value_at.or(col_at)));
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        // No column of `points` may share a `points` axis's name.
        for axis in products.into_iter().flatten() {
            let Some(axis::Kind::Points(points)) = &axis.kind else {
                continue;
            };
            let q_axis = crate::print::quote(&points.name.name);
            for col in &points.columns {
                if let Some((_, p_place)) = points_first.get(&col.name) {
                    let q_col = crate::print::quote(&col.name);
                    let message = if col.name == points.name.name {
                        format!(
                            "column {q_col} of points({q_axis}, ...) has the same name as its axis: a column is read and is no axis, so name them apart"
                        )
                    } else {
                        format!(
                            "column {q_col} of points({q_axis}, ...) has the same name as the points axis {}{}: a column is read and is no axis, so name them apart",
                            col.name,
                            where_at(*p_place)
                        )
                    };
                    self.error(file, at(&col.place), message);
                }
            }
        }
        self.sweep_axes = sweep_first.into_keys().collect();
        self.points_axes = points_first
            .into_iter()
            .filter_map(|(name, (cols, _))| cols.map(|cols| (name, cols)))
            .collect();
        self.points_columns = points_columns;
        self.axes = found
            .into_iter()
            .map(|(name, units)| {
                let typed = if faulty.contains(&name) {
                    // Its sweep's or column's diagnostic says why, so that no
                    // read of it is refused besides.
                    Swept::Faulty
                } else {
                    Swept::Typed(units)
                };
                (name, typed)
            })
            .collect();
    }

    /// That a spec says whether it has a hook, `plural`, and why not, but
    /// not both.
    fn answered(
        &mut self,
        file: File,
        has: bool,
        reason: Option<&crate::model::Reason>,
        plural: &str,
        word: &str,
        refusal: &str,
    ) {
        match (has, reason) {
            (true, Some(reason)) => self.error(
                file,
                at(&reason.place),
                format!("the spec declares {plural}, so it doesn't say why it has none: leave out {refusal}"),
            ),
            (false, None) => self.error(
                file,
                None,
                format!(
                    "a spec says whether its block has {plural}: declare {word} = {{...}}, or {refusal} = \"why\""
                ),
            ),
            _ => {}
        }
    }

    fn port(&mut self, input: &Reference, ports: &[String]) {
        if !ports.contains(&input.name) {
            self.error(
                File::Spec,
                at(&input.place),
                format!(
                    "the block under test has no port {}: steered names one of its inputs, of {}",
                    input.name,
                    listed(ports)
                ),
            );
        }
    }

    fn test(&mut self, test: &Test, facts: &BenchFacts) {
        let file = File::Spec;
        let written = test
            .conditions
            .iter()
            .chain(test.added.iter().flat_map(|added| &added.axes));
        for condition in written {
            self.axis(file, condition);
        }
        let expanded = self
            .formulas
            .get(&file)
            .map(|facts| facts.formulas.conditions(&test.conditions, &test.added));
        if let Some(Err(Some((at, why)))) = &expanded {
            self.error(file, *at, why.clone());
        }
        // The axes of its conditions, which its reductions over conditions
        // name, where they expand.
        let test_axes = match &expanded {
            Some(Ok(expanded)) => Some(TestAxes::of(expanded)),
            _ => None,
        };
        // Each derived value's axes, as far as it is found, which those
        // below it and the expectations read.
        let mut derived_reach: Vec<Reach> = Vec::with_capacity(test.derived.len());
        // The axes and `points` columns of the block's own that every one
        // of its conditions assigns, each once, and its conditions, where
        // they expand; else none known, as a diagnostic says why.
        let (swept, conditions) = match expanded {
            Some(Ok(expanded)) => (Some(self.swept_once(&test.name, &expanded)), Some(expanded)),
            _ => (None, None),
        };
        let mut measures = BTreeMap::new();
        for measure in &test.measures {
            let instance = facts.instances.get(&measure.instance.name);
            if let (Some(instance), Some(conditions)) = (instance, &conditions) {
                let shown = format!("bench().{}", measure.instance.name);
                self.unswept_measure(
                    &test.name,
                    &shown,
                    at(&measure.instance.place),
                    instance,
                    conditions,
                );
                for read in &instance.axes {
                    self.table_keys(&test.name, read, conditions, Some(&*measure.instance));
                }
            }
            if instance.is_none() {
                self.error(
                    file,
                    at(&measure.instance.place),
                    format!(
                        "the bench has no measurement {}: its measurements are {}",
                        measure.instance.name,
                        listed(&facts.instances.keys().collect::<Vec<_>>())
                    ),
                );
            }
            let population = match &measure.population {
                Some(measure::Population::MonteCarlo(_)) => Some(Population::MonteCarlo),
                Some(measure::Population::Gradients(_)) => Some(Population::Gradients),
                None => None,
            };
            measures
                .entry(measure.name.clone())
                .or_insert(MeasureFacts {
                    name: &measure.instance.name,
                    instance,
                    population,
                });
        }
        if let Some(after) = test.after_layout.as_option() {
            let needs_layout = test
                .measures
                .iter()
                .any(|m| matches!(m.population, Some(measure::Population::Gradients(_))))
                || test_reads_layout_size(test);
            if needs_layout {
                self.error(
                    file,
                    at(&after.place),
                    format!(
                        "test {} needs the drawn layout and runs only after layout, so \
                         after_layout cannot subset its pre-layout conditions or samples",
                        test.name
                    ),
                );
            }
            if !after.conditions.is_empty() {
                let after_written = after
                    .conditions
                    .iter()
                    .chain(after.added.iter().flat_map(|added| &added.axes));
                for condition in after_written {
                    self.axis(file, condition);
                }
                let after_expanded = self
                    .formulas
                    .get(&file)
                    .map(|facts| facts.formulas.conditions(&after.conditions, &after.added));
                match &after_expanded {
                    Some(Err(Some((place, why)))) => self.error(file, *place, why.clone()),
                    Some(Ok(after_expanded)) => {
                        let after_swept = self.swept_once(&test.name, after_expanded);
                        if let Some(full_swept) = &swept {
                            for axis_name in &after_swept {
                                if !full_swept.contains(axis_name) {
                                    self.error(
                                        file,
                                        at(&after.place),
                                        format!(
                                            "test {}'s after_layout sweeps {}, which its \
                                             conditions don't sweep",
                                            test.name,
                                            crate::print::quote(axis_name)
                                        ),
                                    );
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
            if after.samples > 0 {
                let mc_measures: Vec<(&str, u32)> = test
                    .measures
                    .iter()
                    .filter_map(|m| match &m.population {
                        Some(measure::Population::MonteCarlo(mc)) => {
                            Some((m.name.as_str(), mc.samples))
                        }
                        _ => None,
                    })
                    .collect();
                if mc_measures.is_empty() {
                    self.error(
                        file,
                        at(&after.samples_place),
                        format!(
                            "after_layout's samples applies to Monte Carlo measures, and test {} \
                             has none",
                            test.name
                        ),
                    );
                } else {
                    for (measure_name, full_samples) in mc_measures {
                        if after.samples >= full_samples {
                            self.error(
                                file,
                                at(&after.samples_place),
                                format!(
                                    "after_layout's samples ({}) must be fewer than {}'s \
                                     pre-layout samples ({})",
                                    after.samples, measure_name, full_samples
                                ),
                            );
                        }
                    }
                }
            }
        }
        // A reading's conditions, which the checks intersect with the test's,
        // so that an axis of the block's own that the test doesn't sweep
        // could keep none of them.
        if let Some(marked) = test.run_only.as_option()
            && !marked.conditions.is_empty()
        {
            let marked_written = marked
                .conditions
                .iter()
                .chain(marked.added.iter().flat_map(|added| &added.axes));
            for condition in marked_written {
                self.axis(file, condition);
            }
            let marked_expanded = self
                .formulas
                .get(&file)
                .map(|facts| facts.formulas.conditions(&marked.conditions, &marked.added));
            match &marked_expanded {
                Some(Err(Some((place, why)))) => self.error(file, *place, why.clone()),
                Some(Ok(marked_expanded)) => {
                    // Its own refusals of a name assigned twice, then each
                    // name of the block's own that it assigns and no product
                    // of the test's does, as a look's `where` is held: one
                    // that some of the test's products sweep chooses among
                    // those.
                    self.swept_once(&test.name, marked_expanded);
                    let marked_axes = TestAxes::of(marked_expanded);
                    if let Some(test_axes) = &test_axes {
                        for axis_name in marked_axes.assigned.keys() {
                            if !test_axes.assigned.contains_key(axis_name) {
                                self.error(
                                    file,
                                    at(&marked.place),
                                    format!(
                                        "test {}'s run_only sweeps {}, which its conditions \
                                         don't sweep",
                                        test.name,
                                        crate::print::quote(axis_name)
                                    ),
                                );
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        let derived_names: Vec<&str> = test.derived.iter().map(|d| d.name.as_str()).collect();
        let mut derived_facts: Vec<DerivedKind> = Vec::with_capacity(test.derived.len());
        let read_derived: RefCell<BTreeSet<usize>> = RefCell::new(BTreeSet::new());
        for (index, entry) in test.derived.iter().enumerate() {
            self.reads.clear();
            let Some(expr) = entry.value.as_option() else {
                derived_facts.push(DerivedKind::Unknown);
                continue;
            };
            let reductions = usize::from(entry.sum)
                + usize::from(entry.greatest)
                + usize::from(entry.least)
                + usize::from(entry.peak_to_peak)
                + usize::from(entry.greatest_to_least_ratio);
            if reductions > 1 {
                derived_facts.push(DerivedKind::Unknown);
                derived_reach.push(Reach::default());
                continue;
            }
            let test_scope = TestScope {
                measures: &measures,
                derived_names: &derived_names,
                derived: &derived_facts,
                at: Some(index),
                read_derived: &read_derived,
            };
            let scope = Scope::Test(&test_scope);
            let mut kind = if let Some(over) = entry.over.as_option()
                && let Some(word) = derived_reduction(entry)
            {
                let reduced = self
                    .reduced_over(
                        word,
                        expr,
                        &scope,
                        test,
                        test_axes.as_ref(),
                        &derived_reach,
                        over,
                        entry.per.as_option(),
                        at(&entry.place),
                        true,
                    )
                    .and_then(|(valued, samples)| {
                        let unit = self.reduced_unit(word, expr, &valued)?;
                        Some((valued, unit, samples))
                    });
                match reduced {
                    Some((valued, unit, samples)) => DerivedKind::Typed(DerivedFacts {
                        unit,
                        operand: valued.reduced(),
                        difference: false,
                        axis: Axis::Off,
                        fixed: false,
                        samples,
                    }),
                    None => DerivedKind::Unknown,
                }
            } else if reductions == 1 {
                let word = derived_reduction(entry).unwrap_or("sum");
                let typed = self
                    .crossed_value(file, word, expr, &scope, true)
                    .and_then(|valued| {
                        let unit = self.reduced_unit(word, expr, &valued)?;
                        Some((valued, unit))
                    });
                match typed {
                    Some((valued, unit)) => DerivedKind::Typed(DerivedFacts {
                        unit,
                        operand: valued.reduced(),
                        difference: false,
                        axis: Axis::Off,
                        fixed: false,
                        samples: None,
                    }),
                    None => DerivedKind::Unknown,
                }
            } else {
                match self.estimated_value(file, expr, &scope, true) {
                    Some(valued) => DerivedKind::Typed(DerivedFacts {
                        unit: valued.unit,
                        operand: valued.operand,
                        difference: valued.difference,
                        axis: valued.axis,
                        fixed: valued.fixed,
                        samples: None,
                    }),
                    None => DerivedKind::Unknown,
                }
            };
            // What it reads beside a reduction over conditions' result
            // varies over none of the axes that the reduction collapsed;
            // a reduction's own argument is held so where it is checked.
            if let Some(axes) = &test_axes
                && matches!(kind, DerivedKind::Typed(_))
            {
                let held = entry.over.is_set() || {
                    let operands = self.operands(test, axes, &derived_reach, &[expr]);
                    self.uncollapsed(at(&entry.place), &operands)
                };
                // A derived value refused here is read as one that didn't
                // check, so that what reads it is refused here alone.
                if !held {
                    kind = DerivedKind::Unknown;
                }
                let reach = match self.formulas.get(&file) {
                    _ if !held => Reach::default(),
                    Some(facts) => axes::Scope {
                        axes,
                        formulas: &facts.formulas,
                        test,
                        derived: &derived_reach,
                    }
                    .derived_value(index),
                    None => Reach::default(),
                };
                derived_reach.push(reach);
            } else {
                derived_reach.push(Reach::default());
            }
            if let Some(conditions) = &conditions {
                for read in self.take_reads() {
                    self.swept_where_read(test, &read, conditions);
                }
            }
            if let DerivedKind::Typed(facts) = &kind {
                self.derived.insert(
                    (test.name.clone(), entry.name.clone()),
                    Found {
                        typed: arithmetic::Typed {
                            operand: facts.operand,
                            unit: facts.unit.clone(),
                            difference: facts.difference,
                            axis: facts.axis,
                        },
                        exact: facts.fixed,
                    },
                );
            }
            derived_facts.push(kind);
        }
        let test_scope = TestScope {
            measures: &measures,
            derived_names: &derived_names,
            derived: &derived_facts,
            at: None,
            read_derived: &read_derived,
        };
        let scope = Scope::Test(&test_scope);
        // A label's evaluations are of one kind: at each of the test's
        // conditions, or at groups of them, of a reduction over them
        // (proposals/done/spec_reductions.md, step 5), never both, as a report
        // counts a label's evaluations, and a view shows its line, as of one
        // or the other; expectations of one kind may share one.
        // Of `each(...)`, each label that its keys give, where they are
        // known before a run (`labels_known`); a run refuses a label of two
        // kinds that only its measurements' keys give
        // (`summaries::unit_problems`).
        let mut kinds: Vec<(String, bool)> = Vec::new();
        for expectation in &test.expectations {
            let grouped = axes::reads_over_conditions(test, expectation);
            for label in self.labels_known(expectation).unwrap_or_default() {
                match kinds.iter().find(|(seen, _)| *seen == label) {
                    Some((_, kind)) if *kind != grouped => self.error(
                        file,
                        at(&expectation.place),
                        format!(
                            "{label} labels an expectation of test {} held at each of its conditions and one held at groups of them, of a reduction over conditions: a label's evaluations are of one kind, which a report counts and a view shows as one, so give each kind a label of its own",
                            test.name
                        ),
                    ),
                    Some(_) => {}
                    None => kinds.push((label, grouped)),
                }
            }
        }
        // Each label that the checker knows, the unit that it types the
        // first limit that states it in, and that limit's place.
        let mut typed: Vec<(String, String)> = Vec::new();
        for (position, expectation) in test.expectations.iter().enumerate() {
            let label = &expectation.label;
            self.reads.clear();
            if matches!(expectation.limit, Some(expectation::Limit::IsTrue(_))) {
                self.condition(file, expectation, &test_scope);
                continue;
            }
            let valued = if expectation.each {
                if expectation.entries.is_empty() {
                    self.crossed_value(file, "each", &expectation.value, &scope, false)
                        .map(|v| v.held())
                } else {
                    self.each_entries(file, label, &expectation.entries, &scope)
                }
            } else if expectation.every {
                // One measurement, of the one nearest failing, whose key
                // the measurement records apart (`ledare.Every`).
                self.crossed_value(file, "worst", &expectation.value, &scope, false)
                    .map(|v| v.held())
            } else if expectation.sum {
                // One measurement, of the figures' sum.
                self.crossed_value(file, "sum", &expectation.value, &scope, false)
                    .map(|v| v.held())
            } else if let Some(over) = expectation.over.as_option()
                && let Some(word) = ordered_reduction(expectation)
            {
                // One measurement a group of the test's conditions.
                self.reduced_over(
                    word,
                    &expectation.value,
                    &scope,
                    test,
                    test_axes.as_ref(),
                    &derived_reach,
                    over,
                    expectation.per.as_option(),
                    at(&expectation.place),
                    false,
                )
                .and_then(|(valued, _)| {
                    let unit = self.reduced_unit(word, &expectation.value, &valued)?;
                    Some((unit.clone(), vec![(None, unit, valued.reduced())]))
                })
            } else if let Some(word) = ordered_reduction(expectation) {
                self.crossed_value(file, word, &expectation.value, &scope, false)
                    .and_then(|valued| {
                        let unit = self.reduced_unit(word, &expectation.value, &valued)?;
                        Some((unit.clone(), vec![(None, unit, valued.reduced())]))
                    })
            } else {
                self.value(file, &expectation.value, &scope)
            };
            if let Some(holds) = expectation.holds.as_option() {
                self.holds(label, holds, valued.as_ref());
            }
            let value = valued.map(|(unit, _)| unit);
            // A bound, of its value's dimension, which it gives where it
            // checks so, and none where it doesn't.
            let same = |checker: &mut Self, limit: &Expression, what: &str| {
                let bound = checker.limit(file, limit, &scope)?;
                if let Some(value) = &value
                    && !quantity::same_dimension(value, &bound.unit).unwrap_or(false)
                {
                    let unit = &bound.unit;
                    // A value in dB and a linear one, which no comparison
                    // relates, say what converts them.
                    let why = bounds::decibels_apart(value, unit).unwrap_or_else(|| {
                        "hold a figure to a limit of its own dimension".to_string()
                    });
                    checker.error(
                        file,
                        at(&limit.place),
                        format!(
                            "{label}'s value is in {value} and its {what} in {unit}, two dimensions: {why}"
                        ),
                    );
                    return None;
                }
                Some(bound)
            };
            // The unit that its limit is typed in, its first bound's.
            let mut first = None;
            match &expectation.limit {
                // Checked above (`condition`).
                Some(expectation::Limit::IsTrue(_)) => {}
                Some(expectation::Limit::AtLeast(limit))
                | Some(expectation::Limit::AtMost(limit)) => {
                    first = same(self, limit, "limit").map(|bound| bound.unit);
                }
                Some(expectation::Limit::Between(range)) => {
                    let low = same(self, &range.low, "lower bound");
                    first = low.as_ref().map(|bound| bound.unit.clone());
                    let high = same(self, &range.high, "upper bound");
                    if let (Some(low), Some(high)) = (low, high)
                        && low.exact
                        && high.exact
                        && let Err(why) = bounds::between_units(label, &low.unit, &high.unit)
                    {
                        self.error(file, at(&range.high.place), why.to_string());
                    }
                }
                Some(expectation::Limit::Within(tolerance)) => {
                    let target = same(self, &tolerance.target, "target");
                    first = target.as_ref().map(|bound| bound.unit.clone());
                    // A model without a band's kind, the structure refuses.
                    if let Some((band, by_expression)) = crate::band(tolerance) {
                        let by = self.limit(file, by_expression, &scope);
                        // A value that takes no band leaves its band
                        // unchecked, as it holds none.
                        let mut takes = true;
                        if let Some(value) = &value
                            && let Err(why) = bounds::band_value_unit(label, value)
                        {
                            // At the value, or at the label of each({...})'s.
                            let place = expectation
                                .value
                                .as_option()
                                .map_or(&*expectation.place, |found| &*found.place);
                            self.error(file, at(place), why.to_string());
                            takes = false;
                        }
                        if let Some(target) = target.as_ref().filter(|_| takes) {
                            self.band(
                                file,
                                label,
                                target,
                                (band, by.as_ref()),
                                (at(&tolerance.target.place), at(&by_expression.place)),
                            );
                        }
                    }
                }
                None => self.error(
                    file,
                    at(&expectation.place),
                    format!("{label} has no limit"),
                ),
            }
            // A label is recorded in one unit: expectations that share one
            // that the checker knows are typed in one, however a file spells
            // them (decisions/specs.md, "A label is recorded in one unit,
            // ..."), of the first typing, which the run records
            // (`TypedLimits`), never of a retyping of an axis or a table.
            let first_typing = self.choice.units.is_empty() && self.choice.cases.is_empty();
            if let Some(unit) = first.filter(|_| first_typing) {
                for known in self.labels_known(expectation).unwrap_or_default() {
                    match typed.iter().find(|(seen, _)| *seen == known) {
                        Some((_, other)) if *other != unit => self.error(
                            file,
                            at(&expectation.place),
                            format!(
                                "{known} labels expectations of test {} whose limits are typed in {other} and in {unit}: a label is recorded in one unit, so state their limits in one, or give each a label of its own",
                                test.name
                            ),
                        ),
                        Some(_) => {}
                        None => typed.push((known, unit.clone())),
                    }
                }
                self.typed.insert((test.name.clone(), position), unit);
            }
            // Its value and its bounds are operands of one comparison: what
            // reads a reduction over conditions' result reads nothing that
            // varies over an axis that it collapsed.
            if let Some(axes) = &test_axes
                && (value.is_some() || !expectation.over.is_set())
            {
                self.compared(test, axes, &derived_reach, expectation);
            }
            if let Some(conditions) = &conditions {
                for read in self.take_reads() {
                    self.swept_where_read(test, &read, conditions);
                }
            }
            // A check before layout leaves a test that reads the drawn
            // cell's size to the check after layout whole, so a test that
            // reads it measures nothing that the check before layout would
            // lose with it.
            if !test.measures.is_empty() && expectation_reads_layout_size(test, expectation) {
                let label = &expectation.label;
                self.error(
                    file,
                    at(&expectation.place),
                    format!(
                        "{label} reads the drawn cell's size, layout().area or layout().width, in test {}, which measures {}: give the size a test of its own, without measures, which the check before layout leaves to the check after layout whole",
                        test.name,
                        listed(&test.measures.iter().map(|m| m.name.as_str()).collect::<Vec<_>>())
                    ),
                );
            }
        }
        let read = read_derived.borrow();
        for (index, entry) in test.derived.iter().enumerate() {
            if !read.contains(&index) {
                self.error(
                    file,
                    at(&entry.place),
                    format!(
                        "the derived value {} of test {} is read nowhere: read it, or remove it",
                        entry.name, test.name
                    ),
                );
            }
        }
    }

    /// The axes that each name that `expressions` read varies over and
    /// those that it collapsed, of `test`, whose conditions have `axes` and
    /// whose derived values above have `derived`, with where each name
    /// stands and how it is written.
    fn operands(
        &self,
        test: &Test,
        axes: &TestAxes,
        derived: &[Reach],
        expressions: &[&Expression],
    ) -> Vec<(Reach, Option<At>, String)> {
        let Some(facts) = self.formulas.get(&File::Spec) else {
            return Vec::new();
        };
        let scope = axes::Scope {
            axes,
            formulas: &facts.formulas,
            test,
            derived,
        };
        let mut found = Vec::new();
        for expression in expressions {
            let Ok(converted) = crate::expression::tree(expression, true) else {
                continue;
            };
            for (path, location) in converted.names() {
                found.push((
                    scope.name(path),
                    crate::expression::at(expression, location),
                    crate::expression::shown(path),
                ));
            }
        }
        found
    }

    /// The labels that `expectation`'s measurements have, where they are
    /// known before a run: its own; of `each(...)`, its label with each key
    /// in its `{}`, the keys of the dict that it writes, or of a dict by key
    /// that its value or a bound reads, whose keys are the collection's,
    /// as a limit of each key's own is; none of an `each(...)` over keys
    /// that only its measurements know.
    fn labels_known(&self, expectation: &Expectation) -> Option<Vec<String>> {
        let label = &expectation.label;
        if !expectation.each {
            return Some(vec![label.clone()]);
        }
        let keys: Vec<String> = if expectation.entries.is_empty() {
            let facts = self.formulas.get(&File::Spec)?;
            let mut read: Vec<&Expression> = expectation.value.as_option().into_iter().collect();
            read.extend(axes::bounds(expectation));
            read.into_iter().find_map(|expression| {
                let converted = crate::expression::tree(expression, true).ok()?;
                converted
                    .names()
                    .into_iter()
                    .find_map(|(path, _)| match path {
                        [name] => facts.formulas.keys(name),
                        _ => None,
                    })
            })?
        } else {
            expectation
                .entries
                .iter()
                .map(|entry| entry.name.clone())
                .collect()
        };
        Some(
            keys.iter()
                .map(|key| bounds::keyed_label(label, key))
                .collect(),
        )
    }

    /// That no operand of `operands`, read together at `place`, varies over
    /// an axis that a reduction over conditions among them collapsed: what
    /// reads a reduction's result reads it at the groups that the
    /// reduction keeps, where what varies over a collapsed axis has no one
    /// value (proposals/done/spec_reductions.md, "Rules", "An expression's
    /// axes").
    fn uncollapsed(&mut self, place: Option<At>, operands: &[(Reach, Option<At>, String)]) -> bool {
        let mut held = true;
        let mut collapsed = BTreeSet::new();
        for (reach, _, _) in operands {
            collapsed.extend(reach.collapsed.iter().cloned());
        }
        for (reach, found, shown) in operands {
            let crossed: Vec<&String> = reach.varies.intersection(&collapsed).collect();
            if crossed.is_empty() {
                continue;
            }
            held = false;
            self.error(
                File::Spec,
                found.or(place),
                format!(
                    "{shown} varies over {}, which a reduction over conditions read beside it collapsed: what reads a reduction's result reads nothing that varies over an axis that it collapsed, itself or through a formula or a derived value, as the result has one value across that axis",
                    listed(&crossed)
                ),
            );
        }
        held
    }

    /// That `expectation`'s value and its limit's bounds, of `test` whose
    /// conditions have `axes`, read as one comparison, vary over no axis
    /// that a reduction over conditions that one of them reads collapsed:
    /// of a value that is a reduction over conditions, the reduction as one
    /// operand of the axes that it keeps, its argument held apart.
    fn compared(
        &mut self,
        test: &Test,
        axes: &TestAxes,
        derived: &[Reach],
        expectation: &Expectation,
    ) {
        let mut operands = Vec::new();
        match (expectation.over.as_option(), self.formulas.get(&File::Spec)) {
            (Some(_), Some(facts)) => {
                let scope = axes::Scope {
                    axes,
                    formulas: &facts.formulas,
                    test,
                    derived,
                };
                let value = Expectation {
                    limit: None,
                    ..expectation.clone()
                };
                operands.push((
                    scope.expectation(&value),
                    at(&expectation.place),
                    format!("{}'s value", expectation.label),
                ));
            }
            (Some(_), None) => {}
            (None, _) => {
                let mut values: Vec<&Expression> =
                    expectation.value.as_option().into_iter().collect();
                values.extend(
                    expectation
                        .entries
                        .iter()
                        .filter_map(|e| e.value.as_option()),
                );
                operands.extend(self.operands(test, axes, derived, &values));
            }
        }
        let bounds = axes::bounds(expectation);
        operands.extend(self.operands(test, axes, derived, &bounds));
        self.uncollapsed(at(&expectation.place), &operands);
    }

    /// The unit of `word`'s reduction of `expression`, a figure in
    /// `valued`'s unit: of `peak_to_peak` its differences'
    /// (`quantity::difference_unit`, `K` of `degC`, `dB` of a level), of
    /// `greatest_to_least_ratio` its ratio's (`RatioOf`), a number's of
    /// numbers, refused at the expression of a figure that it takes no ratio
    /// of; else its own.
    fn reduced_unit(
        &mut self,
        word: &str,
        expression: &Expression,
        valued: &Valued,
    ) -> Option<String> {
        let unit = valued.unit.clone();
        match word {
            "peak_to_peak" => Some(quantity::difference_unit(&unit).unwrap_or(unit)),
            GREATEST_TO_LEAST_RATIO if valued.number() => Some(unit),
            GREATEST_TO_LEAST_RATIO => {
                match RatioOf::of(Some(&unit)).and_then(|of| of.unit(&unit)) {
                    Ok(unit) => Some(unit),
                    Err(why) => {
                        self.error(File::Spec, At::of(&expression.place), why);
                        None
                    }
                }
            }
            _ => Some(unit),
        }
    }

    /// The unit of the figure that `word`, `greatest`, `least`,
    /// `peak_to_peak` or `greatest_to_least_ratio`, reduces over the
    /// conditions of `test`, `expression`,
    /// in `scope`, of `over` and `per`, at `place`, and of a reduction of
    /// each sample the population's measure: a figure at each condition,
    /// typed as a derived value's is, of no path across a collection, no
    /// statistic of Monte Carlo samples or of a gradient's cases; or, of a
    /// derived value (`in_derived`), a figure of each sample of one
    /// population of Monte Carlo samples, of no other measure of its test,
    /// which a statistic reads (proposals/done/spec_reductions.md, step 6); in a
    /// test whose conditions have `axes`, of which every product sweeps
    /// each of the block's own, and of which its argument varies over one
    /// or more, each named once, in `over` or in `per`, and no other; else
    /// none, each error a diagnostic.
    #[allow(clippy::too_many_arguments)]
    fn reduced_over(
        &mut self,
        word: &str,
        expression: &Expression,
        scope: &Scope,
        test: &Test,
        axes: Option<&TestAxes>,
        derived: &[Reach],
        over: &AxisNames,
        per: Option<&AxisNames>,
        place: Option<At>,
        in_derived: bool,
    ) -> Option<(Valued, Option<String>)> {
        let file = File::Spec;
        // A path across a collection is typed as each element's figure, so
        // that one is refused in the words of a reduction over conditions,
        // which reduces one figure at each condition; and a population of
        // Monte Carlo samples as each sample's, which it reduces of each.
        self.crossable.set(true);
        self.crossings.borrow_mut().clear();
        *self.sampled.borrow_mut() = Some(Vec::new());
        let valued = self.estimated_value(file, expression, scope, true);
        self.crossable.set(false);
        let sampled = self.sampled.borrow_mut().take().unwrap_or_default();
        let crossings = std::mem::take(&mut *self.crossings.borrow_mut());
        if let Some(path) = crossings.first() {
            self.error(
                file,
                At::of(&expression.place),
                format!(
                    "{word}(...) over the test's conditions reduces one figure at each condition, and {path} reads across a collection: reduce the collection first, in a derived value, as kick := greatest({path}), and reduce that over the conditions, one reduction an expression"
                ),
            );
            return None;
        }
        if let Some((population, read)) = population_read(test, expression) {
            let why = match population {
                Population::MonteCarlo => format!(
                    "a statistic of Monte Carlo samples, an estimate, which nothing reduces: reduce each sample's figure over the conditions in a derived value, as drift := {word}(offsets.offset, over = ...), and hold a statistic of that, sigma(drift)"
                ),
                Population::Gradients => "a statistic of the gradients' cases, which a reduction over conditions doesn't reduce: hold the sensitivity at each condition apart".to_string(),
            };
            self.error(
                file,
                read.or_else(|| At::of(&expression.place)),
                format!("{word}(...) over the test's conditions reduces one figure at each condition, and this reads {why}"),
            );
            return None;
        }
        // Of each sample: of one population, and no other measure of its
        // test, as a statistic's argument reads, in a derived value, which
        // a statistic reads.
        let population = match sampled.as_slice() {
            [] => None,
            [one] => Some(one.clone()),
            [first, second, ..] => {
                self.error(
                    file,
                    At::of(&expression.place).or(place),
                    format!(
                        "{word}(...) over the test's conditions of each Monte Carlo sample reads the figures of one population, and {first} and {second} are two"
                    ),
                );
                return None;
            }
        };
        if let Some(population) = &population {
            if let Ok(converted) = crate::expression::tree(expression, true) {
                for (path, location) in converted.names() {
                    // Itself or through the derived values that it reads
                    // (proposals/done/spec_reductions.md, "Rules", "Its
                    // argument": it reads that measure alone).
                    let other = match other_measure(test, &path[0], population) {
                        Some(other) if other == path[0] => format!("{other} is another"),
                        Some(other) => format!("{} reads {other}, another", path[0]),
                        None => continue,
                    };
                    self.error(
                        file,
                        crate::expression::at(expression, location),
                        format!(
                            "{word}(...) over the test's conditions of each sample of {population} reads that population's figures and no other measure of its test, itself or through a derived value, as a statistic does, and {other}"
                        ),
                    );
                    return None;
                }
            }
            if !in_derived {
                self.error(
                    file,
                    At::of(&expression.place).or(place),
                    format!(
                        "{word}(...) over the test's conditions of a figure of {population}, a population of Monte Carlo samples, is a value of each sample, which a statistic reads: derive it, as drift := {word}(...), and hold a statistic of it, as 3 * sigma(drift), one reduction an expression"
                    ),
                );
                return None;
            }
        }
        let valued = valued?;
        // A peak-to-peak of values in dB, of levels or of a compound unit
        // with a logarithmic part (`bounds::reduction_unit`).
        if let Err(why) = bounds::reduction_unit(word, &valued.unit) {
            self.error(file, At::of(&expression.place).or(place), why.to_string());
            return None;
        }
        // Where the conditions don't expand, a diagnostic says why.
        let axes = axes?;
        if !axes.partial.is_empty() {
            self.error(
                file,
                place,
                format!(
                    "test {}'s products of conditions sweep {} in some and not in others, and a test in which only some products sweep an axis of the block's own holds no reduction over conditions: sweep it in every product, or give the others a test of their own",
                    test.name,
                    listed(&axes.partial)
                ),
            );
            return None;
        }
        let operands = self.operands(test, axes, derived, &[expression]);
        if !self.uncollapsed(place, &operands) {
            return None;
        }
        let mut argument = Reach::default();
        for (reach, _, _) in &operands {
            argument.join(reach);
        }
        let varies: Vec<&String> = axes
            .axes
            .iter()
            .filter(|axis| argument.varies.contains(*axis))
            .collect();
        if varies.is_empty() {
            self.error(
                file,
                At::of(&expression.place).or(place),
                format!(
                    "{word}(...) over the test's conditions reduces a figure that varies over them, and this varies over none of test {}'s axes{}: a value that varies over no condition has no axis to name",
                    test.name,
                    if axes.axes.is_empty() {
                        String::new()
                    } else {
                        format!(", {}", listed(&axes.axes))
                    }
                ),
            );
            return None;
        }
        let mut named: Vec<String> = Vec::new();
        let mut ok = true;
        for (keyword, written) in [("over", Some(over)), ("per", per)] {
            let Some(written) = written else {
                continue;
            };
            let names: Vec<(String, Option<At>)> = match written.formula.as_option() {
                Some(formula) => {
                    let listed_names = self
                        .formulas
                        .get(&file)
                        .and_then(|facts| facts.formulas.axes(&formula.name));
                    match listed_names {
                        Some(names) => names
                            .into_iter()
                            .map(|name| (name, at(&formula.place)))
                            .collect(),
                        None => {
                            self.error(
                                file,
                                at(&formula.place),
                                format!(
                                    "{} is no formula of a list of axes' names, which {keyword} reads by its name, as kept = [\"corner\", \"temperature\"]",
                                    formula.name
                                ),
                            );
                            ok = false;
                            continue;
                        }
                    }
                }
                None => written
                    .names
                    .iter()
                    .map(|name| (name.name.clone(), at(&name.place)))
                    .collect(),
            };
            for (name, found) in names {
                let quoted = crate::print::quote(&name);
                if named.contains(&name) {
                    self.error(
                        file,
                        found.or(place),
                        format!(
                            "{quoted} is named twice: over and per name each axis that {word}(...)'s argument varies over once, in one of them"
                        ),
                    );
                    ok = false;
                    continue;
                }
                named.push(name.clone());
                // A column of points is no axis, but the test's own axis of
                // its name is, as `supply` of supplies(...) beside a column
                // named `supply`: the axis first.
                if !axes.axes.contains(&name)
                    && let Some(axis) = axes.assigned.get(&name)
                    && *axis != name
                {
                    self.error(
                        file,
                        found.or(place),
                        format!(
                            "{quoted} is a column of the points axis {q_axis}, which is read and is no axis: name the axis, {q_axis}",
                            q_axis = crate::print::quote(axis)
                        ),
                    );
                    ok = false;
                    continue;
                }
                if !argument.varies.contains(&name) {
                    let message = if axes.axes.contains(&name) {
                        format!(
                            "{word}(...)'s argument doesn't vary over {quoted}: over and per name the axes that it varies over, {}",
                            listed(&varies)
                        )
                    } else {
                        format!(
                            "test {}'s conditions have no axis {quoted}: over and per name the axes that {word}(...)'s argument varies over, {}",
                            test.name,
                            listed(&varies)
                        )
                    };
                    self.error(file, found.or(place), message);
                    ok = false;
                }
            }
        }
        let missing: Vec<&String> = varies
            .iter()
            .copied()
            .filter(|axis| !named.contains(axis))
            .collect();
        if ok && !missing.is_empty() {
            self.error(
                file,
                At::of(&expression.place).or(place),
                format!(
                    "{word}(...)'s argument varies over {}, which neither over nor per names: name each axis that it varies over in one of them, those that it collapses in over and those that it keeps in per",
                    listed(&missing)
                ),
            );
            ok = false;
        }
        ok.then_some((valued, population))
    }

    /// That `read`, of a derived value or an expectation of `test`, whose
    /// conditions are `conditions`, reads an axis that each condition at
    /// which it is read assigns, and, of a table's key, values that the
    /// table has cases of (`table_keys`): each refused where it is read.
    fn swept_where_read(&mut self, test: &Test, read: &AxisRead, conditions: &Expanded) {
        self.table_keys(&test.name, read, conditions, None);
        if lacks(conditions, &allowed(&read.guards), &read.axis) {
            let message = format!(
                "{} reads an axis of the block's own that test {}'s conditions don't sweep, which they do as sweep({}, ...)",
                read.reader(),
                test.name,
                crate::print::quote(&read.axis)
            );
            self.error(read.file, read.at, message);
        }
    }

    /// That `read`, of `test`, by a table's key, has a case of each value
    /// that the test's conditions, `conditions`, sweep its axis to where
    /// they read it, each in `1`, and is never a column assigned by
    /// `points(...)` there: a value that it has no case of, or a column,
    /// refused where it is read, or at the measure `measured`, whose
    /// instance reads it. A case of a value that the test doesn't sweep the
    /// axis to is one that the test doesn't read, and so is what that case
    /// reads: a read in a table's case is held to the conditions that
    /// choose the case alone.
    fn table_keys(
        &mut self,
        test: &str,
        read: &AxisRead,
        conditions: &Expanded,
        measured: Option<&crate::model::Reference>,
    ) {
        let Some(keys) = &read.keys else {
            return;
        };
        let table = read.via.as_deref().unwrap_or("the table");
        let (file, place) = match measured {
            Some(measure) => (self.spec_file, at(&measure.place)),
            None => (read.file, read.at),
        };
        let Some(reached) = reached(conditions, &allowed(&read.guards), &read.axis) else {
            return;
        };
        if let Some(points_name) = &reached.points {
            self.error(
                file,
                place,
                format!(
                    "{table}, a table of {}, is read by {} {test}, whose conditions assign {} as a column of points({}, ...): a table's key is an axis swept with sweep(...), not a column of points",
                    read.axis,
                    self.entry(),
                    read.axis,
                    crate::print::quote(points_name)
                ),
            );
            return;
        }
        let shown = |values: &[f64]| {
            listed(
                &values
                    .iter()
                    .map(|value| value.to_string())
                    .collect::<Vec<_>>(),
            )
        };
        let missing: Vec<f64> = reached
            .values
            .iter()
            .copied()
            .filter(|value| !keys.contains(value))
            .collect();
        if !missing.is_empty() {
            self.error(
                file,
                place,
                format!(
                    "{table}, a table of {}, has no case of {}, to which {} {test}'s conditions sweep it: a table has a case of each value of its axis, and no default",
                    read.axis,
                    shown(&missing),
                    self.entry()
                ),
            );
        }
    }

    /// The axes and `points` columns of the block's own that every condition
    /// of `expanded`, test `test`'s conditions, assigns, of a sum those that
    /// each of its products assigns; each that a condition would assign
    /// twice, in two factors of a product, refused at its second assignment,
    /// as a condition has one value of it, which conditions.py's `resolve`
    /// would take the second's of.
    fn swept_once(&mut self, test: &str, expanded: &Expanded) -> BTreeSet<String> {
        let mut everywhere: Option<BTreeSet<String>> = None;
        for product in &expanded.products {
            // What every condition of the product assigns, and what one may
            // (mapped to whether any assignment came from `points`), whose
            // second assignment in another factor is refused.
            let mut swept = BTreeSet::new();
            let mut any: BTreeMap<String, bool> = BTreeMap::new();
            for factor in product {
                let (every, axes) = match factor {
                    Factor::Axis(found) => (BTreeSet::new(), vec![found]),
                    Factor::Sum(sum) => (self.swept_once(test, sum), sum.axes()),
                };
                let mut here: BTreeMap<String, bool> = BTreeMap::new();
                for found in axes {
                    let entries: Vec<(&str, Option<At>, bool)> = match &found.kind {
                        Some(axis::Kind::Sweep(sweep)) => {
                            vec![(sweep.name.name.as_str(), at(&sweep.name.place), false)]
                        }
                        Some(axis::Kind::Points(points)) => points
                            .columns
                            .iter()
                            .map(|col| (col.name.as_str(), at(&col.place), true))
                            .collect(),
                        _ => continue,
                    };
                    for (name, place, from_points) in entries {
                        if let Some(&earlier_points) = any.get(name) {
                            let message = if earlier_points || from_points {
                                format!(
                                    "{} {test}'s conditions assign {name} twice, and a condition has one value of it: assign it once",
                                    self.entry()
                                )
                            } else {
                                format!(
                                    "{} {test}'s conditions sweep {name} twice, and a condition has one value of it: sweep it once",
                                    self.entry()
                                )
                            };
                            self.error(self.spec_file, place, message);
                        }
                        if matches!(factor, Factor::Axis(_)) {
                            swept.insert(name.to_string());
                        }
                        here.entry(name.to_string())
                            .and_modify(|p| *p |= from_points)
                            .or_insert(from_points);
                    }
                }
                for (name, from_points) in here {
                    any.entry(name)
                        .and_modify(|p| *p |= from_points)
                        .or_insert(from_points);
                }
                swept.extend(every);
            }
            everywhere = Some(match everywhere {
                None => swept,
                Some(before) => before.intersection(&swept).cloned().collect(),
            });
        }
        everywhere.unwrap_or_default()
    }

    /// That a measure of `test`, `shown` as its file writes it, at `place`,
    /// of `instance`, reads no axis of the block's own that a condition of
    /// the test's, `conditions`, at which it reads it lacks, through its
    /// instance in the bench: each refused at the measure, saying where the
    /// bench reads it, as its instance has no value of it at that condition.
    /// A test is a look's query where the checker types a look's.
    fn unswept_measure(
        &mut self,
        test: &str,
        shown: &str,
        place: Option<At>,
        instance: &InstanceFacts,
        conditions: &Expanded,
    ) {
        let mut refused = BTreeSet::new();
        for read in &instance.axes {
            if !lacks(conditions, &allowed(&read.guards), &read.axis)
                || !refused.insert(read.axis.clone())
            {
                continue;
            }
            self.error(
                self.spec_file,
                place,
                format!(
                    "{} {test} measures {shown}, which reads {} at {}, and its conditions don't sweep {}: sweep it in them, as sweep({}, ...), or measure an instance that reads none",
                    self.entry(),
                    read.reader(),
                    read.where_in(),
                    read.axis,
                    crate::print::quote(&read.axis)
                ),
            );
        }
    }

    /// What `label`'s limit holds, `holds`, a value's name of `ledare.Holds`
    /// but its unset one, of the values that it holds, `valued`, each
    /// member's key, unit and kind, where they check: each held to the
    /// guideline, named as the core names it, by its key in the label of a
    /// member of `each({...})`, as the one definition of a statistic's
    /// arithmetic says, for the checker and the core alike
    /// (`arithmetic::holds`), a guideline on resistors' size by an
    /// arithmetic spread alone and one on a supply's wiring by a value in V,
    /// as the expectation core holds them when it records one, which refuses
    /// what else it can't hold (decisions/signoff.md, "A guideline of the
    /// PDK's that only a limit of the block's spec can hold ..."); the first
    /// that can't is refused. A member of a collection across which `each`
    /// reads is named by the label alone, as only the run knows its keys.
    fn holds(&mut self, label: &str, holds: &Reference, valued: Option<&Held>) {
        let file = File::Spec;
        let names: Vec<&str> = self
            .schema
            .pool
            .enum_by_name(HOLDS)
            .map(|found| {
                found
                    .values()
                    .iter()
                    .filter(|value| value.number() != 0)
                    .map(|value| value.name())
                    .collect()
            })
            .unwrap_or_default();
        if !names.contains(&holds.name.as_str()) {
            self.error(
                file,
                at(&holds.place),
                format!(
                    "{} is no guideline that a limit holds: they are {}",
                    crate::print::quote(&holds.name),
                    listed(&names)
                ),
            );
            return;
        }
        let Some((_, members)) = valued else {
            return;
        };
        for (key, unit, operand) in members {
            let named = match key {
                Some(key) => bounds::keyed_label(label, key),
                None => label.to_string(),
            };
            if let Err(why) = arithmetic::holds(&named, &holds.name, *operand, unit) {
                self.error(file, at(&holds.place), why);
                return;
            }
        }
    }

    /// `axis`, of `file`, a test's or a formula's: its corners named as
    /// conditions.py names them, its supplies above 0; a formula of
    /// conditions that it names is expanded where its product is.
    fn axis(&mut self, file: File, axis: &crate::model::Axis) {
        match &axis.kind {
            Some(axis::Kind::Corners(names)) | Some(axis::Kind::PassiveCorners(names)) => {
                let known = if matches!(axis.kind, Some(axis::Kind::Corners(_))) {
                    CORNERS
                } else {
                    PASSIVE_CORNERS
                };
                for name in &names.names {
                    if !known.contains(&name.name.as_str()) {
                        self.error(
                            file,
                            at(&name.place),
                            format!(
                                "{} is no corner: they are {}",
                                crate::print::quote(&name.name),
                                listed(known)
                            ),
                        );
                    }
                }
            }
            Some(axis::Kind::Supplies(numbers)) => {
                if let Some(value) = numbers.values.iter().find(|value| **value <= 0.0) {
                    self.error(
                        file,
                        at(&axis.place),
                        format!("a supply is a fraction of the nominal one, above 0, not {value}"),
                    );
                }
            }
            // Checked once where it is written, by `sweeps`.
            Some(axis::Kind::Sweep(_))
            | Some(axis::Kind::Points(_))
            | Some(axis::Kind::Temperatures(_))
            | Some(axis::Kind::Formula(_))
            | None => {}
        }
    }
}

/// The first measure of `test` other than `population` that the name
/// `root` is or reads, through the derived values that it reads; none
/// where it reads none.
fn other_measure(test: &Test, root: &str, population: &str) -> Option<String> {
    let mut stack = vec![root.to_string()];
    let mut seen = BTreeSet::new();
    while let Some(name) = stack.pop() {
        if test.measures.iter().any(|m| m.name == name) {
            if name != population {
                return Some(name);
            }
            continue;
        }
        let Some(index) = test.derived.iter().position(|d| d.name == name) else {
            continue;
        };
        if !seen.insert(index) {
            continue;
        }
        if let Some(value) = test.derived[index].value.as_option()
            && let Ok(converted) = crate::expression::tree(value, true)
        {
            for (path, _) in converted.names().into_iter().rev() {
                stack.push(path[0].clone());
            }
        }
    }
    None
}

/// The population whose statistic `expression`, of `test`, reads, itself
/// or through the derived values that it reads, with where it reads the
/// first, if it reads one.
fn population_read(test: &Test, expression: &Expression) -> Option<(Population, Option<At>)> {
    let mut stack = vec![expression];
    let mut seen = BTreeSet::new();
    while let Some(next) = stack.pop() {
        let Ok(converted) = crate::expression::tree(next, true) else {
            continue;
        };
        if let Some(read) = converted.statistics.first() {
            return Some((read.statistic.population, read.at));
        }
        for (path, _) in converted.names() {
            if test.measures.iter().any(|m| m.name == path[0]) {
                continue;
            }
            if let Some(index) = test.derived.iter().position(|d| d.name == path[0])
                && seen.insert(index)
                && let Some(value) = test.derived[index].value.as_option()
            {
                stack.push(value);
            }
        }
    }
    None
}

/// Each power of `tree` whose exponent reads a name of `formulas`, by its
/// base and where its exponent reads the first: the evaluator reads a
/// dimensioned base's constant exponent exactly, as the fraction that its
/// written numbers make, which a formula's value isn't. Read without
/// recursing along the tree.
fn exponent_reads<'t>(
    tree: &'t quantity::evaluator::Expr<Location>,
    formulas: &BTreeSet<String>,
) -> Vec<(&'t quantity::evaluator::Expr<Location>, Location)> {
    let mut found = Vec::new();
    if formulas.is_empty() {
        return found;
    }
    let mut stack = vec![tree];
    while let Some(expr) = stack.pop() {
        match &expr.node {
            Node::Binary(op, left, right) => {
                if *op == Binary::Power
                    && let Some((_, location)) = expression::names(right)
                        .into_iter()
                        .find(|(path, _)| formulas.contains(&path[0]))
                {
                    found.push((&**left, *location));
                }
                stack.push(left);
                stack.push(right);
            }
            Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
            Node::Call(_, args) => stack.extend(args.iter()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
    found
}

/// The reads of tables' keys among `reads`, as the formula that reads
/// them reads them through it (`TableRead`), each under the guards that it
/// needs (`tidied`).
fn table_reads(reads: &[AxisRead]) -> Vec<TableRead> {
    let found = reads
        .iter()
        .filter_map(|read| {
            Some(TableRead {
                axis: read.axis.clone(),
                keys: read.keys.clone()?,
                table: read.via.clone()?,
                guards: read.guards.clone(),
            })
        })
        .collect();
    tidied(
        found,
        |a, b| a.table == b.table && a.axis == b.axis && a.keys == b.keys,
        |read| &read.guards,
        |read, guards| TableRead { guards, ..read },
    )
}

/// The axes of the block's own that `reads` read, as the formula that
/// reads them reads them through it, each where it reads it (`AxisUse`),
/// sorted by their names, each under the guards that it needs (`tidied`).
fn axis_uses(reads: &[AxisRead]) -> Vec<AxisUse> {
    let mut uses: Vec<AxisUse> = reads
        .iter()
        .map(|read| AxisUse {
            axis: read.axis.clone(),
            guards: read.guards.clone(),
        })
        .collect();
    tidy(&mut uses);
    uses
}

/// `uses` sorted by their axes' names, each under the guards that it needs
/// (`tidied`).
fn tidy(uses: &mut Vec<AxisUse>) {
    uses.sort_by(|a, b| a.axis.cmp(&b.axis));
    *uses = tidied(
        std::mem::take(uses),
        |a, b| a.axis == b.axis,
        |used| &used.guards,
        |used, guards| AxisUse { guards, ..used },
    );
}

/// `items`, reads that a formula keeps, each `same` read under the sets of
/// guards that it needs, in the order of its first: of two sets of one read,
/// one that allows every condition that the other allows kept alone (`covers`),
/// two that differ in one axis's keys alone joined, as their conditions
/// together are that axis's keys together (`joined`), and the rest kept, each
/// checked on its own, as a read in the cases of `(mode, profile)` at `(0, 0)`
/// and at `(1, 1)`, whose join would allow `(0, 1)` and `(1, 0)` too; so that
/// a formula reads each of a chain of tables over one axis once, not once for
/// each path through their cases.
fn tidied<T>(
    items: Vec<T>,
    same: impl Fn(&T, &T) -> bool,
    guards: impl Fn(&T) -> &[Guard],
    with: impl Fn(T, Vec<Guard>) -> T,
) -> Vec<T> {
    let mut kept: Vec<T> = Vec::with_capacity(items.len());
    for item in items {
        let mut item = item;
        // Where the read that joins earlier ones stands: at the first's.
        let mut place: Option<usize> = None;
        let mut absorbed = false;
        'scan: loop {
            for index in 0..kept.len() {
                if !same(&kept[index], &item) {
                    continue;
                }
                if covers(guards(&kept[index]), guards(&item)) {
                    absorbed = true;
                    break 'scan;
                }
                if let Some(both) = joined(guards(&kept[index]), guards(&item)) {
                    kept.remove(index);
                    item = with(item, both);
                    place = Some(place.map_or(index, |earlier| earlier.min(index)));
                    continue 'scan;
                }
            }
            break;
        }
        if !absorbed {
            let at = place.unwrap_or(kept.len()).min(kept.len());
            kept.insert(at, item);
        }
    }
    kept
}

/// `guards`, each axis's once, sorted by its name, and its keys sorted,
/// with `axis` held to `keys` too: its keys that both allow, where one of
/// `guards` is of `axis`; none where none is, as a read that stands there
/// is read at no condition.
fn narrowed(guards: &[Guard], axis: &str, keys: &[f64]) -> Option<Vec<Guard>> {
    let mut narrowed = guards.to_vec();
    match narrowed.binary_search_by(|guard| guard.axis.as_str().cmp(axis)) {
        Ok(index) => {
            narrowed[index].keys.retain(|key| keys.contains(key));
            if narrowed[index].keys.is_empty() {
                return None;
            }
        }
        Err(index) => {
            let mut keys = keys.to_vec();
            keys.sort_by(f64::total_cmp);
            keys.dedup();
            narrowed.insert(
                index,
                Guard {
                    axis: axis.to_string(),
                    keys,
                },
            );
        }
    }
    Some(narrowed)
}

/// Whether `wide` allows every condition that `narrow` does: each of its
/// guards' axes guarded in `narrow` too, to keys of its own.
fn covers(wide: &[Guard], narrow: &[Guard]) -> bool {
    wide.iter().all(|guard| {
        narrow.iter().any(|other| {
            other.axis == guard.axis && other.keys.iter().all(|key| guard.keys.contains(key))
        })
    })
}

/// The guards that allow the conditions of `a` and of `b` and no other,
/// where one allows the other's (`covers`) or they guard the same axes and
/// differ in one's keys alone; none where they don't.
fn joined(a: &[Guard], b: &[Guard]) -> Option<Vec<Guard>> {
    if covers(a, b) {
        return Some(a.to_vec());
    }
    if covers(b, a) {
        return Some(b.to_vec());
    }
    if a.len() != b.len() || a.iter().zip(b).any(|(x, y)| x.axis != y.axis) {
        return None;
    }
    let mut differing = a
        .iter()
        .zip(b)
        .enumerate()
        .filter(|(_, (x, y))| x.keys != y.keys);
    let (index, (x, y)) = differing.next()?;
    if differing.next().is_some() {
        return None;
    }
    let mut keys: Vec<f64> = x.keys.iter().chain(&y.keys).copied().collect();
    keys.sort_by(f64::total_cmp);
    keys.dedup();
    let mut both = a.to_vec();
    both[index].keys = keys;
    Some(both)
}

/// The reads of a table's cases, `cases`, each case's key and what it
/// reads, as the table's uses read them: each in its case, where the
/// table's key, `axis`, is the case's key (`Guard`), as the runner reads the
/// case that the key's value chooses and no other; a read whose guards then
/// allow no condition, as of a case of another key of a table over the same
/// axis, left out, as it is read at none.
fn in_cases(axis: &str, cases: Vec<(f64, Vec<AxisRead>)>) -> Vec<AxisRead> {
    let mut found: Vec<AxisRead> = Vec::new();
    for (key, reads) in cases {
        for read in reads {
            if let Some(guards) = narrowed(&read.guards, axis, &[key]) {
                found.push(AxisRead { guards, ..read });
            }
        }
    }
    found
}

/// Whether a condition of `expanded`, a test's conditions, stands in the
/// cases `guards`, each a table's axis and its key in `1`, as a read in
/// them stands there alone (`reached`).
pub(crate) fn reaches(expanded: &Expanded, guards: &[(String, f64)]) -> bool {
    let allowed: BTreeMap<&str, Vec<f64>> = guards
        .iter()
        .map(|(axis, key)| (axis.as_str(), vec![*key]))
        .collect();
    reached(expanded, &allowed, "").is_some()
}

/// What the guards of a read, `guards`, allow: of each axis that they
/// name, the values in `1` that its guard allows.
fn allowed(guards: &[Guard]) -> BTreeMap<&str, Vec<f64>> {
    guards
        .iter()
        .map(|guard| (guard.axis.as_str(), guard.keys.clone()))
        .collect()
}

/// The values in `1` that `sweep` sweeps its axis to, where each converts;
/// none where one doesn't.
fn values_in_one(sweep: &crate::model::Sweep) -> Option<Vec<f64>> {
    let values = values_of_one(sweep);
    (values.len() == sweep.values.len()).then_some(values)
}

/// Whether `found`, an axis of a test's conditions, has a condition that
/// `allowed` allows: a sweep of a guarded axis to a value that its guards
/// allow, or of a value that isn't in `1`, whose read a diagnostic refuses;
/// any other axis, which no guard names, or a column of `points(...)`,
/// whose read by a table's key a diagnostic refuses.
fn allows(found: &crate::model::Axis, allowed: &BTreeMap<&str, Vec<f64>>) -> bool {
    let Some(axis::Kind::Sweep(sweep)) = &found.kind else {
        return true;
    };
    let Some(keys) = allowed.get(sweep.name.name.as_str()) else {
        return true;
    };
    values_in_one(sweep).is_none_or(|values| values.iter().any(|value| keys.contains(value)))
}

/// Whether `found`, an axis of a test's conditions, assigns `name`: a
/// sweep of it, or a column of `points(...)`.
fn assigns(found: &crate::model::Axis, name: &str) -> bool {
    match &found.kind {
        Some(axis::Kind::Sweep(sweep)) => sweep.name.name == name,
        Some(axis::Kind::Points(points)) => points.columns.iter().any(|col| col.name == name),
        _ => false,
    }
}

/// Whether a condition of `expanded`, a test's conditions, that `allowed`
/// allows assigns no `name`, as a read of it that stands there has no
/// value of it: of a sum, whether one of its products has one; of a
/// product, whether each of its factors does, as a condition of a product
/// is one of each factor's, each assigning its own axes.
fn lacks(expanded: &Expanded, allowed: &BTreeMap<&str, Vec<f64>>, name: &str) -> bool {
    expanded.products.iter().any(|product| {
        product.iter().all(|factor| match factor {
            Factor::Axis(found) => allows(found, allowed) && !assigns(found, name),
            Factor::Sum(sum) => lacks(sum, allowed, name),
        })
    })
}

/// What a table's key that stands where `allowed` allows reads of `name`
/// at the conditions of `expanded`, a test's conditions, that `allowed`
/// allows, where one is.
struct Reached {
    /// The values in `1` that they sweep `name` to, each once, in their
    /// order, of those that `allowed` allows of `name` itself.
    values: Vec<f64>,
    /// The first `points(...)` axis whose column assigns `name` there.
    points: Option<String>,
}

/// What a table's key of `name` that stands where `allowed` allows reads
/// at the conditions of `expanded`, a test's conditions (`Reached`); none
/// where no condition is allowed, as such a read is read at none: of a
/// sum, its products' that are; of a product whose every factor has a
/// condition that is, theirs, as a condition of a product is one of each
/// factor's.
fn reached(expanded: &Expanded, allowed: &BTreeMap<&str, Vec<f64>>, name: &str) -> Option<Reached> {
    let mut found: Option<Reached> = None;
    'products: for product in &expanded.products {
        let mut values: Vec<f64> = Vec::new();
        let mut points: Option<String> = None;
        for factor in product {
            match factor {
                Factor::Axis(each) => {
                    if !allows(each, allowed) {
                        continue 'products;
                    }
                    match &each.kind {
                        Some(axis::Kind::Sweep(sweep)) if sweep.name.name == name => {
                            values.extend(values_of_one(sweep));
                        }
                        Some(axis::Kind::Points(assigned))
                            if assigned.columns.iter().any(|col| col.name == name) =>
                        {
                            points = points.or_else(|| Some(assigned.name.name.clone()));
                        }
                        _ => {}
                    }
                }
                Factor::Sum(sum) => match reached(sum, allowed, name) {
                    Some(more) => {
                        values.extend(more.values);
                        points = points.or(more.points);
                    }
                    None => continue 'products,
                },
            }
        }
        let held = found.get_or_insert(Reached {
            values: Vec::new(),
            points: None,
        });
        for value in values {
            let kept = allowed.get(name).is_none_or(|keys| keys.contains(&value));
            if kept && !held.values.contains(&value) {
                held.values.push(value);
            }
        }
        held.points = held.points.take().or(points);
    }
    found
}

/// The values in `1` that `sweep` sweeps its axis to, of those that
/// convert, in their order.
fn values_of_one(sweep: &crate::model::Sweep) -> Vec<f64> {
    sweep
        .values
        .iter()
        .filter_map(|value| {
            let (value, unit) = expression::written_quantity(value).ok()?;
            quantity::convert(value, &unit, "1").ok()
        })
        .collect()
}

pub(crate) fn kind(element: &Element) -> Option<ElementKind> {
    Some(match element.kind.as_ref()? {
        element::Kind::Dut(_) => ElementKind::Dut,
        element::Kind::VoltageSource(_) => ElementKind::VoltageSource,
        element::Kind::CurrentSource(_) => ElementKind::CurrentSource,
        element::Kind::Resistor(_) => ElementKind::Resistor,
        element::Kind::Capacitor(_) => ElementKind::Capacitor,
        element::Kind::Inductor(_) => ElementKind::Inductor,
        element::Kind::Driver(_) => ElementKind::Driver,
        element::Kind::Switch(_) => ElementKind::Switch,
        element::Kind::Vcvs(_) => ElementKind::Vcvs,
        element::Kind::Vccs(_) => ElementKind::Vccs,
    })
}

/// Where an argument's value stands, else its name.
fn argument_at(argument: &crate::model::Argument) -> Option<At> {
    let place = match &argument.value {
        Some(argument::Value::Expression(expression)) => &expression.place,
        Some(argument::Value::Reference(reference)) => &reference.place,
        Some(argument::Value::References(references)) => &references.place,
        Some(argument::Value::Flag(flag)) => &flag.place,
        Some(argument::Value::Expressions(expressions)) => &expressions.place,
        Some(argument::Value::SourcesFor(sf)) => &sf.place,
        None => &argument.place,
    };
    at(place)
}
