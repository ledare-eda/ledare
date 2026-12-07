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
//! - each fixture's geometry, resolved with its elements' pins and the ports of
//!   the block under test: every element is placed with every pin connected,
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
//!   name in the spec of one dimension and one kind with every other, and
//!   none a level of a ratio alone, `dB`, of no dimension to type a read
//!   in; every expression that reads it, `condition()["iin"]`, through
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

use quantity::evaluator::{
    Binary, Checked, Expr, Node, Unary, Value, check as check_units, evaluate,
};
use quantity_from_python::Location;

use crate::diagnostic::{At, Diagnostic, File, listed};
use crate::elements::{self, SWITCH_VALUES};
use crate::estimates::{Operand, analysis};
use crate::expression::{
    self, CONDITION, LAYOUT, PARAMETERS, PDK, PROCESS, Population, REQUIREMENTS, Read, SCHEMATIC,
    axis_of,
};
use crate::formulas::{Expanded, Factor, Formulas};
use crate::model::{
    Bench, Binding, Element, Expectation, Expression, Fixture, FixtureUse, Formula, Instance,
    Keyed, Reference, Source, Spec, Table, Test, argument, axis, element, expectation, formula,
    measure, source,
};
use crate::names::RENAMED;
use crate::roles::{Binds, ElementKind, Role, chained_input, driver_child};
use crate::schema::{
    Across, FieldType, Integer, Schema, Typed, field_names, field_type, is_required,
    read_condition, read_list, read_path,
};
use crate::structure;
use crate::transient;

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
        Some(expectation::Limit::Within(tolerance))
        | Some(expectation::Limit::WithinRelative(tolerance)) => {
            all.extend(tolerance.target.as_option());
            all.extend(tolerance.tolerance.as_option());
        }
        Some(expectation::Limit::IsTrue(_)) | None => {}
    }
    all
}

/// Whether `found` reads the size of the drawn cell, `layout().area` or
/// `layout().width` (`LAYOUT_SIZE`), as its expressions convert; an
/// expression that doesn't convert reads nothing, as the checker refuses it
/// on its own. A spec's formula reads no `layout()`, so an expectation's
/// own expressions say it all.
pub fn reads_layout_size(found: &Expectation) -> bool {
    expectation_expressions(found).into_iter().any(|expression| {
        expression::tree(expression, true).is_ok_and(|converted| {
            converted.names().into_iter().any(|(path, _)| {
                matches!(path, [root, field, ..] if root == LAYOUT && LAYOUT_SIZE.contains(&field.as_str()))
            })
        })
    })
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
        File::Spec => format!("bench().{name}"),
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
    let (mut diagnostics, axes, tables, keyed) = checked_at(bench, spec, schema, Choice::default());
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
        let (found, _, _, _) = checked_at(bench, spec, schema, choice);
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
    diagnostics
}

