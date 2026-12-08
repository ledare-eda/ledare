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
//!
//! Plain value formulas read by eligible limits are resolved iteratively in
//! written order (`0..spec.formulas.len()`), matching the non-recursive
//! evaluation order of `spec_format::Values`: a formula may read only earlier
//! ones, so resolving a formula or a bound never recurses across formulas.
//! Formulas independent of swept axes are cached sparsely once for the spec;
//! formulas that transitively read a swept axis are resolved into one reused
//! sparse working map per distinct swept-axis signature, so memory stays linear
//! in the formulas actually reached rather than `formulas × signatures`.

use std::collections::{BTreeMap, BTreeSet};

use expectations::recording::{
    check_between_units, check_within_relative_target_unit, check_within_units,
};
use quantity::evaluator::{Binary, Checked, Expr, Node, Unary};
use quantity_from_python::Location;
use spec_format::model::{Expectation, Expression, Spec, Test, expectation, formula};
use spec_format::{
    Across, CONDITION, Formulas, LAYOUT, PARAMETERS, PDK, PROCESS, REQUIREMENTS, Values,
};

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
/// `planned_tests`, returning every distinct plan error in spec order (test
/// order, then expectation order, then first refusing condition order).
pub fn check_plan_limits(check: &Check, planned_tests: &[(&Test, Vec<Condition>)]) -> Vec<String> {
    inspect_plan_limits(check, planned_tests).0
}

/// Resource bounds observed during [`inspect_plan_limits_with_stats`].
#[cfg(test)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PlanLimitStats {
    /// Peak combined entries stored in the invariant and axis-dependent sparse
    /// formula maps at any point during checking.
    pub peak_formula_cache_entries: usize,
    /// Total distinct condition signatures actually checked across planned tests.
    pub conditions_checked: usize,
}

/// Checks every eligible `between`, `within`, and `within_relative` limit of
/// `planned_tests`, returning both the deduplicated plan errors in spec order
/// and the per-expectation decision outcomes.
pub fn inspect_plan_limits(
    check: &Check,
    planned_tests: &[(&Test, Vec<Condition>)],
) -> (Vec<String>, Vec<LimitOutcome>) {
    let (errors, outcomes, _stats) = inspect_plan_limits_inner(check, planned_tests);
    (errors, outcomes)
}

#[cfg(test)]
pub(crate) fn inspect_plan_limits_with_stats(
    check: &Check,
    planned_tests: &[(&Test, Vec<Condition>)],
) -> (Vec<String>, Vec<LimitOutcome>, PlanLimitStats) {
    let (errors, outcomes, (peak_formula_cache_entries, conditions_checked)) =
        inspect_plan_limits_inner(check, planned_tests);
    (
        errors,
        outcomes,
        PlanLimitStats {
            peak_formula_cache_entries,
            conditions_checked,
        },
    )
}

