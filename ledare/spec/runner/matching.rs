// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! Which of a test's conditions a set of conditions chooses: a look's
//! `where` (ledare/spec/look) and a spec's `run_only` mark (`plan`), each by
//! the axes that each of its branches names alone, so that
//! `corners("tt")` chooses every condition of the test's at tt, whatever
//! its temperature and supply. Of the runner's crate, not the fixtures',
//! which the sign-off checks' programs link, so that a change here reruns
//! none of their actions.

use spec_format::axes::TestAxes;
use spec_format::model::Axis;
use spec_format::{Expanded, Factor};

use crate::conditions::Condition;

/// The branches of `expanded`, a look's `where`'s conditions or a `run_only`
/// mark's: each product of the sum that it is, in their order, a factor that
/// is a sum of its own, a formula that adds products, distributed over the
/// product's other factors, so that each branch is a product of axes alone,
/// which name the axes that it chooses by. `temperatures(-40) * either`,
/// where `either = corners("ss") + corners("tt")`, is two branches,
/// `temperatures(-40) * corners("ss")` and `temperatures(-40) *
/// corners("tt")`, whose conditions are where's, each branch's in the order
/// that the runner resolves them.
pub fn branches(expanded: &Expanded) -> Vec<Vec<Axis>> {
    let mut found = Vec::new();
    for product in &expanded.products {
        let mut partial: Vec<Vec<Axis>> = vec![Vec::new()];
        for factor in product {
            let options = match factor {
                Factor::Axis(axis) => vec![vec![axis.clone()]],
                Factor::Sum(sum) => branches(sum),
            };
            partial = partial
                .iter()
                .flat_map(|before| {
                    options.iter().map(move |option| {
                        let mut after = before.clone();
                        after.extend(option.iter().cloned());
                        after
                    })
                })
                .collect();
        }
        found.extend(partial);
    }
    found
}

/// Whether `call`, a test's condition, agrees with `choice`, a condition of
/// a look's `where`'s or a `run_only` mark's, on every axis that it names,
/// `named`: the condition's own, and each name that an axis of the block's
/// own assigns, a value of one dimension in either's unit.
pub fn agrees(call: &Condition, choice: &Condition, named: &TestAxes) -> bool {
    let own = named.axes.iter().all(|axis| match axis.as_str() {
        "corner" => call.corner == choice.corner,
        "passive_corner" => call.passive_corner == choice.passive_corner,
        "temperature" => call.temperature_c == choice.temperature_c,
        "supply" => call.supply_scale == choice.supply_scale,
        _ => true,
    });
    own && named.assigned.keys().all(|name| {
        let value = |condition: &Condition| {
            condition
                .values
                .iter()
                .find(|(found, _, _)| found == name)
                .map(|(_, value, unit)| (*value, unit.clone()))
        };
        match (value(call), value(choice)) {
            (Some((a, a_unit)), Some((b, b_unit))) => same(a, &a_unit, b, &b_unit),
            _ => false,
        }
    })
}

/// Whether `a` in `a_unit` and `b` in `b_unit` are one value: of one unit,
/// equal, else equal as `b` converts to `a`'s unit, to a double's rounding.
fn same(a: f64, a_unit: &str, b: f64, b_unit: &str) -> bool {
    if a_unit == b_unit {
        return a == b;
    }
    quantity::convert(b, b_unit, a_unit)
        .is_ok_and(|converted| (converted - a).abs() <= 1e-12 * a.abs().max(converted.abs()))
}
