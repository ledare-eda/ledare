// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Plan-time checks of the three bound-unit predicates from
//! [`expectations::recording`]:
//!
//! - `between`: a range's bounds are in one unit ([`check_between_units`]);
//! - `within`: a tolerance is in its target's difference unit
//!   ([`check_within_units`]);
//! - `within_relative`: a target has a true zero
//!   ([`check_within_relative_target_unit`]).
//!
//! Called once from [`crate::plan::plan`], before any simulation request is
//! built, for the tests and conditions actually planned. Each bound's exact
//! unit is resolved only where the planner knows it for certain; everything
//! else is treated as unknown and left to the run, preserving the one-sided
//! guarantee that if the run records cleanly then planning accepts.

use std::collections::{BTreeMap, BTreeSet};

use expectations::recording::{
    check_between_units, check_within_relative_target_unit, check_within_units,
};
use quantity::evaluator::{Binary, Checked, Expr, Node, Unary};
use quantity_from_python::Location;
use spec_format::model::{Expectation, Expression, Spec, Test, expectation, formula};
use spec_format::{Across, CONDITION, Formulas, PARAMETERS, PDK, PROCESS, REQUIREMENTS, Values};

use crate::conditions::Condition;
use crate::plan::Check;
use crate::scope::Scope;

/// An eligible bound's exact unit and the non-fixed sources (target files,
/// sweeps, process gradients, or declared measurement fields) that determined
/// it.
#[derive(Clone, Debug)]
struct BoundUnit {
    unit: String,
    sources: Vec<(String, String)>,
}

/// Summary of one `between`, `within`, or `within_relative` expectation in a
/// planned test, as decided by [`inspect_plan_limits`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LimitOutcome {
    pub test: String,
    pub label: String,
    pub kind: &'static str,
    /// True when the test has at least one planned condition and every planned
    /// condition decided the predicate (all required bounds resolved to exact
    /// units).
    pub decided: bool,
    /// True when at least one planned condition refused the limit's units.
    pub refused: bool,
}

/// Checks every eligible `between`, `within`, and `within_relative` limit of
/// `planned_tests`, returning every distinct plan error in spec order.
pub fn check_plan_limits(
    check: &Check,
    spec_formulas: &Formulas,
    planned_tests: &[(&Test, Vec<Condition>)],
) -> Vec<String> {
    inspect_plan_limits(check, spec_formulas, planned_tests).0
}