fn inspect_plan_limits_inner(
    check: &Check,
    planned_tests: &[(&Test, Vec<Condition>)],
) -> (Vec<String>, Vec<LimitOutcome>, (usize, usize)) {
    let has_three_predicate_limit = planned_tests.iter().any(|(test, _)| {
        test.expectations.iter().any(|stated| {
            matches!(
                stated.limit,
                Some(
                    expectation::Limit::Between(_)
                        | expectation::Limit::Within(_)
                        | expectation::Limit::WithinRelative(_)
                )
            )
        })
    });
    if !has_three_predicate_limit {
        return (Vec::new(), Vec::new(), (0, 0));
    }

    let prepared_formulas = prepare_formulas(check.spec);
    let empty_formulas =
        Formulas::of(&[], check.spec_file).expect("an empty formula list always converts");
    let empty_values = Values::new(&empty_formulas, check.spec_file);
    let empty_local = BTreeMap::new();

    // Index bench measurements and measurement types once for O(log M) lookup.
    let bench_types: BTreeMap<&str, &str> = check
        .bench
        .measurements
        .iter()
        .map(|i| (i.name.as_str(), i.r#type.name.as_str()))
        .collect();
    let type_results: BTreeMap<&str, &str> = check
        .types
        .iter()
        .filter(|t| check.pool.message_by_name(&t.result).is_some())
        .map(|t| (t.name.as_str(), t.result.as_str()))
        .collect();

    // Sparse caches bounded by the formulas actually reached (never
    // `formulas × signatures`):
    // - `invariant_formulas` holds reached formulas that never read a swept
    //   axis (resolved at most once across the entire spec).
    // - `axis_formulas` is a single reused working map cleared for each
    //   distinct swept-axis signature.
    let mut invariant_formulas: BTreeMap<usize, Option<BoundUnit>> = BTreeMap::new();
    let mut axis_formulas: BTreeMap<usize, Option<BoundUnit>> = BTreeMap::new();
    let mut peak_formula_cache_entries = 0usize;
    let mut conditions_checked = 0usize;

    let mut errors = Vec::new();
    let mut seen_errors = BTreeSet::new();
    let mut outcomes = Vec::new();

    for (test, conditions) in planned_tests {
        // Pre-convert every eligible 3-predicate limit's bounds once per test.
        let mut prepared_limits: Vec<(&Expectation, &'static str, PreparedLimit)> = Vec::new();
        for stated in &test.expectations {
            let Some((kind, prepared)) = prepare_limit(stated, &prepared_formulas.literals) else {
                continue;
            };
            prepared_limits.push((stated, kind, prepared));
        }
        if prepared_limits.is_empty() {
            continue;
        }

        let test_measures = classify_measures(test, &bench_types, &type_results);
        let (needed_formulas, needed_axes) =
            collect_needed(&prepared_limits, &prepared_formulas, &test_measures);
        let unique_conditions = deduplicate_conditions(conditions, &needed_axes);
        conditions_checked += unique_conditions.len();

        let mut decided_all = vec![!unique_conditions.is_empty(); prepared_limits.len()];
        let mut refused_any = vec![false; prepared_limits.len()];
        // Collect per-expectation refusals so errors are emitted strictly in
        // spec order (test order, then expectation order, then condition order)
        // even when an earlier signature refuses a later expectation first.
        let mut slot_errors: Vec<Vec<String>> = vec![Vec::new(); prepared_limits.len()];

        if let Some(&first_condition) = unique_conditions.first() {
            if !needed_formulas.is_empty() {
                let scope = Scope {
                    messages: check.messages,
                    condition: first_condition,
                    vdd: 0.0,
                    local: &empty_local,
                    formulas: &empty_values,
                    block: Some(check.block),
                };
                resolve_invariant_formulas(
                    &prepared_formulas,
                    &needed_formulas,
                    &scope,
                    &mut invariant_formulas,
                );
                peak_formula_cache_entries =
                    peak_formula_cache_entries.max(invariant_formulas.len());
            }

            let axis_needed: Vec<usize> = needed_formulas
                .iter()
                .copied()
                .filter(|&idx| prepared_formulas.depends_on_axis[idx])
                .collect();

            for condition in unique_conditions {
                axis_formulas.clear();
                let scope = Scope {
                    messages: check.messages,
                    condition,
                    vdd: 0.0,
                    local: &empty_local,
                    formulas: &empty_values,
                    block: Some(check.block),
                };
                if !axis_needed.is_empty() {
                    resolve_axis_formulas(
                        &prepared_formulas,
                        &axis_needed,
                        &scope,
                        &invariant_formulas,
                        &mut axis_formulas,
                    );
                    peak_formula_cache_entries = peak_formula_cache_entries
                        .max(invariant_formulas.len() + axis_formulas.len());
                }
                let resolver = Resolver {
                    check,
                    formula_indices: &prepared_formulas.indices,
                    formula_depends_on_axis: &prepared_formulas.depends_on_axis,
                    invariant_formulas: &invariant_formulas,
                    axis_formulas: &axis_formulas,
                    test_measures: &test_measures,
                    scope: &scope,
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
                                slot_errors[slot].push(formatted);
                            }
                        }
                    }
                }
            }
            axis_formulas.clear();
        }

        for errs in slot_errors {
            errors.extend(errs);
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

    (
        errors,
        outcomes,
        (peak_formula_cache_entries, conditions_checked),
    )
}

/// Keeps the first condition for each distinct unit tuple of `needed_axes`.
///
/// Nothing in the eligibility rule reads a condition's corner, temperature
/// value, supply value, sample number, gradient, or swept axis numeric value;
/// only the presence and unit of swept axes read by the test's 3-predicate
/// limits (directly or through their plain value formulas) can vary across
/// conditions. When `needed_axes` is empty, at most the first condition is
/// checked in O(1).
fn deduplicate_conditions<'a>(
    conditions: &'a [Condition],
    needed_axes: &BTreeSet<&str>,
) -> Vec<&'a Condition> {
    if conditions.is_empty() {
        return Vec::new();
    }
    if needed_axes.is_empty() {
        return vec![&conditions[0]];
    }
    let axes: Vec<&str> = needed_axes.iter().copied().collect();
    let mut seen: BTreeSet<Vec<Option<&str>>> = BTreeSet::new();
    let mut unique = Vec::new();
    for condition in conditions {
        let key: Vec<Option<&str>> = axes
            .iter()
            .map(|&axis| condition.swept_value(axis).map(|(_, unit)| unit))
            .collect();
        if seen.insert(key) {
            unique.push(condition);
        }
    }
    unique
}