/// The tables over the axis `axis`, `over`, as one way to retype the reads
/// (`check`), where they have two: at the first typing's cases, each
/// table's first, and at each key of any of them, each table at its case
/// of the key, or its first where it has none, as a test that sweeps the
/// axis there doesn't read it; a key that reads every table as an earlier
/// one does, each case of one unit or the same dependent case, is the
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
) {
    let mut checker = Checker {
        schema,
        diagnostics: structure::bench(bench),
        formulas: BTreeMap::new(),
        axes: BTreeMap::new(),
        choice,
        tables: Vec::new(),
        keyed: Vec::new(),
        reads: Vec::new(),
        crossable: Cell::new(false),
        crossings: RefCell::new(Vec::new()),
        plan: None,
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
    (checker.sorted(), axes, tables, keyed)
}

/// Checks `bench` alone against `schema`: with no spec, it sweeps no axis
/// of the block's own, so that a read of one is refused.
pub fn check_bench(bench: &Bench, schema: &Schema) -> Vec<Diagnostic> {
    let mut checker = Checker {
        schema,
        diagnostics: structure::bench(bench),
        formulas: BTreeMap::new(),
        axes: BTreeMap::new(),
        choice: Choice::default(),
        tables: Vec::new(),
        keyed: Vec::new(),
        reads: Vec::new(),
        crossable: Cell::new(false),
        crossings: RefCell::new(Vec::new()),
        plan: None,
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

/// A condition at which a test's expectations are planned: the values and
/// units of the axes of the block's own that the condition sets.
#[derive(Clone, Debug, PartialEq)]
pub struct PlanCondition {
    pub axes: Vec<(String, f64, String)>,
}

/// One test to check at plan time: its name in `spec.tests`, and its
/// resolved conditions, in order.
pub struct PlanTest<'a> {
    pub name: &'a str,
    pub conditions: &'a [PlanCondition],
}

/// Checks the limit units of the planned `tests` of `spec` (reading `bench`
/// against `schema`) with every file-backed quantity (`p()`, `r()`, `pdk()`),
/// `process()` gradient, and swept axis (`condition()["..."]`) resolved to
/// the exact unit that the run gives it, per condition, using the checker's
/// own expectation rules, and holds each expectation label (expanded for keys
/// known at plan time) to one recorded unit across its test's conditions (as
/// `reports::summaries::unit_problems` holds a report after a run).
pub fn check_plan_units(
    bench: &Bench,
    spec: &Spec,
    schema: &Schema,
    tests: &[PlanTest<'_>],
    resolve_unit: &dyn Fn(&[String]) -> Option<String>,
    resolve_coupling_keys: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Vec<Diagnostic> {
    let facts = plan_bench_facts(bench, schema);
    let table_axes = spec_table_axes(&spec.formulas);
    let mut diagnostics = Vec::new();
    for plan_test in tests {
        let Some(test) = spec.tests.iter().find(|found| found.name == plan_test.name) else {
            continue;
        };
        let needed = needed_formulas(test, &spec.formulas);
        let unique = unique_conditions(plan_test.conditions, &table_axes);
        let mut placed: Vec<(File, Option<At>)> = Vec::new();
        // Recorded limit units per label across this test's conditions, in
        // first-seen order.
        let mut recorded: Vec<LabelLimits> = Vec::new();
        for condition in unique {
            let condition_axes: BTreeMap<String, (f64, String)> = condition
                .axes
                .iter()
                .map(|(name, value, unit)| (name.clone(), (*value, unit.clone())))
                .collect();
            let mut checker = Checker {
                schema,
                diagnostics: Vec::new(),
                formulas: BTreeMap::new(),
                axes: BTreeMap::new(),
                choice: Choice::default(),
                tables: Vec::new(),
                keyed: Vec::new(),
                reads: Vec::new(),
                crossable: Cell::new(false),
                crossings: RefCell::new(Vec::new()),
                plan: Some(PlanContext {
                    resolve_unit,
                    resolve_coupling_keys,
                    condition_axes,
                    active_key: None,
                }),
            };
            checker.formulas_selected(File::Spec, &spec.formulas, Some(&needed));
            let mut measures = BTreeMap::new();
            for measure in &test.measures {
                let instance = facts.instances.get(&measure.instance.name);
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
            let scope = Scope::Test(&measures);
            for expectation in &test.expectations {
                let keys = expectation_known_keys(&checker, expectation, &measures);
                if keys.is_empty() {
                    if let Some(plan) = checker.plan.as_mut() {
                        plan.active_key = None;
                    }
                    if let Some(limit) = checker.check_expectation(test, expectation, &scope, None)
                    {
                        record_unit(
                            &mut recorded,
                            expectation.label.clone(),
                            at(&expectation.place),
                            limit,
                        );
                    }
                } else {
                    for key in keys {
                        if let Some(plan) = checker.plan.as_mut() {
                            plan.active_key = Some(key.clone());
                        }
                        let expanded = expectation
                            .each
                            .then(|| expectation.label.replacen("{}", &key, 1));
                        if let Some(limit) = checker.check_expectation(
                            test,
                            expectation,
                            &scope,
                            expanded.as_deref(),
                        ) {
                            let label = expanded.unwrap_or_else(|| expectation.label.clone());
                            record_unit(&mut recorded, label, at(&expectation.place), limit);
                        }
                    }
                    if let Some(plan) = checker.plan.as_mut() {
                        plan.active_key = None;
                    }
                }
            }
            for diagnostic in checker.sorted() {
                let place = (diagnostic.file, diagnostic.at);
                if !placed.contains(&place) {
                    placed.push(place);
                    diagnostics.push(diagnostic);
                }
            }
        }
        for entry in recorded {
            let mut units: Vec<&str> = Vec::new();
            let mut sources: Vec<(String, String)> = Vec::new();
            for seen in &entry.seen {
                if !units.contains(&seen.unit.as_str()) {
                    units.push(seen.unit.as_str());
                }
                for source in &seen.sources {
                    if !sources.contains(source) {
                        sources.push(source.clone());
                    }
                }
            }
            if let [first @ .., last] = units.as_slice()
                && !first.is_empty()
            {
                fn named(unit: &str) -> &str {
                    if unit.is_empty() { "no unit" } else { unit }
                }
                let earlier: Vec<&str> = first.iter().copied().map(named).collect();
                let message = format!(
                    "test_{}/{} is recorded in {} and in {}: a label's measurements are in one unit at every condition, its limit's",
                    test.name,
                    entry.label,
                    earlier.join(", "),
                    named(last)
                );
                diagnostics.push(Diagnostic::new(
                    File::Spec,
                    entry.place,
                    with_sources(message, &sources),
                ));
            }
        }
    }
    diagnostics.sort_by_key(|d| (d.file, d.at.map(|at| (at.start, at.end))));
    diagnostics.dedup_by(|later, earlier| later.at.is_some() && later == earlier);
    diagnostics
}

struct LabelLimits {
    label: String,
    place: Option<At>,
    seen: Vec<RecordedLimit>,
}

fn record_unit(
    recorded: &mut Vec<LabelLimits>,
    label: String,
    place: Option<At>,
    limit: RecordedLimit,
) {
    if let Some(entry) = recorded.iter_mut().find(|entry| entry.label == label) {
        entry.seen.push(limit);
    } else {
        recorded.push(LabelLimits {
            label,
            place,
            seen: vec![limit],
        });
    }
}

/// Minimal `BenchFacts` for plan-time expectation typing: each instance's
/// measurement type from `schema`, without re-checking fixtures or bindings.
fn plan_bench_facts(bench: &Bench, schema: &Schema) -> BenchFacts {
    let mut instances = BTreeMap::new();
    for instance in &bench.measurements {
        let measurement = schema.types.get(&instance.r#type.name).cloned();
        instances
            .entry(instance.name.clone())
            .or_insert(InstanceFacts {
                measurement,
                bindings: BTreeMap::new(),
                axes: Vec::new(),
            });
    }
    BenchFacts {
        fixtures: BTreeMap::new(),
        instances,
    }
}

/// The names of swept axes read as keys of `Table` formulas in `formulas`.
fn spec_table_axes(formulas: &[Formula]) -> BTreeSet<String> {
    let mut axes = BTreeSet::new();
    for bound in formulas {
        if let Some(formula::Value::Table(table)) = &bound.value
            && let Ok(converted) = expression::tree(&table.key, false)
            && let Node::Name(path) = &converted.tree.node
            && path.len() == 2
            && let Some(axis) = axis_of(path)
        {
            axes.insert(axis.to_string());
        }
    }
    axes
}

/// Deduplicates `conditions` while preserving first-seen order by swept-axis
/// unit and, for axes used as table keys, numeric value in `1`.
fn unique_conditions<'c>(
    conditions: &'c [PlanCondition],
    table_axes: &BTreeSet<String>,
) -> Vec<&'c PlanCondition> {
    let mut seen: BTreeSet<Vec<(String, String, Option<u64>)>> = BTreeSet::new();
    let mut unique = Vec::new();
    for condition in conditions {
        let key: Vec<(String, String, Option<u64>)> = condition
            .axes
            .iter()
            .map(|(name, value, unit)| {
                let table_value = if table_axes.contains(name) {
                    quantity::convert(*value, unit, "1").ok().map(|n| {
                        if n == 0.0 {
                            0.0f64.to_bits()
                        } else {
                            n.to_bits()
                        }
                    })
                } else {
                    None
                };
                (name.clone(), unit.clone(), table_value)
            })
            .collect();
        if seen.insert(key) {
            unique.push(condition);
        }
    }
    unique
}

/// Indices into `formulas` transitively read by `test`'s expectations.
fn needed_formulas(test: &Test, formulas: &[Formula]) -> BTreeSet<usize> {
    let by_name: BTreeMap<&str, usize> = formulas
        .iter()
        .enumerate()
        .map(|(i, f)| (f.name.as_str(), i))
        .collect();
    let measures: BTreeSet<&str> = test.measures.iter().map(|m| m.name.as_str()).collect();
    let mut needed = BTreeSet::new();
    let mut stack = Vec::new();
    for expectation in &test.expectations {
        for expr in expectation_expressions(expectation) {
            if let Ok(converted) = expression::tree(expr, true) {
                for (path, _) in converted.names() {
                    if let [root] = path
                        && !measures.contains(root.as_str())
                        && let Some(&index) = by_name.get(root.as_str())
                        && needed.insert(index)
                    {
                        stack.push(index);
                    }
                }
            }
        }
    }
    while let Some(index) = stack.pop() {
        let Some(value) = &formulas[index].value else {
            continue;
        };
        let exprs: Vec<&Expression> = match value {
            formula::Value::Expression(e) => vec![e],
            formula::Value::Table(t) => {
                let mut all = vec![&*t.key];
                all.extend(t.cases.iter().map(|c| &*c.value));
                all
            }
            formula::Value::Keyed(k) => k.entries.iter().map(|e| &*e.value).collect(),
            formula::Value::Conditions(_) => Vec::new(),
        };
        for expr in exprs {
            if let Ok(converted) = expression::tree(expr, false) {
                for (path, _) in converted.names() {
                    if let [root] = path
                        && let Some(&dep) = by_name.get(root.as_str())
                        && dep < index
                        && needed.insert(dep)
                    {
                        stack.push(dep);
                    }
                }
            }
        }
    }
    needed
}

/// The keys known before extraction for `expectation`, in the order the run
/// iterates them (`ledare/spec/runner/evaluation.rs`):
/// - for `each({...})` (authored dict): the entries' keys in written order;
/// - for `each(...)` / `every(...)` / `sum(...)` reading a `Kind::Keyed` spec
///   formula: the union of those formulas' entry keys, sorted (matching the
///   sorted map crossing);
/// - for `each(...)` crossing a role-keyed map of a measure's result: the
///   bench instance's sorted bound names;
/// - for `each(...)` crossing `layout().coupling["<victim>"]` at plan time:
///   the block's sorted aggressor names;
/// - empty when keys are known only from an extraction (unkeyed result maps
///   or repeated fields).
fn expectation_known_keys(
    checker: &Checker<'_, '_>,
    expectation: &Expectation,
    measures: &BTreeMap<String, MeasureFacts<'_>>,
) -> Vec<String> {
    if expectation.each && !expectation.entries.is_empty() {
        return expectation
            .entries
            .iter()
            .map(|entry| entry.name.clone())
            .collect();
    }
    let keyed = expectation_keyed_keys(checker, expectation);
    if !keyed.is_empty() {
        return keyed;
    }
    if !expectation.each {
        return Vec::new();
    }
    let Ok(converted) = expression::tree(&expectation.value, true) else {
        return Vec::new();
    };
    let mut paths: Vec<&[String]> = converted
        .names()
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    for read in &converted.statistics {
        paths.extend(
            expression::names(&read.argument)
                .into_iter()
                .map(|(p, _)| p),
        );
    }
    for path in paths {
        if let [root, field, victim] = path
            && root == LAYOUT
            && field == COUPLING
            && let Some(victim) = expression::key_of(victim)
            && let Some(plan) = &checker.plan
            && let Some(mut aggressors) = (plan.resolve_coupling_keys)(victim)
            && !aggressors.is_empty()
        {
            aggressors.sort();
            aggressors.dedup();
            return aggressors;
        }
        let [root, rest @ ..] = path else {
            continue;
        };
        let Some(measure) = measures.get(root) else {
            continue;
        };
        let (Some(instance), Some(measurement)) = (
            measure.instance,
            measure.instance.and_then(|i| i.measurement.as_ref()),
        ) else {
            continue;
        };
        let Ok(reading) = read_path(
            &checker.schema.pool,
            &measurement.result,
            root,
            rest,
            Across::Allowed,
        ) else {
            continue;
        };
        let Some(crossed) = reading.crossed else {
            continue;
        };
        if crossed.at != 0 {
            continue;
        }
        let Some(field) = rest.first() else {
            continue;
        };
        let repeated_role = checker
            .schema
            .pool
            .message_by_name(&measurement.parameters)
            .and_then(|parameters| parameters.field_by_name(field))
            .is_some_and(|found| {
                matches!(
                    field_type(&checker.schema.pool, found),
                    FieldType::Role { repeated: true, .. }
                )
            });
        if repeated_role
            && let Some(bound) = instance.bindings.get(field)
            && !bound.is_empty()
        {
            let mut keys = bound.clone();
            keys.sort();
            keys.dedup();
            return keys;
        }
    }
    Vec::new()
}

/// The union of entry keys across any `Kind::Keyed` spec formulas named by
/// `expectation`'s expressions, sorted to match map crossing order; empty when
/// it reads none.
fn expectation_keyed_keys(checker: &Checker<'_, '_>, expectation: &Expectation) -> Vec<String> {
    let Some(facts) = checker.formulas.get(&File::Spec) else {
        return Vec::new();
    };
    let mut keys = Vec::new();
    for expr in expectation_expressions(expectation) {
        if let Ok(converted) = expression::tree(expr, true) {
            for (path, _) in converted.names() {
                if let [root] = path
                    && let Some(index) = facts.formulas.index(root)
                    && let Some(Kind::Keyed { entries, .. }) = facts.kinds.get(index)
                {
                    for entry in entries {
                        if !keys.contains(&entry.key) {
                            keys.push(entry.key.clone());
                        }
                    }
                }
            }
        }
    }
    keys.sort();
    keys
}

/// What the checker knows of a fixture: its own parameters' dimensions, its
/// resolved fixture net names (when geometry connectivity validated), its
/// elements' kinds, and the axes of the block's own that its elements' values
/// read.
struct FixtureFacts {
    parameters: Vec<(String, String)>,
    nets: Option<BTreeSet<String>>,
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
    /// Its units, levels of a ratio alone, as `dB`, which don't say whether
    /// it is of `V/V` or `W/W`: no dimension to type a read in.
    Ambiguous(Vec<String>),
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
/// other, where `dB` and `W/W`, of one dimension, aren't, as `dB` times `W`
/// means nothing. Each two are compared, not each with the first: `dB`, of
/// the dimension of both `V/V` and `W/W`, joins no two of them.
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

/// A read of an axis of the block's own, `condition()["iin"]`: the axis's
/// name, the file and the place of the read, and the formula through which
/// it reads it, where it reads it through one.
#[derive(Clone, Debug)]
struct AxisRead {
    axis: String,
    file: File,
    at: Option<At>,
    via: Option<String>,
    /// Of a table's key, the table's keys, which a test that reads it
    /// sweeps the axis to exactly; `via` names the table.
    keys: Option<Vec<f64>>,
}

/// A read of an axis of the block's own by a table's key, which its uses
/// read through it: the axis, the table's keys and the table.
#[derive(Clone, Debug)]
struct TableRead {
    axis: String,
    keys: Vec<f64>,
    table: String,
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

/// Where an expression stands, and so what its names are.
enum Scope<'f> {
    /// A fixture's element's value: the block's messages, the condition,
    /// and the fixture's own parameters.
    Fixture(&'f [(String, String)]),
    /// An instance's parameter, a fixture's parameter's value, an
    /// activity's times: the block's messages and the condition.
    Bench,
    /// An expectation: the block's messages, the condition, the
    /// framework's figures, and the test's measures.
    Test(&'f BTreeMap<String, MeasureFacts<'f>>),
    /// The formula of this index of its file: the block's messages, the
    /// condition, of a spec's the gradients that it assumes, and the
    /// formulas above it.
    Formula(usize),
}

/// One entry of a `Kind::Keyed` dict by key, as typed by `Checker::keyed`.
#[derive(Clone, Debug)]
struct KeyedEntry {
    key: String,
    unit: String,
    fixed: bool,
    difference: bool,
    sources: Vec<(String, String)>,
}

/// What a formula is, to the uses that read it.
#[derive(Clone, Debug)]
enum Kind {
    /// A value: its unit, whether it is a number, the word that a spec's
    /// expectations alone read that it reads, the gradients, `process()`,
    /// or the PDK's descriptor, `pdk()`, if any, of a constant, its value
    /// where it evaluates, and whether the run gives it in `unit` itself,
    /// as its expression written in place (`TypedExpression::fixed`).
    Value {
        unit: String,
        number: bool,
        process: Option<&'static str>,
        constant: Option<Value>,
        axes: Vec<String>,
        fixed: bool,
        difference: bool,
        sources: Vec<(String, String)>,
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
        fixed: bool,
        difference: bool,
        entries: Vec<KeyedEntry>,
        process: Option<&'static str>,
        axes: Vec<String>,
        tables: Vec<TableRead>,
    },
    /// A product of conditions.
    Conditions,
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
/// figures, exact lengths, layout figures, and a measure's result's figures
/// (`fixed`).
struct Named {
    unit: String,
    number: bool,
    process: Option<&'static str>,
    constant: Option<Value>,
    axes: Vec<String>,
    via: Option<String>,
    fixed: bool,
    difference: bool,
    /// File or sweep provenance of `unit` at plan time (`(name, unit)`).
    sources: Vec<(String, String)>,
    /// The tables that it reads, through the formula that it is.
    tables: Vec<TableRead>,
}

impl Named {
    /// A figure of `unit`, a number where `number` is, that reads nothing
    /// else.
    fn figure(unit: String, number: bool) -> Named {
        Named {
            unit,
            number,
            process: None,
            constant: None,
            axes: Vec::new(),
            via: None,
            fixed: false,
            difference: false,
            sources: Vec::new(),
            tables: Vec::new(),
        }
    }
}

/// An expression checked: its units, whether it is a constant, which reads
/// no name but formulas of constants, its tree, the names that read
/// numbers, the statistics of Monte Carlo samples that it reads, by their
/// markers, each an estimate, whether one of them is a standard deviation,
/// `sigma`, the word that a spec's expectations alone read that it reads,
/// `process()` or `pdk()`, itself or through a formula, the values of the
/// formulas of constants that it reads, whether its unit is the one that
/// the run gives it (`fixed`), and whether its value is a difference of
/// levels in `dB` (`difference`).
struct TypedExpression {
    checked: Checked<Location>,
    constant: bool,
    fixed: bool,
    difference: bool,
    sources: Vec<(String, String)>,
    tree: quantity::evaluator::Expr<Location>,
    numbers: BTreeSet<Vec<String>>,
    estimates: BTreeMap<Vec<String>, Option<At>>,
    sigma: bool,
    process: Option<&'static str>,
    constants: BTreeMap<Vec<String>, Value>,
}

/// A checked expectation value: its unit, whether it is a standard deviation
/// (`sigma`), the unit (`dB`) if it (or an entry of `each({...})`) is a
/// difference of levels (and that entry's key for an authored dict), and any
/// file/sweep unit sources at plan time.
struct Valued {
    unit: String,
    sigma: bool,
    difference_unit: Option<String>,
    difference_key: Option<String>,
    sources: Vec<(String, String)>,
}

/// A bound of an expectation's limit, checked: its unit, and whether the
/// run gives it in that unit (`exact`), as the expectation core holds a
/// limit's units, each a unit and not a dimension (ledare/spec/recording.rs):
/// a range's bounds in one, a tolerance in its target's differences' and a
/// relative one about a target whose 0 is a quantity's.
struct Bound {
    unit: String,
    exact: bool,
    sources: Vec<(String, String)>,
}

/// The unit in which an expectation records its measurement at one condition,
/// with any file or sweep provenance that determined it.
struct RecordedLimit {
    unit: String,
    sources: Vec<(String, String)>,
}

/// Runtime unit resolution for `check_plan_units`: file/process fields,
/// sensitive-net coupling aggressors, the current condition's swept axes, and
/// the active key when checking an expectation per known key.
struct PlanContext<'p> {
    resolve_unit: &'p dyn Fn(&[String]) -> Option<String>,
    resolve_coupling_keys: &'p dyn Fn(&str) -> Option<Vec<String>>,
    condition_axes: BTreeMap<String, (f64, String)>,
    active_key: Option<String>,
}

struct Checker<'s, 'p> {
    schema: &'s Schema,
    diagnostics: Vec<Diagnostic>,
    /// Each file's formulas, as far as they are typed.
    formulas: BTreeMap<File, FormulaFacts>,
    /// The axes of the block's own that the spec sweeps, by name, and what
    /// an expression that reads one, `condition()["iin"]`, is typed in
    /// (`sweeps`).
    axes: BTreeMap<String, Swept>,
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
    /// element's, as the value of `each(...)` or `every(...)` does, and the
    /// collections that the figures typed since read across, each by its
    /// whole path (`crossed_value`).
    crossable: Cell<bool>,
    crossings: RefCell<Vec<String>>,
    /// Present during `check_plan_units` to resolve file, process and
    /// per-condition swept-axis units.
    plan: Option<PlanContext<'p>>,
}

fn at(place: &crate::model::Place) -> Option<At> {
    At::of(place)
}

impl Checker<'_, '_> {
    fn error(&mut self, file: File, at: Option<At>, message: impl Into<String>) {
        self.diagnostics.push(Diagnostic::new(file, at, message));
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
            .map(|typed| typed.checked.unit().to_string())
    }

    /// `expression` checked in `scope`; else none, each error a diagnostic.
    fn checked(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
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
        let mut estimates = BTreeMap::new();
        let mut constants = BTreeMap::new();
        let mut named_sources: BTreeMap<Vec<String>, Vec<(String, String)>> = BTreeMap::new();
        let mut named_fixed: BTreeMap<Vec<String>, bool> = BTreeMap::new();
        let mut named_difference: BTreeSet<Vec<String>> = BTreeSet::new();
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
                    named_fixed.insert(
                        path.to_vec(),
                        named.fixed || named.number || named.constant.is_some(),
                    );
                    if named.difference {
                        named_difference.insert(path.to_vec());
                    }
                    if named.number {
                        numbers.insert(path.to_vec());
                    }
                    if !named.sources.is_empty() {
                        named_sources.insert(path.to_vec(), named.sources);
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
        let mut sigma = false;
        for read in &converted.statistics {
            for (path, _) in expression::names(&read.argument) {
                if self.formula_index(file, &path[0], scope).is_some() {
                    formulas.insert(path[0].clone());
                }
            }
            match self.statistic(file, expression, read, scope) {
                Some((unit, stat_fixed)) => {
                    if read.statistic.population == Population::MonteCarlo {
                        estimates.insert(vec![read.marker.clone()], read.at);
                    }
                    named_fixed.insert(vec![read.marker.clone()], stat_fixed);
                    sigma |= read.statistic.name == "sigma";
                    units.insert(vec![read.marker.clone()], unit);
                }
                None => resolved = false,
            }
        }
        // A dimensioned value's exponent is read exactly, as the fraction
        // that its written numbers make; a formula's value, which isn't a
        // literal, the evaluator reads as a double, refusing it there in
        // words that don't say why. A dimensionless value's exponent is
        // evaluated, written or named alike.
        if resolved {
            let trees = std::iter::once(&converted.tree)
                .chain(converted.statistics.iter().map(|read| &read.argument));
            for (base, location) in trees.flat_map(|tree| exponent_reads(tree, &formulas)) {
                let dimensioned = check_units(base, &units)
                    .is_ok_and(|checked| quantity::convert(1.0, checked.unit(), "1").is_err());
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
        match check_units(&converted.tree, &units) {
            Ok(checked) if resolved => {
                let fixed = expression_exact(&converted.tree, &checked, &named_fixed);
                let difference = if estimates.is_empty() {
                    is_difference_of_levels(&converted.tree, &checked, &|path| {
                        named_difference.contains(path)
                    })
                } else {
                    estimate_is_difference_of_levels(
                        &converted.tree,
                        &checked,
                        &estimates,
                        &numbers,
                        sigma,
                    )
                };
                let sources = if self.plan.is_some() {
                    unit_sources(&converted.tree, &checked, &named_sources)
                } else {
                    Vec::new()
                };
                Some(TypedExpression {
                    checked,
                    constant,
                    fixed,
                    difference,
                    sources,
                    tree: converted.tree,
                    numbers,
                    estimates,
                    sigma,
                    process,
                    constants,
                })
            }
            Ok(_) => None,
            Err(errors) => {
                let mut all_sources = Vec::new();
                for sources in named_sources.values() {
                    for source in sources {
                        if !all_sources.contains(source) {
                            all_sources.push(source.clone());
                        }
                    }
                }
                for error in errors {
                    // A name that didn't resolve has its own diagnostic.
                    if !error.message.starts_with("nothing is named") {
                        self.error(
                            file,
                            expression::at(expression, &error.at),
                            with_sources(error.message, &all_sources),
                        );
                    }
                }
                None
            }
        }
    }

    /// The unit of an expectation's value, `expression`, in `scope`, where it
    /// checks: of a statistic of Monte Carlo samples, by the estimate's
    /// arithmetic that Python's `Estimate` takes (`estimates`), and of a unit,
    /// so that a statistic divided by a quantity, an estimate of a number, is
    /// stated in one, `to(..., "<unit>")`, as Python's `.stated(...)` states
    /// it; else none, each error a diagnostic.
    fn value(&mut self, file: File, expression: &Expression, scope: &Scope) -> Option<Valued> {
        self.estimated_value(file, expression, scope)
            .map(|(valued, _)| valued)
    }

    /// As `value`, and whether the value is a statistic of Monte Carlo
    /// samples, an estimate, which `sum(...)` doesn't add.
    fn estimated_value(
        &mut self,
        file: File,
        expression: &Expression,
        scope: &Scope,
    ) -> Option<(Valued, bool)> {
        let typed = self.checked(file, expression, scope)?;
        let unit = typed.checked.unit().to_string();
        let estimates: BTreeSet<Vec<String>> = typed.estimates.keys().cloned().collect();
        match analysis(&typed.tree, &estimates, &typed.numbers) {
            Err((location, why)) => {
                self.error(file, expression::at(expression, &location), why);
                None
            }
            Ok(found) if found.operand == Operand::OfNumber => {
                let location = found.cleared.unwrap_or(typed.tree.at);
                self.error(
                    file,
                    expression::at(expression, &location),
                    format!(
                        "a statistic divided by a quantity is an estimate of a number, whose unit the spec states: write the value as to(..., {q_unit})", q_unit = crate::print::quote(&unit)
                    ),
                );
                None
            }
            Ok(_) => {
                let difference_unit = typed.difference.then(|| unit.clone());
                Some((
                    Valued {
                        unit,
                        sigma: typed.sigma,
                        difference_unit,
                        difference_key: None,
                        sources: typed.sources,
                    },
                    !estimates.is_empty(),
                ))
            }
        }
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
    ) -> Option<Valued> {
        let active = self.plan.as_ref().and_then(|plan| plan.active_key.clone());
        let has_active = active
            .as_deref()
            .is_some_and(|key| entries.iter().any(|entry| entry.name == key));
        let mut found: Option<(&str, Valued)> = None;
        let mut typed = true;
        for entry in entries {
            if has_active && active.as_deref() != Some(entry.name.as_str()) {
                continue;
            }
            let Some(mut valued) = self.value(file, &entry.value, scope) else {
                typed = false;
                continue;
            };
            if valued.difference_unit.is_some() {
                valued.difference_key = Some(entry.name.clone());
            }
            match &mut found {
                None => found = Some((&entry.name, valued)),
                Some((first, first_valued)) => {
                    if !quantity::same_dimension(&first_valued.unit, &valued.unit).unwrap_or(false)
                    {
                        self.error(
                            file,
                            at(&entry.value.place),
                            format!(
                                "{label}'s figures are of one dimension, as one limit holds them: {first} is in {} and {} in {}",
                                first_valued.unit, entry.name, valued.unit
                            ),
                        );
                        typed = false;
                    }
                    first_valued.sigma &= valued.sigma;
                    if first_valued.difference_unit.is_none() && valued.difference_unit.is_some() {
                        first_valued.difference_unit = valued.difference_unit;
                        first_valued.difference_key = valued.difference_key;
                        first_valued.sources = valued.sources;
                    }
                }
            }
        }
        let (_, valued) = found?;
        typed.then_some(valued)
    }

    /// The unit of an expectation's value of several figures, `each(...)`,
    /// `every(...)` or `sum(...)` of `expression`, in `scope`, a test's, and
    /// whether each is a spread of samples: typed as an expectation's value
    /// is (`value`), with one path that reads across a collection, a map or
    /// a list, every element's figure, of a measure's result
    /// (`schema::Crossed`) or of the layout's coupling into a net
    /// (`coupling`), in its statistics too, each element's in turn, the
    /// path written whole, its slices and its fields after the crossing
    /// too, as the runner reads one path at each key; of `sum(...)`, of no
    /// statistic of Monte Carlo samples, which it doesn't add; else none,
    /// each error a diagnostic.
    fn crossed_value(
        &mut self,
        file: File,
        word: &str,
        expression: &Expression,
        scope: &Scope,
    ) -> Option<Valued> {
        self.crossable.set(true);
        self.crossings.borrow_mut().clear();
        let valued = match self.estimated_value(file, expression, scope) {
            Some((_, true)) if word == "sum" => {
                self.error(
                    file,
                    At::of(&expression.place),
                    "sum(...) adds quantities, and this is a statistic of Monte Carlo samples, an estimate, which it doesn't add: hold each element's statistic to the limit apart, each(...)",
                );
                None
            }
            valued => valued.map(|(valued, _)| valued),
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
    /// `measures`' results to a bool, or `every(...)` of a path across a
    /// collection to a bool of each element; no guideline, and never
    /// `each(...)`, as the expectation core refuses it (several.rs,
    /// `functional`); else each error a diagnostic.
    fn condition(
        &mut self,
        file: File,
        expectation: &Expectation,
        measures: &BTreeMap<String, MeasureFacts>,
    ) {
        const EXAMPLE: &str =
            "as is_true(every(cycles.cycles.decided), label = \"correct_decisions\")";
        let label = &expectation.label;
        let place = at(&expectation.place);
        if expectation.each {
            self.error(
                file,
                place,
                format!("{label}: is_true holds every condition true, every(...), as one measurement naming the first that is false, not each a measurement of its own: {EXAMPLE}"),
            );
            return;
        }
        if expectation.sum {
            self.error(
                file,
                place,
                format!("{label}: is_true holds every condition true, every(...), not a sum of figures, sum(...): {EXAMPLE}"),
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
        if expectation.every && label.contains("{}") {
            self.error(
                file,
                place,
                format!("{label}: every(...)'s expectation is one measurement, which records the key of the first condition that is false beside its label: a label without {{}}"),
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
            self.error(
                file,
                valued,
                format!(
                    "{label}: is_true reads a bool of a measure's result, and the test has no measure {root}: its measures are {}",
                    listed(&measures.keys().collect::<Vec<_>>())
                ),
            );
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
                format!("{label}: every(...) holds several conditions, a path of a measure's result across a list's or a map's elements to a bool of each, {EXAMPLE}"),
            ),
            Ok(reading) => {
                if let Err(why) = self.bound(root, reading.keyed.as_ref(), instance, typed) {
                    self.error(file, valued, format!("{label}: {why}"));
                }
            }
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
        if let Some(at) = typed.estimates.values().next() {
            self.error(
                file,
                *at,
                "a limit is a quantity, not a statistic of Monte Carlo samples: hold the statistic to it, as an expectation's value",
            );
            return None;
        }
        Some(Bound {
            unit: typed.checked.unit().to_string(),
            exact: typed.fixed,
            sources: typed.sources,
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
        if quantity::of_dimension(&unit, dimension).is_err() {
            self.error(
                file,
                at(&expression.place),
                format!("{what} is of dimension {dimension}, and this is in {unit}"),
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
        let fits = |unit: &str| {
            dimension == quantity::ANY || quantity::of_dimension(unit, dimension).is_ok()
        };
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
    /// where it reads one: where no name of its own, a fixture's parameter
    /// or a measure, is so named, which the structure refuses besides.
    fn formula_index(&self, file: File, root: &str, scope: &Scope) -> Option<usize> {
        let local = match scope {
            Scope::Fixture(parameters) => parameters.iter().any(|(name, _)| name == root),
            Scope::Test(measures) => measures.contains_key(root),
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
            Kind::Keyed { .. } if !rest.is_empty() => Err(Some(format!(
                "{root} is a dict by key, which has no fields: {}",
                crate::names::keyed_read(root)
            ))),
            Kind::Keyed { .. } if !self.crossable.get() => {
                Err(Some(crate::names::keyed_read(root)))
            }
            Kind::Keyed {
                unit,
                fixed,
                difference,
                entries,
                process,
                axes,
                tables,
            } => {
                if let Some(plan) = &self.plan
                    && let Some(active) = &plan.active_key
                    && let Some(entry) = entries
                        .iter()
                        .find(|entry| entry.key == *active)
                        .or_else(|| entries.first())
                {
                    let mut sources = entry.sources.clone();
                    let mixed = entries.iter().any(|other| other.unit != entry.unit);
                    if sources.is_empty() && mixed {
                        sources.push((
                            format!("{root}[{}]", crate::print::quote(&entry.key)),
                            entry.unit.clone(),
                        ));
                    }
                    Ok(Named {
                        unit: entry.unit.clone(),
                        number: false,
                        process: *process,
                        constant: None,
                        axes: axes.clone(),
                        via: Some(root.to_string()),
                        fixed: entry.fixed,
                        difference: entry.difference,
                        sources,
                        tables: tables.clone(),
                    })
                } else {
                    Ok(Named {
                        unit: unit.clone(),
                        number: false,
                        process: *process,
                        constant: None,
                        axes: axes.clone(),
                        via: Some(root.to_string()),
                        fixed: *fixed,
                        difference: *difference,
                        sources: Vec::new(),
                        tables: tables.clone(),
                    })
                }
            }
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
                difference,
                sources,
                tables,
            } => Ok(Named {
                unit: unit.clone(),
                number: *number,
                process: *process,
                constant: constant.clone(),
                axes: axes.clone(),
                via: Some(root.to_string()),
                fixed: *fixed,
                difference: *difference,
                sources: sources.clone(),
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
        if let Some(plan) = &self.plan
            && let Some((_, unit)) = plan.condition_axes.get(name)
            && quantity::check_unit(unit).is_ok()
        {
            return Ok(Named {
                axes: vec![name.to_string()],
                fixed: true,
                sources: vec![(read, unit.clone())],
                ..Named::figure(unit.clone(), false)
            });
        }
        match self.axes.get(name) {
            Some(Swept::Typed(units)) => {
                let unit = self.choice.units.get(name).unwrap_or(&units[0].0);
                return Ok(Named {
                    axes: vec![name.to_string()],
                    ..Named::figure(unit.clone(), false)
                });
            }
            Some(Swept::Ambiguous(units)) => {
                return Err(Some(format!(
                    "{read} reads an axis swept in {} alone, a level of a ratio, which doesn't say whether it is of V/V or of W/W, so a read of it has no dimension to be typed in: state its values in V/V or in W/W, as q(\"1 V/V\")",
                    listed(units)
                )));
            }
            Some(Swept::Faulty) => return Err(None),
            None => {}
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
        for axis in &named.axes {
            self.reads.push(AxisRead {
                axis: axis.clone(),
                file,
                at,
                via: named.via.clone(),
                keys: None,
            });
        }
        for table in &named.tables {
            self.reads.push(AxisRead {
                axis: table.axis.clone(),
                file,
                at,
                via: Some(table.table.clone()),
                keys: Some(table.keys.clone()),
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
        // read, never its layout, which an expectation reads in place.
        let spec_formula = formula && file == File::Spec;
        if let Some((name, unit, _)) = FRAMEWORK.iter().find(|(name, _, spec_only)| {
            *name == dotted && (test || !spec_only || (spec_formula && !name.starts_with(LAYOUT)))
        }) {
            let number = NUMBERS.contains(&dotted.as_str());
            let is_process = name.starts_with(PROCESS);
            let mut named = Named {
                process: is_process.then_some(PROCESS),
                // Layout figures (`layout().area`, `layout().width`) and
                // `condition().supply_scale` are always produced by Ledare
                // in their stated units; `process()` gradients come from
                // the target's `BlockUnderTest` (`ProcessGradients` data
                // file) and resolve at plan time.
                fixed: !is_process,
                ..Named::figure(unit.to_string(), number)
            };
            if is_process
                && let Some(plan) = &self.plan
                && let Some(unit) = (plan.resolve_unit)(path)
                && quantity::check_unit(&unit).is_ok()
            {
                named.sources.push((expression::shown(path), unit.clone()));
                named.unit = unit;
                named.fixed = true;
            }
            return Ok(named);
        }
        let pool = &self.schema.pool;
        let [root, rest @ ..] = path else {
            return Err(Some("a name is empty".to_string()));
        };
        let read = |message: &str| {
            read_path(pool, message, root, rest, Across::Never)
                .map(|reading| {
                    let mut named = Named {
                        fixed: reading.length || reading.number,
                        ..Named::figure(reading.unit, reading.number)
                    };
                    if !reading.length
                        && !reading.number
                        && let Some(plan) = &self.plan
                        && let Some(unit) = (plan.resolve_unit)(path)
                        && quantity::check_unit(&unit).is_ok()
                    {
                        named.sources.push((expression::shown(path), unit.clone()));
                        named.unit = unit;
                        named.fixed = true;
                    }
                    named
                })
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
            Scope::Test(measures) => {
                if let Some(measure) = measures.get(root) {
                    return self.measured(root, rest, measure);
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
            Scope::Test(measures) => {
                words.extend([LAYOUT, PROCESS, PDK]);
                measures.keys().map(String::as_str).collect()
            }
            Scope::Formula(_) => {
                if spec_formula {
                    words.extend([PROCESS, PDK]);
                }
                Vec::new()
            }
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
        Ok(Named {
            fixed: true,
            ..Named::figure("1".to_string(), true)
        })
    }

    /// What `path` reads of the layout's coupling, `layout().coupling`, in a
    /// spec's expectation: the capacitance in F that the extracted block's
    /// wiring couples into a sensitive net of its source schematic, by the
    /// net, a map of it by aggressor, which `each(...)`, `every(...)` and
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
                        "layout().coupling[{q_victim}] is a map by aggressor, read across in an expectation's value, sum(abs(layout().coupling[{q_victim}])), each(...) or every(...), or one aggressor's, layout().coupling[{q_victim}][\"outa\"]",
                        q_victim = crate::print::quote(&victim)
                    )));
                }
                self.crossings
                    .borrow_mut()
                    .push(crate::expression::shown(path));
                Ok(Named {
                    fixed: true,
                    ..Named::figure("F".to_string(), false)
                })
            }
            [_, victim, aggressor] if net(victim).is_some() && net(aggressor).is_some() => {
                Ok(Named {
                    fixed: true,
                    ..Named::figure("F".to_string(), false)
                })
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
        // and by the runner's extraction boundary in `figures.rs`), an exact
        // length (`ledare.Length`) in `nm` (`scope.rs`), and a number in `1`.
        Ok(Named {
            fixed: true,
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
        let repeated = self
            .schema
            .pool
            .message_by_name(&measurement.parameters)
            .and_then(|parameters| parameters.field_by_name(field))
            .is_some_and(|found| {
                matches!(
                    field_type(&self.schema.pool, found),
                    FieldType::Role { repeated: true, .. }
                )
            });
        match instance.bindings.get(field) {
            Some(bound) if repeated && !bound.contains(key) && bound.is_empty() => Err(format!(
                "{name}.{field} has no {q_key}: its instance reads no {field}; bind them in the bench, {field} = [{q_key}]",
                q_key = crate::print::quote(key)
            )),
            Some(bound) if repeated && !bound.contains(key) => Err(format!(
                "{name}.{field} has no {q_key}: its instance reads {field} of {}",
                listed(bound),
                q_key = crate::print::quote(key)
            )),
            _ => Ok(()),
        }
    }

    /// The unit of a statistic, of what it reads of each sample or case of a
    /// population, its argument: a figure of the population, or an
    /// expression of its figures, of one population of the statistic's
    /// kind, and of the names that the test's expressions read but its
    /// measures, a quantity, as spec.py's statistics take quantities; else
    /// none, each error a diagnostic at its place in `expression`.
    fn statistic(
        &mut self,
        file: File,
        expression: &Expression,
        read: &Read,
        scope: &Scope,
    ) -> Option<(String, bool)> {
        let Scope::Test(measures) = scope else {
            self.error(file, read.at, "only a spec's expectations read a statistic");
            return None;
        };
        let statistic = read.statistic;
        let mut units = BTreeMap::new();
        let mut numbers = BTreeSet::new();
        let mut named_sources: BTreeMap<Vec<String>, Vec<(String, String)>> = BTreeMap::new();
        let mut population: Option<&str> = None;
        let mut resolved = true;
        for (path, location) in expression::names(&read.argument) {
            let at = expression::at(expression, location);
            let [root, rest @ ..] = path else {
                return None;
            };
            let named = match measures.get(root) {
                Some(measure) if measure.population != Some(statistic.population) => {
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
                Some(measure) => match population {
                    Some(other) if other != root => Err(Some(format!(
                        "{} reads the figures of one population, each sample's or case's, and {other} and {root} are two",
                        statistic.name
                    ))),
                    _ => {
                        population = Some(root.as_str());
                        self.figure(root, rest, measure)
                    }
                },
                None => self.resolve(file, path, scope),
            };
            match named {
                Ok(named) => {
                    self.read_axes(file, at, &named);
                    if named.number {
                        numbers.insert(path.to_vec());
                    }
                    if !named.sources.is_empty() {
                        named_sources.insert(path.to_vec(), named.sources);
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
        match analysis(&read.argument, &BTreeSet::new(), &numbers) {
            Err((location, why)) => {
                self.error(file, expression::at(expression, &location), why);
                return None;
            }
            Ok(found) if found.operand == Operand::Number => {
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
            Ok(_) => {}
        }
        let unit = checked.unit().to_string();
        // Every spec statistic takes one positional argument and no `unit=`
        // keyword, so samples in a unit with no normative unit (such as `dB`)
        // cannot establish one; refuse them with forms a spec can actually
        // write (shared with `ledare/spec/runner/evaluation.rs`).
        if quantity::normative(&unit).is_err() {
            let sources = if self.plan.is_some() {
                unit_sources(&read.argument, &checked, &named_sources)
            } else {
                Vec::new()
            };
            self.error(
                file,
                read.at,
                with_sources(no_normative_unit(statistic.name, &unit), &sources),
            );
            return None;
        }
        match statistic.per {
            None => Some((unit, false)),
            Some(per) => {
                if self.plan.is_some()
                    && let Ok(norm) = quantity::normative(&unit)
                    && let Ok(diff) = quantity::difference_unit(&norm)
                    && let Ok(sens) = quantity::quotient(&diff, per)
                {
                    return Some((sens, true));
                }
                match quantity::quotient(&unit, per) {
                    Ok(unit) => Some((unit, false)),
                    Err(error) => {
                        self.error(file, read.at, error.to_string());
                        None
                    }
                }
            }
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
        self.formulas_selected(file, formulas, None);
    }

    /// As `formulas`, typing only the indices in `selected` when `Some`
    /// (putting `Kind::Unknown` in unselected slots so indices stay aligned).
    fn formulas_selected(
        &mut self,
        file: File,
        formulas: &[Formula],
        selected: Option<&BTreeSet<usize>>,
    ) {
        let (found, faults) = Formulas::new(formulas);
        if selected.is_none() {
            for (at, message) in faults {
                self.error(file, at, message);
            }
        }
        self.formulas.insert(
            file,
            FormulaFacts {
                formulas: found,
                kinds: Vec::new(),
            },
        );
        for (index, bound) in formulas.iter().enumerate() {
            if selected.is_some_and(|set| !set.contains(&index)) {
                if let Some(facts) = self.formulas.get_mut(&file) {
                    facts.kinds.push(Kind::Unknown);
                }
                continue;
            }
            let kind = match &bound.value {
                Some(formula::Value::Expression(expression)) => {
                    self.reads.clear();
                    let checked = self.checked(file, expression, &Scope::Formula(index));
                    // The axes of the block's own that it reads, itself or
                    // through the formulas above it, which those that read
                    // it read through it.
                    let reads = self.take_reads();
                    let tables = table_reads(&reads);
                    let axes: BTreeSet<String> = reads.into_iter().map(|read| read.axis).collect();
                    match checked {
                        Some(typed) => Kind::Value {
                            axes: axes.into_iter().collect(),
                            tables,
                            fixed: typed.fixed,
                            difference: typed.difference,
                            sources: typed.sources,
                            unit: typed.checked.unit().to_string(),
                            number: analysis(&typed.tree, &BTreeSet::new(), &typed.numbers)
                                .is_ok_and(|found| found.operand == Operand::Number),
                            process: typed.process,
                            // A constant's value, which an integer
                            // parameter that reads it is held to here, as
                            // the constant written in place is; none where
                            // it fails, which the runner refuses where a
                            // use reads it.
                            constant: typed
                                .constant
                                .then(|| evaluate(&typed.checked, &typed.constants).ok())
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
        // Each entry typed: its key, its unit, whether it is fixed and its
        // provenance; and whether its unit depends on another choice.
        let mut found: Vec<KeyedEntry> = Vec::new();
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
            let number = analysis(&checked.tree, &BTreeSet::new(), &checked.numbers)
                .is_ok_and(|found| found.operand == Operand::Number);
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
            let unit = checked.checked.unit().to_string();
            let entry_fixed = checked.fixed;
            // Static pass holds the authored dict's entries to one dimension
            // and one kind; at plan time, file-backed entries may resolve to
            // different kinds (such as dB vs V/V), and each key is checked
            // individually where used.
            if self.plan.is_none() {
                // Against each entry before it, not the first alone; a fault of
                // its dimension before one of its kind, which says less.
                let mut faults: Vec<(bool, String)> = Vec::new();
                for earlier in &found {
                    let (key, other) = (&earlier.key, &earlier.unit);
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
            }
            found.push(KeyedEntry {
                key: entry.name.clone(),
                unit,
                fixed: entry_fixed,
                difference: checked.difference,
                sources: checked.sources,
            });
            dependent.push(read.iter().any(|read| {
                read.keys.is_some()
                    || matches!(self.axes.get(&read.axis), Some(Swept::Typed(units)) if units.len() > 1)
            }));
            reads.extend(read);
        }
        let tables = table_reads(&reads);
        let axes: BTreeSet<String> = reads.into_iter().map(|read| read.axis).collect();
        if (!typed && self.plan.is_none()) || found.is_empty() {
            return Kind::Unknown;
        }
        let chosen = self
            .choice
            .cases
            .get(&(file, name.to_string()))
            .copied()
            .unwrap_or(0);
        let Some(chosen_entry) = found.get(chosen) else {
            return Kind::Unknown;
        };
        let unit = chosen_entry.unit.clone();
        // Statically exact only when the chosen entry is fixed (and in static
        // mode, `keyed_dimension` re-checks each distinct entry unit).
        let fixed = chosen_entry.fixed;
        let difference = if self.plan.is_some() {
            chosen_entry.difference
        } else {
            found.iter().all(|entry| entry.difference)
        };
        self.keyed.push(KeyedUnits {
            file,
            name: name.to_string(),
            at: at(&keyed.place),
            entries: found
                .iter()
                .zip(dependent)
                .map(|(entry, dependent)| (entry.key.clone(), entry.unit.clone(), dependent))
                .collect(),
        });
        Kind::Keyed {
            unit,
            fixed,
            difference,
            entries: found,
            process,
            axes: axes.into_iter().collect(),
            tables,
        }
    }

    /// What the table `name`, the formula of `index` of `file`, is to the
    /// uses that read it: its key an axis of the block's own swept in `1`,
    /// `condition()["output_case"]`, read alone; its cases' values all
    /// numbers or all quantities, and of one dimension and one kind, each
    /// two, as an axis's units are (`unlike`): `dB`, a level of a ratio that
    /// doesn't say which, of one dimension with `V/V` and with `W/W` but of
    /// another kind, and of none with another level, is beside `dB` alone;
    /// its unit its first case's, or, as `check` retypes its uses, the
    /// case's that the choice names (`Choice`), of its cases' units, which
    /// it records, each with whether it depends on another choice
    /// (`TableUnits`), so that a use is typed at every case's unit; and its
    /// read of the axis, by its keys, which each test that reads it sweeps
    /// the axis to exactly (`TableRead`).
    fn table(&mut self, file: File, index: usize, name: &str, table: &Table) -> Kind {
        const KEY: &str = "a table's key is an axis of the block's own swept in 1, read alone, as condition()[\"output_case\"] of sweep(\"output_case\", q(\"0 1\"), q(\"1 1\"))";
        self.reads.clear();
        let scope = Scope::Formula(index);
        let axis = match expression::tree(&table.key, false) {
            Ok(converted) => match &converted.tree.node {
                Node::Name(path) if path.len() == 2 && axis_of(path).is_some() => {
                    let axis = axis_of(path).expect("an axis").to_string();
                    match self.swept(&axis, &[]) {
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
        // At plan time, static check already held the authored table's
        // conformance; select only the case that this condition's key reads
        // and type that case alone so file-backed cases of different kinds
        // (such as dB vs V/V) don't falsely collide across conditions.
        if self.plan.is_some() {
            let Some(axis) = axis else {
                return Kind::Unknown;
            };
            let mut reads = self.take_reads();
            let chosen = self
                .plan
                .as_ref()
                .and_then(|plan| plan.condition_axes.get(&axis))
                .and_then(|(value, unit)| quantity::convert(*value, unit, "1").ok())
                .and_then(|key| table.cases.iter().position(|case| case.key == key))
                .unwrap_or(0);
            let Some(case) = table.cases.get(chosen) else {
                return Kind::Unknown;
            };
            let Some(checked) = self.checked(file, &case.value, &scope) else {
                return Kind::Unknown;
            };
            reads.extend(self.take_reads());
            let unit = checked.checked.unit().to_string();
            let number = analysis(&checked.tree, &BTreeSet::new(), &checked.numbers)
                .is_ok_and(|found| found.operand == Operand::Number);
            let mut sources = checked.sources;
            if sources.is_empty() && table.cases.len() > 1 {
                sources.push((format!("{name}'s case {}", case.key), unit.clone()));
            }
            let mut tables = table_reads(&reads);
            let mut axes: BTreeSet<String> = reads.into_iter().map(|read| read.axis).collect();
            axes.insert(axis.clone());
            tables.push(TableRead {
                axis,
                keys: table.cases.iter().map(|case| case.key).collect(),
                table: name.to_string(),
            });
            return Kind::Value {
                unit,
                number,
                process: checked.process,
                constant: None,
                axes: axes.into_iter().collect(),
                fixed: checked.fixed,
                difference: checked.difference,
                sources,
                tables,
            };
        }
        // Each case typed: its key, its unit, whether it is a number, whether
        // it is fixed and its provenance; and whether its unit depends on
        // another choice.
        struct TableCase {
            key: f64,
            unit: String,
            number: bool,
            fixed: bool,
            difference: bool,
        }
        let mut found: Vec<TableCase> = Vec::new();
        let mut dependent: Vec<bool> = Vec::new();
        let mut reads = self.take_reads();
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
            let unit = checked.checked.unit().to_string();
            let case_fixed = checked.fixed;
            let number = analysis(&checked.tree, &BTreeSet::new(), &checked.numbers)
                .is_ok_and(|found| found.operand == Operand::Number);
            process = process.or(checked.process);
            // Against each case before it, not the first alone; a fault of
            // what the value is, then of its dimension, before one of its
            // kind, which says less.
            let mut faults: Vec<(bool, String)> = Vec::new();
            for earlier in &found {
                let (key, other, other_number) = (earlier.key, &earlier.unit, earlier.number);
                if other_number != number {
                    faults.push((
                        true,
                        format!(
                            "{name}'s cases are all numbers or all quantities, as each use reads one: its case {key} is {} and its case {} {}",
                            what(other_number, other),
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
            found.push(TableCase {
                key: case.key,
                unit,
                number,
                fixed: case_fixed,
                difference: checked.difference,
            });
            let read = self.take_reads();
            dependent.push(read.iter().any(|read| {
                read.keys.is_some()
                    || matches!(self.axes.get(&read.axis), Some(Swept::Typed(units)) if units.len() > 1)
            }));
            reads.extend(read);
        }
        let mut tables = table_reads(&reads);
        let mut axes: BTreeSet<String> = reads.into_iter().map(|read| read.axis).collect();
        let (Some(axis), true) = (axis, typed) else {
            return Kind::Unknown;
        };
        let chosen = self
            .choice
            .cases
            .get(&(file, name.to_string()))
            .copied()
            .unwrap_or(0);
        let Some(chosen_case) = found.get(chosen) else {
            return Kind::Unknown;
        };
        let unit = chosen_case.unit.clone();
        let number = chosen_case.number;
        let all_same_unit = found.iter().all(|case| case.unit == unit);
        // Statically exact only when every case is fixed in the same unit;
        // multi-unit tables depend on the condition's sweep and resolve per
        // condition at plan time.
        let fixed = all_same_unit && found.iter().all(|case| case.fixed);
        let difference = found.iter().all(|case| case.difference);
        self.tables.push(TableUnits {
            file,
            name: name.to_string(),
            at: at(&table.place),
            axis: axis.clone(),
            cases: found
                .iter()
                .zip(&dependent)
                .map(|(case, dependent)| (case.key, case.unit.clone(), *dependent))
                .collect(),
        });
        axes.insert(axis.clone());
        tables.push(TableRead {
            axis,
            keys: table.cases.iter().map(|case| case.key).collect(),
            table: name.to_string(),
        });
        Kind::Value {
            unit,
            number,
            process,
            constant: None,
            axes: axes.into_iter().collect(),
            fixed,
            difference,
            sources: Vec::new(),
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
        match duts.as_slice() {
            [_] => {}
            [] => self.error(
                file,
                at(&fixture.place),
                format!(
                    "fixture {} places no block under test: draw it, and give it as \"DUT\": dut()",
                    fixture.name
                ),
            ),
            [_, extra @ ..] => {
                for element in extra {
                    self.error(
                        file,
                        at(&element.place),
                        "a fixture places the block under test once",
                    );
                }
            }
        }
        let nets = self.geometry(fixture);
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
            elements,
            axes,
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
            Some(source::Transient::Pwl(pwl)) => {
                for (k, (time, value)) in transient::pwl_points(pwl).into_iter().enumerate() {
                    self.of_dimension(
                        file,
                        time,
                        scope,
                        "s",
                        &format!("{name}'s pwl's time of point {k}, a time,"),
                    );
                    self.of_dimension(
                        file,
                        value,
                        scope,
                        dimension,
                        &format!("{name}'s pwl's value of point {k}, of {what},"),
                    );
                }
            }
            None => {}
        }
    }

    /// The nets of `fixture`, resolved through
    /// `schematic_geometry::resolve_connectivity`, with pinless-net, SPICE
    /// ground-name, and case-collision checking.
    fn geometry(&mut self, fixture: &Fixture) -> Option<BTreeSet<String>> {
        // A driver's pins are its gate's ports: the block's, or a child's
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
        Some(connectivity.nets.keys().cloned().collect())
    }

    fn instance(
        &mut self,
        instance: &Instance,
        fixtures: &BTreeMap<String, FixtureFacts>,
    ) -> InstanceFacts {
        let file = File::Bench;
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
                    self.role(role, name, reference, fixture, fixture_name);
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
                        self.role(role, name, reference, fixture, fixture_name);
                    }
                    bindings.insert(
                        name.clone(),
                        references.names.iter().map(|r| r.name.clone()).collect(),
                    );
                }
                (FieldType::Role { role, repeated }, _) => {
                    let form = if repeated {
                        format!("a list of names, as {name} = [\"...\"]")
                    } else {
                        format!("a name, as {name} = \"...\"")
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
                (FieldType::String, Some(argument::Value::Reference(_))) => {}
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
        // `R1.b` of `DUT.R1.b`, beside the nets' (`ledare.Probe`,
        // roles.proto; measurement_type.py, `ProbedNet.name`), so a map
        // keyed by a role of nets holds the probes' too, as OperatingPoint's
        // voltages do.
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
                            .filter_map(|path| path.split_once('.'))
                            .map(|(_, inside)| inside.to_string()),
                    ),
                    Binds::Element(_) => {}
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
            constant,
            constants,
            ..
        }) = self.checked(file, expression, &Scope::Bench)
        else {
            return;
        };
        let unit = checked.unit().to_string();
        if quantity::of_dimension(&unit, "1").is_err() {
            self.error(
                file,
                at(&expression.place),
                format!("{name} is a number, and this is in {unit}"),
            );
            return;
        }
        if !constant {
            return;
        }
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

    /// `reference`, which binds `role` as `field`, checked against the
    /// fixture, where its drawing parsed.
    fn role(
        &mut self,
        role: &Role,
        field: &str,
        reference: &Reference,
        fixture: Option<&FixtureFacts>,
        fixture_name: &str,
    ) {
        let Some(fixture) = fixture else {
            return;
        };
        let name = &reference.name;
        let place = at(&reference.place);
        match role.binds {
            Binds::Net => {
                let Some(nets) = &fixture.nets else {
                    return;
                };
                if nets.contains(name) {
                    return;
                }
                let is = match fixture.elements.get(name) {
                    Some(kind) => format!("{name} is {} of {fixture_name}", kind.what()),
                    None => format!("{fixture_name} has no net {name}"),
                };
                self.error(
                    File::Bench,
                    place,
                    format!(
                        "{is}, where {field} binds {}: its nets are {}",
                        role.what(),
                        listed(&nets.iter().collect::<Vec<_>>())
                    ),
                );
            }
            Binds::Element(kind) => {
                let found = fixture.elements.get(name);
                if found == Some(&kind) {
                    return;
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
                    File::Bench,
                    place,
                    format!(
                        "{is}, where {field} binds {}: of its elements, {} {}",
                        role.what(),
                        listed(&of_kind),
                        if of_kind.len() == 1 { "is one" } else { "are" }
                    ),
                );
            }
            // The net inside the block the checker doesn't know, which the
            // type's program finds in the testbench, and the simulation
            // saves.
            Binds::Probe => {
                let duts: Vec<&String> = fixture
                    .elements
                    .iter()
                    .filter(|(_, k)| **k == ElementKind::Dut)
                    .map(|(name, _)| name)
                    .collect();
                let found = name.split_once('.').filter(|(dut, net)| {
                    !net.is_empty() && duts.iter().any(|name| name.as_str() == *dut)
                });
                if found.is_none() {
                    self.error(
                        File::Bench,
                        place,
                        format!(
                            "{name} isn't a net inside {fixture_name}'s block under test, where {field} binds {}: its block under test is {}",
                            role.what(),
                            listed(&duts)
                        ),
                    );
                }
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
        let file = File::Bench;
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

    /// The axes of the block's own that `spec` sweeps, in its tests'
    /// conditions and its formulas of conditions, each sweep checked once
    /// where it is written: its values expressions that convert, which the
    /// structure holds to quantities written in place
    /// (`expression::written_quantity`); and every unit of every sweep of a
    /// name, across the spec, of one dimension and of one kind with every
    /// other, pairwise (`unit_fault`), each fault at the sweep that brings
    /// it, so that a read of the axis, typed in the first unit (`swept`),
    /// types in each that a condition states it in.
    fn sweeps(&mut self, spec: &Spec) {
        let file = File::Spec;
        let products = crate::formulas::products(spec);
        // Each name's units, in the order that its sweeps state them, each
        // with where its sweep names the axis; and the names of a fault.
        let mut found: BTreeMap<String, Vec<(String, Option<At>)>> = BTreeMap::new();
        let mut faulty: BTreeSet<String> = BTreeSet::new();
        for axis in products.into_iter().flatten() {
            let Some(axis::Kind::Sweep(sweep)) = &axis.kind else {
                continue;
            };
            // A value that isn't a quantity written in place the structure
            // refuses, or, where it doesn't convert, the checker as it
            // checks the expression.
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
            let name = &sweep.name.name;
            let here = at(&sweep.name.place);
            let earlier = found.entry(name.clone()).or_default();
            // Each two units, not each against the first: a level, as dB,
            // is of the dimension of both V/V and W/W, which aren't of one.
            // A fault of dimension before one of kind, which says more.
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
        self.axes = found
            .into_iter()
            .map(|(name, units)| {
                let typed = if faulty.contains(&name) {
                    // Its sweep's diagnostic says why, so that no read of it
                    // is refused besides.
                    Swept::Faulty
                } else if quantity::unspecified_ratio_level(&units[0].0).unwrap_or(false) {
                    Swept::Ambiguous(units.into_iter().map(|(unit, _)| unit).collect())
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
        // The axes of the block's own that its conditions sweep, each once,
        // where they expand; else none known, as a diagnostic says why.
        let (swept, values) = match expanded {
            Some(Ok(expanded)) => (
                Some(self.swept_once(&test.name, &expanded)),
                swept_values(&expanded.axes()),
            ),
            _ => (None, BTreeMap::new()),
        };
        let mut measures = BTreeMap::new();
        for measure in &test.measures {
            let instance = facts.instances.get(&measure.instance.name);
            if let (Some(instance), Some(swept)) = (instance, &swept) {
                self.unswept_measure(test, measure, instance, swept);
                for read in &instance.axes {
                    self.table_keys(test, read, &values, Some(&*measure.instance));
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
        let scope = Scope::Test(&measures);
        for expectation in &test.expectations {
            self.reads.clear();
            self.check_expectation(test, expectation, &scope, None);
            if let Some(swept) = &swept {
                for read in self.take_reads() {
                    self.table_keys(test, &read, &values, None);
                    if !swept.contains(&read.axis) {
                        let message = format!(
                            "{} reads an axis of the block's own that test {}'s conditions don't sweep, which they do as sweep({}, ...)",
                            read.reader(),
                            test.name,
                            crate::print::quote(&read.axis)
                        );
                        self.error(read.file, read.at, message);
                    }
                }
            }
            // A check before layout leaves a test that reads the drawn
            // cell's size to the check after layout whole, so a test that
            // reads it measures nothing that the check before layout would
            // lose with it.
            if !test.measures.is_empty() && reads_layout_size(expectation) {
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
    }

    /// Checks one expectation's value and limit in `scope` (shared between
    /// static `check` and plan-time `check_plan_units`). Returns the limit's
    /// recorded unit only when the expectation passed its checks cleanly, so
    /// `check_plan_units` verifies one unit across a test's conditions without
    /// producing a second diagnostic for an already-refused limit.
    fn check_expectation(
        &mut self,
        _test: &Test,
        expectation: &Expectation,
        scope: &Scope,
        label_override: Option<&str>,
    ) -> Option<RecordedLimit> {
        let file = File::Spec;
        let diagnostics_before = self.diagnostics.len();
        let raw_label = expectation.label.as_str();
        // When the expectation is `each(...)` with keys known already (authored
        // dict or role-keyed map), expand `{}` for `recording.rs`-style limit
        // unit refusals just as `ledare/spec/several.rs` does at run time.
        let static_expanded = if label_override.is_none()
            && expectation.each
            && let Scope::Test(measures) = scope
        {
            expectation_known_keys(self, expectation, measures)
                .into_iter()
                .next()
                .map(|key| expectation.label.replacen("{}", &key, 1))
        } else {
            None
        };
        let record_label = label_override
            .or(static_expanded.as_deref())
            .unwrap_or(raw_label);
        if matches!(expectation.limit, Some(expectation::Limit::IsTrue(_))) {
            if let Scope::Test(measures) = scope {
                self.condition(file, expectation, measures);
            }
            return (self.diagnostics.len() == diagnostics_before).then_some(RecordedLimit {
                unit: String::new(),
                sources: Vec::new(),
            });
        }
        let valued = if expectation.each {
            if expectation.label.matches("{}").count() != 1 {
                self.error(
                    file,
                    at(&expectation.place),
                    format!(
                        "{}: each(...)'s expectations are each labelled by its key in the label's {{}}, once, as \"{{}}_voltage\"",
                        expectation.label
                    ),
                );
            }
            if expectation.entries.is_empty() {
                self.crossed_value(file, "each", &expectation.value, scope)
            } else {
                self.each_entries(file, raw_label, &expectation.entries, scope)
            }
        } else if expectation.every {
            // One measurement, of the one nearest failing, whose key
            // the measurement records apart (`ledare.Every`).
            if expectation.label.contains("{}") {
                self.error(
                    file,
                    at(&expectation.place),
                    format!(
                        "{raw_label}: every(...)'s expectation is one measurement, which records the key of the figure nearest failing beside its label: a label without {{}}, as \"current_budget\""
                    ),
                );
            }
            self.crossed_value(file, "every", &expectation.value, scope)
        } else if expectation.sum {
            // One measurement, of the figures' sum.
            if expectation.label.contains("{}") {
                self.error(
                    file,
                    at(&expectation.place),
                    format!(
                        "{raw_label}: sum(...)'s expectation is one measurement, of its figures' sum: a label without {{}}, as \"ibias_coupling\""
                    ),
                );
            }
            self.crossed_value(file, "sum", &expectation.value, scope)
        } else {
            self.value(file, &expectation.value, scope)
        };
        if let Some(holds) = expectation.holds.as_option() {
            self.holds(record_label, holds, valued.as_ref());
        }
        let value = valued.as_ref().map(|v| v.unit.clone());
        let difference_unit = valued.as_ref().and_then(|v| v.difference_unit.clone());
        let difference_key = valued.as_ref().and_then(|v| v.difference_key.clone());
        let value_sources = valued.map(|v| v.sources).unwrap_or_default();
        // A bound, of its value's dimension, which it gives where it
        // checks so, and none where it doesn't.
        let same = |checker: &mut Self, limit: &Expression, what: &str| {
            let bound = checker.limit(file, limit, scope)?;
            if let Some(value) = &value
                && !quantity::same_dimension(value, &bound.unit).unwrap_or(false)
            {
                let unit = &bound.unit;
                checker.error(
                    file,
                    at(&limit.place),
                    with_sources(
                        format!(
                            "{raw_label}'s value is in {value} and its {what} in {unit}, two dimensions: hold a figure to a limit of its own dimension"
                        ),
                        &bound.sources,
                    ),
                );
                return None;
            }
            Some(bound)
        };
        let mut limit_ok = true;
        let primary: Option<(RecordedLimit, Option<At>)> = match &expectation.limit {
            // Checked above (`condition`).
            Some(expectation::Limit::IsTrue(_)) => None,
            Some(expectation::Limit::AtLeast(limit)) | Some(expectation::Limit::AtMost(limit)) => {
                same(self, limit, "limit").and_then(|bound| {
                    bound.exact.then_some((
                        RecordedLimit {
                            unit: bound.unit,
                            sources: bound.sources,
                        },
                        at(&limit.place),
                    ))
                })
            }
            Some(expectation::Limit::Between(range)) => {
                let low = same(self, &range.low, "lower bound");
                let high = same(self, &range.high, "upper bound");
                if let (Some(low), Some(high)) = (&low, &high)
                    && low.exact
                    && high.exact
                    && low.unit != high.unit
                {
                    limit_ok = false;
                    let sources = combine_sources(&low.sources, &high.sources);
                    self.error(
                        file,
                        at(&range.high.place),
                        with_sources(
                            format!(
                                "{record_label}: a range's bounds are in one unit, not in {} and {}",
                                low.unit, high.unit
                            ),
                            &sources,
                        ),
                    );
                }
                low.and_then(|low| {
                    low.exact.then_some((
                        RecordedLimit {
                            unit: low.unit,
                            sources: low.sources,
                        },
                        at(&range.low.place),
                    ))
                })
            }
            Some(expectation::Limit::Within(tolerance)) => {
                let target = same(self, &tolerance.target, "target");
                let by = self.limit(file, &tolerance.tolerance, scope);
                // The run holds the tolerance to its target's differences'
                // unit itself (`recording.rs`), `mV` about `V` or `mW` about
                // `dBm` refused too. Where `target` is known, check against
                // `target`'s differences (falling back to `value` only when
                // `target` failed its own check).
                if let (Some(target), Some(by)) = (&target, &by) {
                    let differences = quantity::difference_unit(&target.unit)
                        .unwrap_or_else(|_| target.unit.clone());
                    let same_diff_dim =
                        quantity::same_dimension(&differences, &by.unit).unwrap_or(false);
                    let same_target_dim =
                        quantity::same_dimension(&target.unit, &by.unit).unwrap_or(false);
                    let has_reference_level = ["V", "W", "V/Hz^(1/2)", "W/Hz"]
                        .iter()
                        .any(|u| quantity::same_dimension(&target.unit, u).unwrap_or(false));
                    let maybe_level_diff = !target.exact
                        && has_reference_level
                        && (by.unit == "dB"
                            || (!by.exact
                                && quantity::same_dimension("1", &by.unit).unwrap_or(false)));
                    if target.exact
                        && by.exact
                        && by.unit != differences
                        && (same_diff_dim
                            || same_target_dim
                            || (by.unit == "dB" && has_reference_level))
                    {
                        limit_ok = false;
                        let sources = combine_sources(&target.sources, &by.sources);
                        self.error(
                            file,
                            at(&tolerance.tolerance.place),
                            with_sources(
                                format!(
                                    "{record_label}: a tolerance about a target in {} is in {differences}, the unit of its differences, not in {}",
                                    target.unit, by.unit
                                ),
                                &sources,
                            ),
                        );
                    } else if !same_diff_dim && !maybe_level_diff {
                        limit_ok = false;
                        let shown = value
                            .as_deref()
                            .map(|u| quantity::difference_unit(u).unwrap_or_else(|_| u.to_string()))
                            .filter(|v_diff| {
                                quantity::same_dimension(v_diff, &differences).unwrap_or(false)
                            })
                            .unwrap_or(differences);
                        let sources = combine_sources(&target.sources, &by.sources);
                        self.error(
                            file,
                            at(&tolerance.tolerance.place),
                            with_sources(
                                format!(
                                    "{raw_label}'s tolerance is a difference of its value's, in {shown}, and this is in {}",
                                    by.unit
                                ),
                                &sources,
                            ),
                        );
                    }
                } else if let (Some(value), Some(by)) = (&value, &by) {
                    let differences =
                        quantity::difference_unit(value).unwrap_or_else(|_| value.clone());
                    if !quantity::same_dimension(&differences, &by.unit).unwrap_or(false) {
                        limit_ok = false;
                        self.error(
                            file,
                            at(&tolerance.tolerance.place),
                            with_sources(
                                format!(
                                    "{raw_label}'s tolerance is a difference of its value's, in {differences}, and this is in {}",
                                    by.unit
                                ),
                                &by.sources,
                            ),
                        );
                    }
                }
                target.and_then(|target| {
                    target.exact.then_some((
                        RecordedLimit {
                            unit: target.unit,
                            sources: target.sources,
                        },
                        at(&tolerance.target.place),
                    ))
                })
            }
            Some(expectation::Limit::WithinRelative(tolerance)) => {
                let target = same(self, &tolerance.target, "target");
                if let Some(by) = self.limit(file, &tolerance.tolerance, scope)
                    && quantity::of_dimension(&by.unit, "1").is_err()
                {
                    limit_ok = false;
                    let unit = &by.unit;
                    self.error(
                        file,
                        at(&tolerance.tolerance.place),
                        with_sources(
                            format!(
                                "{raw_label}'s tolerance is a fraction of its target, a number, and this is in {unit}"
                            ),
                            &by.sources,
                        ),
                    );
                }
                // About a level or degC, whose 0 is no zero of the
                // quantity, the run refuses it. A target that reads a name
                // is typed statically in its dimension's unit, never a level
                // (resolved to its file's unit at plan time), and every unit
                // of degC's dimension is an absolute temperature, so the
                // refusal holds whatever its file's unit.
                if let Some(target) = &target
                    && matches!(quantity::has_true_zero(&target.unit), Ok(false))
                {
                    limit_ok = false;
                    let unit = &target.unit;
                    let differences =
                        quantity::difference_unit(unit).unwrap_or_else(|_| unit.clone());
                    self.error(
                        file,
                        at(&tolerance.target.place),
                        with_sources(
                            format!(
                                "{record_label}: a tolerance relative to a target in {unit} means nothing, as 0 {unit} is no zero of the quantity: state it in {differences}, within(target, tolerance)"
                            ),
                            &target.sources,
                        ),
                    );
                }
                target.and_then(|target| {
                    target.exact.then_some((
                        RecordedLimit {
                            unit: target.unit,
                            sources: target.sources,
                        },
                        at(&tolerance.target.place),
                    ))
                })
            }
            None => {
                self.error(
                    file,
                    at(&expectation.place),
                    format!("{raw_label} has no limit"),
                );
                None
            }
        };
        if limit_ok
            && let Some(own) = &difference_unit
            && let Some((recorded, place)) = &primary
            && recorded.unit != *own
        {
            limit_ok = false;
            let diff_label = match (label_override, &difference_key) {
                (Some(explicit), _) => explicit.to_string(),
                (None, Some(key)) if expectation.each => expectation.label.replacen("{}", key, 1),
                _ => record_label.to_string(),
            };
            let sources = combine_sources(&value_sources, &recorded.sources);
            self.error(
                file,
                *place,
                with_sources(
                    format!(
                        "{diff_label}: a difference of levels, in {own}, as a spread of them is, is held to a limit in {own}, not in {}, which would read it as a level",
                        recorded.unit
                    ),
                    &sources,
                ),
            );
        }
        (limit_ok && self.diagnostics.len() == diagnostics_before)
            .then_some(primary.map(|(recorded, _)| recorded))
            .flatten()
    }

    /// That `read`, of `test`, by a table's key, reads it at keys that are
    /// exactly the values that the test's conditions sweep its axis to,
    /// `values`, each in `1`: a value that it has no case of, or a case of
    /// a value that it isn't swept to, refused where it is read, or at the
    /// measure `measured`, whose instance reads it.
    fn table_keys(
        &mut self,
        test: &Test,
        read: &AxisRead,
        values: &BTreeMap<String, Vec<f64>>,
        measured: Option<&crate::model::Reference>,
    ) {
        let (Some(keys), Some(swept)) = (&read.keys, values.get(&read.axis)) else {
            return;
        };
        let table = read.via.as_deref().unwrap_or("the table");
        let (file, place) = match measured {
            Some(measure) => (File::Spec, at(&measure.place)),
            None => (read.file, read.at),
        };
        let shown = |values: &[f64]| {
            listed(
                &values
                    .iter()
                    .map(|value| value.to_string())
                    .collect::<Vec<_>>(),
            )
        };
        let missing: Vec<f64> = swept
            .iter()
            .copied()
            .filter(|value| !keys.contains(value))
            .collect();
        let extra: Vec<f64> = keys
            .iter()
            .copied()
            .filter(|key| !swept.contains(key))
            .collect();
        if !missing.is_empty() {
            self.error(
                file,
                place,
                format!(
                    "{table}, a table of {}, has no case of {}, to which test {}'s conditions sweep it: a table has a case of each value of its axis, and no default",
                    read.axis,
                    shown(&missing),
                    test.name
                ),
            );
        }
        if !extra.is_empty() {
            self.error(
                file,
                place,
                format!(
                    "{table}, a table of {}, has cases of {}, to which test {}'s conditions don't sweep it: a table's keys are exactly its axis's values, {}",
                    read.axis,
                    shown(&extra),
                    test.name,
                    shown(swept)
                ),
            );
        }
    }

    /// The axes of the block's own that every condition of `expanded`, test
    /// `test`'s conditions, sweeps, of a sum those that each of its
    /// products sweeps; each that a condition would sweep twice, in two
    /// factors of a product, refused at its second sweep, as a condition
    /// has one value of it, which conditions.py's `resolve` would take the
    /// second's of.
    fn swept_once(&mut self, test: &str, expanded: &Expanded) -> BTreeSet<String> {
        let mut everywhere: Option<BTreeSet<String>> = None;
        for product in &expanded.products {
            // What every condition of the product sweeps, and what one may,
            // whose second sweep in another factor is refused.
            let mut swept = BTreeSet::new();
            let mut any: BTreeSet<String> = BTreeSet::new();
            for factor in product {
                let (every, sweeps) = match factor {
                    Factor::Axis(found) => (BTreeSet::new(), vec![found]),
                    Factor::Sum(sum) => (self.swept_once(test, sum), sum.axes()),
                };
                let mut here = BTreeSet::new();
                for found in sweeps {
                    let Some(axis::Kind::Sweep(sweep)) = &found.kind else {
                        continue;
                    };
                    let name = &sweep.name.name;
                    if any.contains(name) {
                        self.error(
                            File::Spec,
                            at(&sweep.name.place),
                            format!(
                                "test {test}'s conditions sweep {name} twice, and a condition has one value of it: sweep it once"
                            ),
                        );
                    }
                    if matches!(factor, Factor::Axis(_)) {
                        swept.insert(name.clone());
                    }
                    here.insert(name.clone());
                }
                any.extend(here);
                swept.extend(every);
            }
            everywhere = Some(match everywhere {
                None => swept,
                Some(before) => before.intersection(&swept).cloned().collect(),
            });
        }
        everywhere.unwrap_or_default()
    }

    /// That `measure` of `test`, of `instance`, reads no axis of the block's
    /// own that `swept`, the test's conditions', lacks, through its instance
    /// in the bench: each refused at the measure, saying where the bench
    /// reads it, as its instance has no value of it at the test's conditions.
    fn unswept_measure(
        &mut self,
        test: &Test,
        measure: &crate::model::Measure,
        instance: &InstanceFacts,
        swept: &BTreeSet<String>,
    ) {
        let mut refused = BTreeSet::new();
        for read in &instance.axes {
            if swept.contains(&read.axis) || !refused.insert(read.axis.clone()) {
                continue;
            }
            self.error(
                File::Spec,
                at(&measure.instance.place),
                format!(
                    "test {} measures bench().{}, which reads {} at {}, and its conditions don't sweep {}: sweep it in them, as sweep({}, ...), or measure an instance that reads none",
                    test.name,
                    measure.instance.name,
                    read.reader(),
                    read.where_in(),
                    read.axis,
                    crate::print::quote(&read.axis)
                ),
            );
        }
    }

    /// What `label`'s limit holds, `holds`, a value's name of `ledare.Holds`
    /// but its unset one, of its value `valued`, its unit and whether it
    /// reads a standard deviation, where it checks: a guideline on
    /// resistors' size held by a spread of Monte Carlo samples, which reads
    /// `sigma`, and one on a supply's wiring by a value in V, as the
    /// expectation core holds them when it records one, which refuses what
    /// else it can't hold (decisions/signoff.md, "A guideline of the
    /// PDK's that only a limit of the block's spec can hold ...").
    fn holds(&mut self, label: &str, holds: &Reference, valued: Option<&Valued>) {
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
        let Some(valued) = valued else {
            return;
        };
        let (unit, sigma) = (valued.unit.as_str(), valued.sigma);
        match holds.name.as_str() {
            "RESISTOR_SIZE" if !sigma => self.error(
                file,
                at(&holds.place),
                format!(
                    "{label} holds resistors' size, which only a spread of Monte Carlo samples holds, a standard deviation's bound, sigma(...), scaled or its absolute value"
                ),
            ),
            "SUPPLY_WIRING" if quantity::of_dimension(unit, "V").is_err() => self.error(
                file,
                at(&holds.place),
                format!(
                    "{label} holds a supply's wiring, which only a drop of a supply or ground holds, in V, and this is in {unit}"
                ),
            ),
            _ => {}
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
            | Some(axis::Kind::Temperatures(_))
            | Some(axis::Kind::Formula(_))
            | None => {}
        }
    }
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
/// them reads them through it (`TableRead`).
fn table_reads(reads: &[AxisRead]) -> Vec<TableRead> {
    reads
        .iter()
        .filter_map(|read| {
            Some(TableRead {
                axis: read.axis.clone(),
                keys: read.keys.clone()?,
                table: read.via.clone()?,
            })
        })
        .collect()
}

/// The values that `axes`, a test's conditions, expanded, sweep each axis
/// of the block's own to, each in `1` where it is of that dimension, as a
/// table's key reads it.
fn swept_values(axes: &[&crate::model::Axis]) -> BTreeMap<String, Vec<f64>> {
    let mut values: BTreeMap<String, Vec<f64>> = BTreeMap::new();
    for found in axes {
        if let Some(axis::Kind::Sweep(sweep)) = &found.kind {
            let numbers = sweep.values.iter().filter_map(|value| {
                let (value, unit) = expression::written_quantity(value).ok()?;
                quantity::convert(value, &unit, "1").ok()
            });
            // Of a sum, each product's values, each once.
            let held = values.entry(sweep.name.name.clone()).or_default();
            for number in numbers {
                if !held.contains(&number) {
                    held.push(number);
                }
            }
        }
    }
    values
}

fn kind(element: &Element) -> Option<ElementKind> {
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
        None => &argument.place,
    };
    at(place)
}

/// Diagnostic wording when a `.spec` statistic (`sigma`, `mean`,
/// `threshold_sensitivity`, or `current_factor_sensitivity`) reads samples in a
/// unit with no normative unit (such as `dB`). Shared between static/plan check
/// and `ledare/spec/runner/evaluation.rs`, recommending only forms that `.spec`
/// syntax accepts (whereas `ledare/spec/statistics.rs` keeps its `unit=`
/// guidance for direct core API callers).
pub fn no_normative_unit(statistic: &str, unit: &str) -> String {
    if quantity::unspecified_ratio_level(unit) == Ok(true) {
        format!(
            "{statistic}: samples in {unit} establish no normative unit; state them in their linear unit, {statistic}(to(..., \"V/V\")) or {statistic}(to(..., \"W/W\"))"
        )
    } else {
        format!(
            "{statistic}: samples in {unit} establish no normative unit; state them in a unit with one, {statistic}(to(..., \"<unit>\"))"
        )
    }
}

struct NoValues;

impl quantity::evaluator::Values for NoValues {
    fn value(&self, _name: &[String]) -> Option<Value> {
        None
    }
}

/// Whether `expr` (checked as `checked`) is provably a computed difference of
/// levels in an unspecified ratio level (`dB`) before evaluation — such as
/// `dB - dB`, `dBm - dBm`, `dBV - dBV`, or `dB/K * K`, or propagates one
/// through unary `+`/`-`, `+`, `*`/`/` by a dimensionless value, `abs`,
/// `to(..., "dB")`, `min`/`max` where every argument is a difference, or a
/// formula/keyed name where `named_difference(path)` is true.
pub fn is_difference_of_levels(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    named_difference: &dyn Fn(&[String]) -> bool,
) -> bool {
    difference_of_levels(expr, checked, named_difference, None::<&NoValues>)
}

/// As [`is_difference_of_levels`], at run time with evaluated operand values
/// `values`: through `min` and `max`, carries the classification of the
/// selected winning operand rather than requiring all operands to agree.
pub fn is_difference_of_levels_evaluated(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    named_difference: &dyn Fn(&[String]) -> bool,
    values: &impl quantity::evaluator::Values,
) -> bool {
    difference_of_levels(expr, checked, named_difference, Some(values))
}

fn difference_of_levels<V: quantity::evaluator::Values>(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    named_difference: &dyn Fn(&[String]) -> bool,
    values: Option<&V>,
) -> bool {
    if quantity::unspecified_ratio_level(checked.unit()) != Ok(true) {
        return false;
    }
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } => false,
        Node::Name(path) => named_difference(path),
        Node::Unary(Unary::Plus, operand) => {
            difference_of_levels(operand, checked, named_difference, values)
        }
        Node::Unary(Unary::Minus, operand) | Node::Convert(operand, _) => {
            difference_of_levels(operand, checked.operands()[0], named_difference, values)
        }
        Node::Binary(Binary::Subtract, _, _) => true,
        Node::Binary(Binary::Add, left, right) => {
            let operands = checked.operands();
            difference_of_levels(left, operands[0], named_difference, values)
                || difference_of_levels(right, operands[1], named_difference, values)
        }
        Node::Binary(Binary::Multiply, left, right) => {
            let operands = checked.operands();
            let (lc, rc) = (operands[0], operands[1]);
            quantity::kind(lc.unit()) == Ok("slope")
                || quantity::kind(rc.unit()) == Ok("slope")
                || difference_of_levels(left, lc, named_difference, values)
                || difference_of_levels(right, rc, named_difference, values)
        }
        Node::Binary(Binary::Divide, left, _) => {
            let lc = checked.operands()[0];
            quantity::kind(lc.unit()) == Ok("slope")
                || difference_of_levels(left, lc, named_difference, values)
        }
        Node::Binary(Binary::Power, _, _) => false,
        Node::Call(name, args) => match name.as_str() {
            "abs" => {
                difference_of_levels(&args[0], checked.operands()[0], named_difference, values)
            }
            "min" | "max" => {
                let operands = checked.operands();
                let Some(values) = values else {
                    return args.iter().zip(operands).all(|(arg, c)| {
                        difference_of_levels(arg, c, named_difference, None::<&NoValues>)
                    });
                };
                let mut best: Option<(f64, usize)> = None;
                for (index, operand) in operands.iter().enumerate() {
                    let Ok(val) = quantity::evaluator::evaluate(operand, values) else {
                        return false;
                    };
                    let Ok(converted) = quantity::convert(val.value, &val.unit, checked.unit())
                    else {
                        return false;
                    };
                    let wins = match best {
                        None => true,
                        Some((current, _)) if name == "min" => converted < current,
                        Some((current, _)) => converted > current,
                    };
                    if wins {
                        best = Some((converted, index));
                    }
                }
                best.is_some_and(|(_, index)| {
                    difference_of_levels(
                        &args[index],
                        operands[index],
                        named_difference,
                        Some(values),
                    )
                })
            }
            _ => false,
        },
    }
}

/// Whether `expr` (holding a Monte Carlo estimate) produces an `Estimate` with
/// `difference: true` in an unspecified ratio level (`dB`), tracking `(spread,
/// difference)` through the estimate's operations identically to
/// `ledare/spec/estimates.rs` and `ledare/spec/statistics.rs`.
fn estimate_is_difference_of_levels(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    estimates: &BTreeMap<Vec<String>, Option<At>>,
    numbers: &BTreeSet<Vec<String>>,
    sigma: bool,
) -> bool {
    if quantity::unspecified_ratio_level(checked.unit()) != Ok(true) {
        return false;
    }
    let estimate_set: BTreeSet<Vec<String>> = estimates.keys().cloned().collect();
    fn trace(
        expr: &Expr<Location>,
        checked: &Checked<Location>,
        estimates: &BTreeSet<Vec<String>>,
        numbers: &BTreeSet<Vec<String>>,
        sigma: bool,
    ) -> Option<(bool, bool)> {
        match &expr.node {
            Node::Name(path) if estimates.contains(path) => Some((sigma, sigma)),
            Node::Unary(Unary::Plus, operand) => trace(operand, checked, estimates, numbers, sigma),
            Node::Unary(Unary::Minus, operand) => {
                trace(operand, checked.operands()[0], estimates, numbers, sigma)
            }
            Node::Convert(operand, _) => {
                let (spread, _) = trace(operand, checked.operands()[0], estimates, numbers, sigma)?;
                // `Estimate::stated` marks a spread as a difference, and leaves
                // a non-spread with `difference = false`.
                Some((spread, spread))
            }
            Node::Binary(op, left, right) => {
                let operands = checked.operands();
                let (lc, rc) = (operands[0], operands[1]);
                let left_state = trace(left, lc, estimates, numbers, sigma);
                let right_state = trace(right, rc, estimates, numbers, sigma);
                let (is_left, (spread, difference), est_unit, other) =
                    match (left_state, right_state) {
                        (Some(state), None) => (true, state, lc.unit(), right),
                        (None, Some(state)) => (false, state, rc.unit(), left),
                        _ => return None,
                    };
                let other_is_number = analysis(other, estimates, numbers)
                    .is_ok_and(|found| found.operand == Operand::Number);
                match op {
                    Binary::Multiply => Some((spread, difference)),
                    Binary::Divide if is_left => {
                        if other_is_number {
                            Some((spread, difference))
                        } else {
                            // `Estimate::divided` clears `difference` and keeps `spread`.
                            Some((spread, false))
                        }
                    }
                    Binary::Add => Some((false, !other_is_number && difference)),
                    Binary::Subtract if is_left => {
                        if other_is_number {
                            Some((false, false))
                        } else if !difference
                            && matches!(quantity::kind(est_unit), Ok("level" | "absolute"))
                        {
                            Some((false, true))
                        } else {
                            Some((false, difference))
                        }
                    }
                    _ => None,
                }
            }
            Node::Call(name, args) if name == "abs" => {
                trace(&args[0], checked.operands()[0], estimates, numbers, sigma)
            }
            _ => None,
        }
    }
    trace(expr, checked, &estimate_set, numbers, sigma).is_some_and(|(_, difference)| difference)
}

/// Whether `checked.unit()` is guaranteed to be the exact unit that the run
/// gives `expr`, regardless of what unit any unfixed name (`named_fixed` false)
/// has in its dimension, following `quantity::evaluator`'s unit rules.
fn expression_exact(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    named_fixed: &BTreeMap<Vec<String>, bool>,
) -> bool {
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } | Node::Convert(_, _) => true,
        Node::Name(path) => named_fixed.get(path).copied().unwrap_or(false),
        Node::Unary(Unary::Plus, operand) => expression_exact(operand, checked, named_fixed),
        Node::Unary(Unary::Minus, operand) => {
            expression_exact(operand, checked.operands()[0], named_fixed)
        }
        Node::Binary(Binary::Add | Binary::Subtract, left, _) => {
            expression_exact(left, checked.operands()[0], named_fixed)
        }
        Node::Binary(Binary::Multiply, left, right) => {
            let operands = checked.operands();
            let (lc, rc) = (operands[0], operands[1]);
            let l_exact = expression_exact(left, lc, named_fixed);
            let r_exact = expression_exact(right, rc, named_fixed);
            if (lc.unit() == "1" && l_exact)
                || quantity::unspecified_ratio_level(rc.unit()) == Ok(true)
            {
                r_exact
            } else if (rc.unit() == "1" && r_exact)
                || quantity::unspecified_ratio_level(lc.unit()) == Ok(true)
            {
                l_exact
            } else if quantity::unspecified_ratio_level(checked.unit()) == Ok(true)
                && (quantity::kind(lc.unit()) == Ok("slope")
                    || quantity::kind(rc.unit()) == Ok("slope"))
            {
                true
            } else {
                l_exact && r_exact
            }
        }
        Node::Binary(Binary::Divide, left, right) => {
            let operands = checked.operands();
            let (lc, rc) = (operands[0], operands[1]);
            let l_exact = expression_exact(left, lc, named_fixed);
            let r_exact = expression_exact(right, rc, named_fixed);
            if (rc.unit() == "1" && r_exact)
                || (quantity::unspecified_ratio_level(lc.unit()) == Ok(true)
                    && quantity::convert(1.0, rc.unit(), "1").is_ok())
            {
                l_exact
            } else {
                l_exact && r_exact
            }
        }
        Node::Binary(Binary::Power, left, _) => {
            let bc = checked.operands()[0];
            if quantity::convert(1.0, bc.unit(), "1").is_ok() || checked.unit() == "1" {
                true
            } else {
                expression_exact(left, bc, named_fixed)
            }
        }
        Node::Call(name, args) => match name.as_str() {
            "log10" | "ln" | "exp" => true,
            "sqrt" => {
                let ac = checked.operands()[0];
                if quantity::convert(1.0, ac.unit(), "1").is_ok() {
                    true
                } else {
                    expression_exact(&args[0], ac, named_fixed)
                }
            }
            "abs" | "min" | "max" => expression_exact(&args[0], checked.operands()[0], named_fixed),
            _ => false,
        },
    }
}

/// The file or sweep sources that determined `expr`'s checked unit, following
/// `quantity::evaluator`'s unit-propagation rules.
fn unit_sources(
    expr: &Expr<Location>,
    checked: &Checked<Location>,
    named: &BTreeMap<Vec<String>, Vec<(String, String)>>,
) -> Vec<(String, String)> {
    match &expr.node {
        Node::Number(_) | Node::Quantity { .. } | Node::Convert(_, _) => Vec::new(),
        Node::Name(path) => named.get(path).cloned().unwrap_or_default(),
        Node::Unary(Unary::Plus, operand) => unit_sources(operand, checked, named),
        Node::Unary(Unary::Minus, operand) => unit_sources(operand, checked.operands()[0], named),
        Node::Binary(Binary::Add | Binary::Subtract, left, _) => {
            unit_sources(left, checked.operands()[0], named)
        }
        Node::Binary(Binary::Multiply, left, right) => {
            let operands = checked.operands();
            let (lc, rc) = (operands[0], operands[1]);
            if lc.unit() == "1" || quantity::unspecified_ratio_level(rc.unit()) == Ok(true) {
                unit_sources(right, rc, named)
            } else if rc.unit() == "1" || quantity::unspecified_ratio_level(lc.unit()) == Ok(true) {
                unit_sources(left, lc, named)
            } else {
                combine_sources(
                    &unit_sources(left, lc, named),
                    &unit_sources(right, rc, named),
                )
            }
        }
        Node::Binary(Binary::Divide, left, right) => {
            let operands = checked.operands();
            let (lc, rc) = (operands[0], operands[1]);
            if rc.unit() == "1"
                || (quantity::unspecified_ratio_level(lc.unit()) == Ok(true)
                    && quantity::convert(1.0, rc.unit(), "1").is_ok())
            {
                unit_sources(left, lc, named)
            } else {
                combine_sources(
                    &unit_sources(left, lc, named),
                    &unit_sources(right, rc, named),
                )
            }
        }
        Node::Binary(Binary::Power, left, _) => {
            let bc = checked.operands()[0];
            if quantity::convert(1.0, bc.unit(), "1").is_ok() || checked.unit() == "1" {
                Vec::new()
            } else {
                unit_sources(left, bc, named)
            }
        }
        Node::Call(name, args) => match name.as_str() {
            "log10" | "ln" | "exp" => Vec::new(),
            "sqrt" => {
                let ac = checked.operands()[0];
                if quantity::convert(1.0, ac.unit(), "1").is_ok() {
                    Vec::new()
                } else {
                    unit_sources(&args[0], ac, named)
                }
            }
            "abs" | "min" | "max" => unit_sources(&args[0], checked.operands()[0], named),
            _ => Vec::new(),
        },
    }
}

fn combine_sources(a: &[(String, String)], b: &[(String, String)]) -> Vec<(String, String)> {
    let mut combined = a.to_vec();
    for source in b {
        if !combined.contains(source) {
            combined.push(source.clone());
        }
    }
    combined
}

/// Appends the provenance of units from files or sweeps (`sources`), where
/// any contributed to the refused unit: e.g. ` (r().min_dc_gain is in dB)`
/// or ` (condition()["iin"] is in uA and in mA)`. Returns `message`
/// unchanged when `sources` is empty.
fn with_sources(message: String, sources: &[(String, String)]) -> String {
    if sources.is_empty() {
        return message;
    }
    let mut grouped: Vec<(&str, Vec<&str>)> = Vec::new();
    for (name, unit) in sources {
        if let Some((_, units)) = grouped.iter_mut().find(|(n, _)| *n == name.as_str()) {
            if !units.contains(&unit.as_str()) {
                units.push(unit.as_str());
            }
        } else {
            grouped.push((name.as_str(), vec![unit.as_str()]));
        }
    }
    let phrases: Vec<String> = grouped
        .into_iter()
        .map(|(name, units)| match units.as_slice() {
            [one] => format!("{name} is in {one}"),
            [first @ .., last] => format!("{name} is in {} and in {last}", first.join(", ")),
            [] => unreachable!("each group has at least one unit"),
        })
        .collect();
    format!("{message} ({})", listed(&phrases))
}