/// Checks every eligible `between`, `within`, and `within_relative` limit of
/// `planned_tests`, returning both the deduplicated plan errors and the
/// per-expectation decision outcomes.
pub fn inspect_plan_limits(
    check: &Check,
    spec_formulas: &Formulas,
    planned_tests: &[(&Test, Vec<Condition>)],
) -> (Vec<String>, Vec<LimitOutcome>) {
    let prepared_formulas = prepare_formulas(check.spec, spec_formulas);
    let empty_formulas =
        Formulas::of(&[], check.spec_file).expect("an empty formula list always converts");
    let empty_values = Values::new(&empty_formulas, check.spec_file);
    let empty_local = BTreeMap::new();

    let mut errors = Vec::new();
    let mut seen_errors = BTreeSet::new();
    let mut outcomes = Vec::new();

    for (test, conditions) in planned_tests {
        let unique_conditions = deduplicate_conditions(conditions);
        let measure_results = non_population_measures(check, test);

        // Pre-convert every eligible 3-predicate limit's bounds once per test.
        let mut prepared_limits: Vec<(&Expectation, &'static str, PreparedLimit)> = Vec::new();
        for stated in &test.expectations {
            let Some((kind, prepared)) = prepare_limit(stated, spec_formulas) else {
                continue;
            };
            prepared_limits.push((stated, kind, prepared));
        }

        let mut decided_all = vec![!unique_conditions.is_empty(); prepared_limits.len()];
        let mut refused_any = vec![false; prepared_limits.len()];

        for condition in &unique_conditions {
            let scope = Scope {
                messages: check.messages,
                condition,
                vdd: 0.0,
                local: &empty_local,
                formulas: &empty_values,
                block: Some(check.block),
            };
            let mut resolver = Resolver {
                check,
                test,
                spec_formulas,
                prepared_formulas: &prepared_formulas,
                measure_results: &measure_results,
                scope: &scope,
                formula_cache: vec![None; check.spec.formulas.len()],
            };
            for (slot, (stated, _, prepared)) in prepared_limits.iter().enumerate() {
                match resolver.check_limit(stated, prepared) {
                    LimitCheck::Unknown => {
                        decided_all[slot] = false;
                    }
                    LimitCheck::Accepted => {}
                    LimitCheck::Refused(message) => {
                        refused_any[slot] = true;
                        let formatted = at_place(check.spec_file, stated, &message);
                        if seen_errors.insert(formatted.clone()) {
                            errors.push(formatted);
                        }
                    }
                }
            }
        }

        for (slot, (stated, kind, _)) in prepared_limits.iter().enumerate() {
            outcomes.push(LimitOutcome {
                test: test.name.clone(),
                label: stated.label.clone(),
                kind,
                decided: decided_all[slot],
                refused: refused_any[slot],
            });
        }
    }

    (errors, outcomes)
}

/// Keeps the first condition for each distinct swept-axis unit signature.
///
/// Nothing in the eligibility rule reads a condition's corner, temperature
/// value, supply value, sample number, gradient, or swept axis numeric value;
/// only swept-axis names and units vary across a test's conditions.
fn deduplicate_conditions(conditions: &[Condition]) -> Vec<&Condition> {
    let mut seen: BTreeSet<Vec<(&str, &str)>> = BTreeSet::new();
    let mut unique = Vec::new();
    for condition in conditions {
        let key: Vec<(&str, &str)> = condition
            .values
            .iter()
            .map(|(name, _, unit)| (name.as_str(), unit.as_str()))
            .collect();
        if seen.insert(key) {
            unique.push(condition);
        }
    }
    unique
}

/// Non-population measures of `test` mapped to their declared result message's
/// full name, where the bench, measurement types, and descriptor pool all hold
/// them.
fn non_population_measures<'a>(check: &'a Check, test: &'a Test) -> BTreeMap<&'a str, &'a str> {
    let mut results = BTreeMap::new();
    for found in &test.measures {
        if found.population.is_some() {
            continue;
        }
        let Some(instance) = check
            .bench
            .measurements
            .iter()
            .find(|i| i.name == found.instance.name)
        else {
            continue;
        };
        let Some(measurement) = check.types.iter().find(|t| t.name == instance.r#type.name) else {
            continue;
        };
        if check.pool.message_by_name(&measurement.result).is_some() {
            results.insert(found.name.as_str(), measurement.result.as_str());
        }
    }
    results
}

/// Pre-converted `Held::Value` (`formula::Value::Expression`) formulas of
/// `spec`, each converted as `Formulas::new` converts it, with literal
/// formulas bound above it substituted in place. Tables, keyed dicts,
/// conditions, and unset formulas are `None` (`Unknown`).
fn prepare_formulas(spec: &Spec, spec_formulas: &Formulas) -> Vec<Option<Expr<Location>>> {
    spec.formulas
        .iter()
        .enumerate()
        .map(|(at, bound)| {
            let Some(formula::Value::Expression(expr)) = &bound.value else {
                return None;
            };
            let mut converted = spec_format::tree(expr, false).ok()?;
            if !converted.statistics.is_empty() {
                return None;
            }
            spec_formulas.in_place(&mut converted.tree, &|name| {
                spec_formulas.index(name).is_some_and(|i| i < at)
            });
            Some(converted.tree)
        })
        .collect()
}

/// Pre-converted bounds of one `between`, `within`, or `within_relative`
/// expectation.
enum PreparedLimit {
    Between {
        low: Option<Expr<Location>>,
        high: Option<Expr<Location>>,
    },
    Within {
        target: Option<Expr<Location>>,
        tolerance: Option<Expr<Location>>,
    },
    WithinRelative {
        target: Option<Expr<Location>>,
    },
}