enum MeasureKind<'a> {
    /// Non-population measure with a known result message in the descriptor pool.
    Scalar(&'a str),
    /// Population measure or one whose instance/type/result is unavailable (`Unknown`).
    Unknown,
}

fn classify_measures<'a>(
    test: &'a Test,
    bench_types: &BTreeMap<&str, &'a str>,
    type_results: &BTreeMap<&str, &'a str>,
) -> BTreeMap<&'a str, MeasureKind<'a>> {
    let mut measures = BTreeMap::new();
    for found in &test.measures {
        let kind = if found.population.is_some() {
            MeasureKind::Unknown
        } else {
            bench_types
                .get(found.instance.name.as_str())
                .and_then(|type_name| type_results.get(type_name))
                .map_or(MeasureKind::Unknown, |result| MeasureKind::Scalar(result))
        };
        measures.entry(found.name.as_str()).or_insert(kind);
    }
    measures
}

/// Pre-converted `Held::Value` (`formula::Value::Expression`) formulas of a
/// spec, indexed by name in O(log N), with literal aliases recorded in order.
struct PreparedFormulas<'a> {
    /// First-seen index of every formula in `spec.formulas` (matches
    /// `Formulas::index`).
    indices: BTreeMap<&'a str, usize>,
    /// Literal formulas (`Node::Number` or `Node::Quantity`, including aliases
    /// to earlier literal formulas), keyed by name (first-seen, matching
    /// `Formulas::in_place`).
    literals: BTreeMap<&'a str, Expr<Location>>,
    /// Pre-converted expression tree for each `formula::Value::Expression`
    /// formula; tables, keyed dicts, conditions, and unset formulas are `None`.
    trees: Vec<Option<Expr<Location>>>,
    /// Direct earlier formula indices (`< idx`) read by each plain value
    /// formula, in order, matching `Formulas::reads`.
    reads: Vec<Vec<usize>>,
    /// Swept axis names (`condition()["<axis>"]`) read directly by each plain
    /// value formula.
    direct_axes: Vec<Vec<String>>,
    /// True when a plain value formula reads a swept axis directly or
    /// transitively through an earlier formula.
    depends_on_axis: Vec<bool>,
}

/// Pre-converts `spec.formulas` in written order in O(N log N) time,
/// substituting earlier literal aliases in place just as `Formulas::new` does.
fn prepare_formulas(spec: &Spec) -> PreparedFormulas<'_> {
    let mut indices: BTreeMap<&str, usize> = BTreeMap::new();
    let mut literals: BTreeMap<&str, Expr<Location>> = BTreeMap::new();
    let mut trees = Vec::with_capacity(spec.formulas.len());
    let mut reads = Vec::with_capacity(spec.formulas.len());
    let mut direct_axes = Vec::with_capacity(spec.formulas.len());
    let mut depends_on_axis = Vec::with_capacity(spec.formulas.len());
    for (at, bound) in spec.formulas.iter().enumerate() {
        let is_first = !indices.contains_key(bound.name.as_str());
        if is_first {
            indices.insert(bound.name.as_str(), at);
        }
        let mut formula_reads = Vec::new();
        let mut formula_axes = Vec::new();
        let mut formula_depends_on_axis = false;
        let tree = match &bound.value {
            Some(formula::Value::Expression(expr)) => spec_format::tree(expr, false)
                .ok()
                .filter(|converted| converted.statistics.is_empty())
                .map(|mut converted| {
                    // Only literals bound above `at` are in `literals` so far.
                    substitute_literals(&mut converted.tree, &literals);
                    if is_first
                        && matches!(converted.tree.node, Node::Number(_) | Node::Quantity { .. })
                    {
                        literals.insert(bound.name.as_str(), converted.tree.clone());
                    }
                    for (path, _) in spec_format::names(&converted.tree) {
                        if let Some(axis) = spec_format::axis_of(path) {
                            formula_depends_on_axis = true;
                            if !formula_axes.iter().any(|seen: &String| seen == axis) {
                                formula_axes.push(axis.to_string());
                            }
                        } else if let [root] = path
                            && let Some(&read_idx) = indices.get(root.as_str())
                            && read_idx < at
                        {
                            if depends_on_axis[read_idx] {
                                formula_depends_on_axis = true;
                            }
                            if !formula_reads.contains(&read_idx) {
                                formula_reads.push(read_idx);
                            }
                        }
                    }
                    converted.tree
                }),
            _ => None,
        };
        trees.push(tree);
        reads.push(formula_reads);
        direct_axes.push(formula_axes);
        depends_on_axis.push(formula_depends_on_axis);
    }
    PreparedFormulas {
        indices,
        literals,
        trees,
        reads,
        direct_axes,
        depends_on_axis,
    }
}

/// Iteratively replaces every bare name of a literal formula in `tree` with
/// its literal node, matching `Formulas::in_place` in O(|tree| log N).
fn substitute_literals(tree: &mut Expr<Location>, literals: &BTreeMap<&str, Expr<Location>>) {
    if literals.is_empty() {
        return;
    }
    let mut stack = vec![tree];
    while let Some(expr) = stack.pop() {
        if let Node::Name(path) = &expr.node
            && let [name] = path.as_slice()
            && let Some(literal) = literals.get(name.as_str())
        {
            expr.node = literal.node.clone();
            continue;
        }
        match &mut expr.node {
            Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
            Node::Binary(_, left, right) => {
                stack.push(left);
                stack.push(right);
            }
            Node::Call(_, args) => stack.extend(args.iter_mut()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
}

/// Collects both the transitive set of formula indices and the set of swept
/// axis names read by `prepared_limits` (excluding names shadowed by
/// `test_measures`), iteratively without recursing across formulas, matching
/// `spec_format::Values::get`.
fn collect_needed<'a>(
    prepared_limits: &'a [(&Expectation, &'static str, PreparedLimit)],
    prepared: &'a PreparedFormulas<'_>,
    test_measures: &BTreeMap<&str, MeasureKind<'_>>,
) -> (BTreeSet<usize>, BTreeSet<&'a str>) {
    let mut stack = Vec::new();
    let mut needed_axes = BTreeSet::new();
    let mut seed_tree = |tree: &'a Expr<Location>| {
        for (path, _) in spec_format::names(tree) {
            if let Some(axis) = spec_format::axis_of(path) {
                needed_axes.insert(axis);
            } else if let [root] = path
                && !test_measures.contains_key(root.as_str())
                && let Some(&idx) = prepared.indices.get(root.as_str())
            {
                stack.push(idx);
            }
        }
    };
    for (_, _, limit) in prepared_limits {
        match limit {
            PreparedLimit::Between { low, high } => {
                if let Some(tree) = low {
                    seed_tree(tree);
                }
                if let Some(tree) = high {
                    seed_tree(tree);
                }
            }
            PreparedLimit::Within { target, tolerance } => {
                if let Some(tree) = target {
                    seed_tree(tree);
                }
                if let Some(tree) = tolerance {
                    seed_tree(tree);
                }
            }
            PreparedLimit::WithinRelative { target } => {
                if let Some(tree) = target {
                    seed_tree(tree);
                }
            }
        }
    }
    let mut needed_formulas = BTreeSet::new();
    while let Some(idx) = stack.pop() {
        if !needed_formulas.insert(idx) {
            continue;
        }
        for axis in &prepared.direct_axes[idx] {
            needed_axes.insert(axis.as_str());
        }
        stack.extend(prepared.reads[idx].iter().copied());
    }
    (needed_formulas, needed_axes)
}

/// Resolves every uncached axis-independent formula in `needed` in ascending
/// written order (`0..prepared.trees.len()`). Because `needed` is transitively
/// closed and an invariant formula only reads earlier invariant formulas, every
/// dependency is already in `invariant_formulas` and no recursion over formulas
/// occurs.
fn resolve_invariant_formulas(
    prepared: &PreparedFormulas<'_>,
    needed: &BTreeSet<usize>,
    scope: &Scope<'_>,
    invariant_formulas: &mut BTreeMap<usize, Option<BoundUnit>>,
) {
    for &idx in needed {
        if prepared.depends_on_axis[idx] || invariant_formulas.contains_key(&idx) {
            continue;
        }
        let unit = prepared.trees[idx].as_ref().and_then(|tree| {
            resolve_tree_with(tree, |path| {
                let [root, rest @ ..] = path else {
                    return None;
                };
                if let Some(&read_idx) = prepared.indices.get(root.as_str()) {
                    if !rest.is_empty() || read_idx >= idx {
                        return None;
                    }
                    return invariant_formulas.get(&read_idx).cloned().flatten();
                }
                resolve_framework_name(scope, path)
            })
        });
        invariant_formulas.insert(idx, unit);
    }
}