fn prepare_limit(
    stated: &Expectation,
    spec_formulas: &Formulas,
) -> Option<(&'static str, PreparedLimit)> {
    match &stated.limit {
        Some(expectation::Limit::Between(range)) => Some((
            "between",
            PreparedLimit::Between {
                low: prepare_bound(range.low.as_option(), spec_formulas),
                high: prepare_bound(range.high.as_option(), spec_formulas),
            },
        )),
        Some(expectation::Limit::Within(tolerance)) => Some((
            "within",
            PreparedLimit::Within {
                target: prepare_bound(tolerance.target.as_option(), spec_formulas),
                tolerance: prepare_bound(tolerance.tolerance.as_option(), spec_formulas),
            },
        )),
        Some(expectation::Limit::WithinRelative(tolerance)) => Some((
            "within_relative",
            PreparedLimit::WithinRelative {
                target: prepare_bound(tolerance.target.as_option(), spec_formulas),
            },
        )),
        Some(
            expectation::Limit::AtLeast(_)
            | expectation::Limit::AtMost(_)
            | expectation::Limit::IsTrue(_),
        )
        | None => None,
    }
}

/// Pre-converts a single scalar bound expression as `evaluation.rs` converts
/// it: non-crossing (`!each`), no statistics, with literal formulas substituted
/// in place.
fn prepare_bound(expr: Option<&Expression>, spec_formulas: &Formulas) -> Option<Expr<Location>> {
    let expr = expr?;
    if expr.each {
        return None;
    }
    let mut converted = spec_format::tree(expr, true).ok()?;
    if !converted.statistics.is_empty() {
        return None;
    }
    spec_formulas.in_place(&mut converted.tree, &|_| true);
    Some(converted.tree)
}

enum LimitCheck {
    Unknown,
    Accepted,
    Refused(String),
}

struct Resolver<'a> {
    check: &'a Check<'a>,
    test: &'a Test,
    spec_formulas: &'a Formulas,
    prepared_formulas: &'a [Option<Expr<Location>>],
    measure_results: &'a BTreeMap<&'a str, &'a str>,
    scope: &'a Scope<'a>,
    /// Memoized per-condition resolution of each formula index: `None` means
    /// not yet evaluated; `Some(None)` means `Unknown`.
    formula_cache: Vec<Option<Option<BoundUnit>>>,
}