/// Resolves every axis-dependent formula in `axis_needed` (already sorted in
/// ascending written order) for one condition's swept-axis signature into the
/// reused working map `axis_formulas`. Earlier invariant dependencies come from
/// `invariant_formulas` and earlier axis-dependent dependencies come from
/// `axis_formulas`, with no recursion over formulas.
fn resolve_axis_formulas(
    prepared: &PreparedFormulas<'_>,
    axis_needed: &[usize],
    scope: &Scope<'_>,
    invariant_formulas: &BTreeMap<usize, Option<BoundUnit>>,
    axis_formulas: &mut BTreeMap<usize, Option<BoundUnit>>,
) {
    for &idx in axis_needed {
        let unit = prepared.trees[idx].as_ref().and_then(|tree| {
            resolve_tree_with(tree, |path| {
                let [root, rest @ ..] = path else {
                    return None;
                };
                if let Some(&read_idx) = prepared.indices.get(root.as_str()) {
                    if !rest.is_empty() || read_idx >= idx {
                        return None;
                    }
                    let table = if prepared.depends_on_axis[read_idx] {
                        &*axis_formulas
                    } else {
                        invariant_formulas
                    };
                    return table.get(&read_idx).cloned().flatten();
                }
                resolve_framework_name(scope, path)
            })
        });
        axis_formulas.insert(idx, unit);
    }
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
    literals: &BTreeMap<&str, Expr<Location>>,
) -> Option<(&'static str, PreparedLimit)> {
    match &stated.limit {
        Some(expectation::Limit::Between(range)) => Some((
            "between",
            PreparedLimit::Between {
                low: prepare_bound(range.low.as_option(), literals),
                high: prepare_bound(range.high.as_option(), literals),
            },
        )),
        Some(expectation::Limit::Within(tolerance)) => Some((
            "within",
            PreparedLimit::Within {
                target: prepare_bound(tolerance.target.as_option(), literals),
                tolerance: prepare_bound(tolerance.tolerance.as_option(), literals),
            },
        )),
        Some(expectation::Limit::WithinRelative(tolerance)) => Some((
            "within_relative",
            PreparedLimit::WithinRelative {
                target: prepare_bound(tolerance.target.as_option(), literals),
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
fn prepare_bound(
    expr: Option<&Expression>,
    literals: &BTreeMap<&str, Expr<Location>>,
) -> Option<Expr<Location>> {
    let expr = expr?;
    if expr.each {
        return None;
    }
    let mut converted = spec_format::tree(expr, true).ok()?;
    if !converted.statistics.is_empty() {
        return None;
    }
    substitute_literals(&mut converted.tree, literals);
    Some(converted.tree)
}

enum LimitCheck {
    Unknown,
    Accepted,
    Refused(String),
}

struct Resolver<'a> {
    check: &'a Check<'a>,
    formula_indices: &'a BTreeMap<&'a str, usize>,
    formula_depends_on_axis: &'a [bool],
    invariant_formulas: &'a BTreeMap<usize, Option<BoundUnit>>,
    axis_formulas: &'a BTreeMap<usize, Option<BoundUnit>>,
    test_measures: &'a BTreeMap<&'a str, MeasureKind<'a>>,
    scope: &'a Scope<'a>,
}

impl Resolver<'_> {
    fn check_limit(&self, stated: &Expectation, prepared: &PreparedLimit) -> LimitCheck {
        // Under `each(...)`, name the label as written (the template) rather
        // than expanding it.
        let label = &stated.label;
        match prepared {
            PreparedLimit::Between { low, high } => {
                let (Some(low_tree), Some(high_tree)) = (low.as_ref(), high.as_ref()) else {
                    return LimitCheck::Unknown;
                };
                let (Some(low_unit), Some(high_unit)) =
                    (self.resolve_bound(low_tree), self.resolve_bound(high_tree))
                else {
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
                    self.resolve_bound(target_tree),
                    self.resolve_bound(tol_tree),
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
                let Some(target_unit) = self.resolve_bound(target_tree) else {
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

    fn resolve_bound(&self, tree: &Expr<Location>) -> Option<BoundUnit> {
        resolve_tree_with(tree, |path| self.resolve_bound_name(path))
    }

    fn resolve_bound_name(&self, path: &[String]) -> Option<BoundUnit> {
        let [root, rest @ ..] = path else {
            return None;
        };
        // Non-population measure's non-crossed figure whose field states a
        // dimension other than `"any"`. Exact lengths (`ledare.Length`) are
        // always read in `"nm"` by the runner (`scope::length_of`), independent
        // of how the static checker types them.
        if let Some(measure) = self.test_measures.get(root.as_str()) {
            let MeasureKind::Scalar(result_message) = measure else {
                return None;
            };
            let reading =
                spec_format::read_path(&self.check.pool, result_message, root, rest, Across::Never)
                    .ok()?;
            if reading.crossed.is_some() || reading.condition {
                return None;
            }
            let unit = if reading.length {
                "nm".to_string()
            } else {
                reading.unit
            };
            if unit == quantity::ANY || quantity::check_unit(&unit).is_err() {
                return None;
            }
            let sources = if reading.number {
                Vec::new()
            } else {
                vec![(spec_format::shown(path), unit.clone())]
            };
            return Some(BoundUnit { unit, sources });
        }
        // Pre-resolved `Held::Value` formula lookup (no recursion).
        if let Some(&idx) = self.formula_indices.get(root.as_str()) {
            if !rest.is_empty() {
                return None;
            }
            let table = if self.formula_depends_on_axis[idx] {
                self.axis_formulas
            } else {
                self.invariant_formulas
            };
            return table.get(&idx).cloned().flatten();
        }
        resolve_framework_name(self.scope, path)
    }
}

/// Resolves a single expression tree's exact unit and provenance using `lookup`
/// for its leaf names. Single-expression AST depth is bounded by
/// `quantity::evaluator::MOST_DEPTH = 64` (and bracket nesting by
/// `quantity_from_python::MOST_NESTING = 32`).
fn resolve_tree_with(
    tree: &Expr<Location>,
    lookup: impl Fn(&[String]) -> Option<BoundUnit>,
) -> Option<BoundUnit> {
    let mut units: BTreeMap<Vec<String>, String> = BTreeMap::new();
    let mut named_sources: BTreeMap<Vec<String>, Vec<(String, String)>> = BTreeMap::new();
    for (path, _) in spec_format::names(tree) {
        if units.contains_key(path) {
            continue;
        }
        let resolved = lookup(path)?;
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

/// Resolves a framework name (`p()`, `r()`, `pdk()`, `condition()`,
/// `condition()["<axis>"]`, `layout()`, `process()`, `schematic()`) through
/// `Scope::named` on the same `Messages` and `BlockUnderTest` the run reads.
/// Unset or unreadable is `Unknown`, never an error.
fn resolve_framework_name(scope: &Scope<'_>, path: &[String]) -> Option<BoundUnit> {
    let [root, ..] = path else {
        return None;
    };
    let (value, is_number) = scope.named(path).ok()?;
    if quantity::check_unit(&value.unit).is_err() {
        return None;
    }
    let sources = match root.as_str() {
        PARAMETERS | REQUIREMENTS | PDK if !is_number => {
            vec![(spec_format::shown(path), value.unit.clone())]
        }
        PROCESS | LAYOUT => vec![(spec_format::shown(path), value.unit.clone())],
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
    if b.is_empty() {
        return a.to_vec();
    }
    if a.is_empty() {
        return b.to_vec();
    }
    let mut combined = a.to_vec();
    if a.len() + b.len() <= 8 {
        for source in b {
            if !combined.contains(source) {
                combined.push(source.clone());
            }
        }
        return combined;
    }
    let mut seen: BTreeSet<(&str, &str)> = a
        .iter()
        .map(|(name, unit)| (name.as_str(), unit.as_str()))
        .collect();
    for source in b {
        if seen.insert((source.0.as_str(), source.1.as_str())) {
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
    let mut positions: BTreeMap<&str, usize> = BTreeMap::new();
    for (name, unit) in sources {
        if let Some(&slot) = positions.get(name.as_str()) {
            let units = &mut grouped[slot].1;
            if !units.contains(&unit.as_str()) {
                units.push(unit.as_str());
            }
        } else {
            positions.insert(name.as_str(), grouped.len());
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