impl Resolver<'_> {
    fn check_limit(&mut self, stated: &Expectation, prepared: &PreparedLimit) -> LimitCheck {
        // Under `each(...)`, name the label as written (the template) rather
        // than expanding it.
        let label = &stated.label;
        match prepared {
            PreparedLimit::Between { low, high } => {
                let (Some(low_tree), Some(high_tree)) = (low.as_ref(), high.as_ref()) else {
                    return LimitCheck::Unknown;
                };
                let (Some(low_unit), Some(high_unit)) = (
                    self.resolve_tree(low_tree, None),
                    self.resolve_tree(high_tree, None),
                ) else {
                    return LimitCheck::Unknown;
                };
                match check_between_units(label, &low_unit.unit, &high_unit.unit) {
                    Ok(()) => LimitCheck::Accepted,
                    Err(error) => {
                        let sources = combine_sources(&low_unit.sources, &high_unit.sources);
                        LimitCheck::Refused(with_sources(error.to_string(), &sources))
                    }
                }
            }
            PreparedLimit::Within { target, tolerance } => {
                let (Some(target_tree), Some(tol_tree)) = (target.as_ref(), tolerance.as_ref())
                else {
                    return LimitCheck::Unknown;
                };
                let (Some(target_unit), Some(tol_unit)) = (
                    self.resolve_tree(target_tree, None),
                    self.resolve_tree(tol_tree, None),
                ) else {
                    return LimitCheck::Unknown;
                };
                match check_within_units(label, &target_unit.unit, &tol_unit.unit) {
                    Ok(()) => LimitCheck::Accepted,
                    Err(refusal) => {
                        let sources = combine_sources(&target_unit.sources, &tol_unit.sources);
                        LimitCheck::Refused(with_sources(refusal.to_string(), &sources))
                    }
                }
            }
            PreparedLimit::WithinRelative { target } => {
                let Some(target_tree) = target.as_ref() else {
                    return LimitCheck::Unknown;
                };
                let Some(target_unit) = self.resolve_tree(target_tree, None) else {
                    return LimitCheck::Unknown;
                };
                match check_within_relative_target_unit(label, &target_unit.unit) {
                    Ok(()) => LimitCheck::Accepted,
                    Err(refusal) => {
                        LimitCheck::Refused(with_sources(refusal.to_string(), &target_unit.sources))
                    }
                }
            }
        }
    }

    fn resolve_tree(
        &mut self,
        tree: &Expr<Location>,
        in_formula: Option<usize>,
    ) -> Option<BoundUnit> {
        let mut units: BTreeMap<Vec<String>, String> = BTreeMap::new();
        let mut named_sources: BTreeMap<Vec<String>, Vec<(String, String)>> = BTreeMap::new();
        for (path, _) in spec_format::names(tree) {
            if units.contains_key(path) {
                continue;
            }
            let resolved = self.resolve_name(path, in_formula)?;
            if !resolved.sources.is_empty() {
                named_sources.insert(path.to_vec(), resolved.sources);
            }
            units.insert(path.to_vec(), resolved.unit);
        }
        let checked = quantity::evaluator::check(tree, &units).ok()?;
        let sources = unit_sources(tree, &checked, &named_sources);
        Some(BoundUnit {
            unit: checked.unit().to_string(),
            sources,
        })
    }

    fn resolve_formula(&mut self, idx: usize) -> Option<BoundUnit> {
        if let Some(cached) = &self.formula_cache[idx] {
            return cached.clone();
        }
        let resolved = self.prepared_formulas[idx]
            .as_ref()
            .and_then(|tree| self.resolve_tree(tree, Some(idx)));
        self.formula_cache[idx] = Some(resolved.clone());
        resolved
    }

    fn resolve_name(&mut self, path: &[String], in_formula: Option<usize>) -> Option<BoundUnit> {
        let [root, rest @ ..] = path else {
            return None;
        };
        // Non-population measure's non-crossed figure whose field states a
        // dimension other than `"any"` (only outside formulas; a formula reads
        // no measure).
        if in_formula.is_none()
            && let Some(found) = self.test.measures.iter().find(|m| m.name == *root)
        {
            if found.population.is_some() {
                return None;
            }
            let result_message = self.measure_results.get(root.as_str())?;
            let reading =
                spec_format::read_path(&self.check.pool, result_message, root, rest, Across::Never)
                    .ok()?;
            if reading.crossed.is_some()
                || reading.condition
                || reading.unit == quantity::ANY
                || quantity::check_unit(&reading.unit).is_err()
            {
                return None;
            }
            let sources = if reading.number {
                Vec::new()
            } else {
                vec![(spec_format::shown(path), reading.unit.clone())]
            };
            return Some(BoundUnit {
                unit: reading.unit,
                sources,
            });
        }
        // `Held::Value` formulas recursively; `Held::Table`, `Held::Keyed`,
        // conditions, and anything that reaches one are `Unknown`.
        if let Some(idx) = self.spec_formulas.index(root) {
            if !rest.is_empty() {
                return None;
            }
            if let Some(caller) = in_formula
                && idx >= caller
            {
                return None;
            }
            return self.resolve_formula(idx);
        }
        // Condition's own fields, condition's swept axes, target's files
        // (`p()`, `r()`, `pdk()`), `layout()`, `process()`, and `schematic()`,
        // read through `Scope::named` on the same `Messages` and
        // `BlockUnderTest` the run reads. Unset or unreadable is `Unknown`,
        // never an error.
        let (value, is_number) = self.scope.named(path).ok()?;
        if quantity::check_unit(&value.unit).is_err() {
            return None;
        }
        let sources = match root.as_str() {
            PARAMETERS | REQUIREMENTS | PDK if !is_number => {
                vec![(spec_format::shown(path), value.unit.clone())]
            }
            PROCESS => vec![(spec_format::shown(path), value.unit.clone())],
            CONDITION if spec_format::axis_of(path).is_some() => {
                vec![(spec_format::shown(path), value.unit.clone())]
            }
            _ => Vec::new(),
        };
        Some(BoundUnit {
            unit: value.unit,
            sources,
        })
    }
}

/// Formats `message` at `stated`'s place in `spec_file`, matching
/// `evaluation.rs`.
fn at_place(spec_file: &str, stated: &Expectation, message: &str) -> String {
    match spec_format::At::of(&stated.place) {
        Some(at) => format!("{spec_file}:{}:{}: {message}", at.line, at.column),
        None => format!("{spec_file}: {message}"),
    }
}

/// The non-fixed sources that determined `expr`'s checked unit, following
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

/// Appends the provenance of non-fixed units (`sources`) where any contributed
/// to the refused unit: e.g. ` (r().min_dc_gain is in dB)`. Returns `message`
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

fn listed(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
