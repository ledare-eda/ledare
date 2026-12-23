// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A test's resolved conditions grouped by a reduction over conditions
//! (proposals/done/spec_reductions.md, "Rules"; decisions/specs.md, "A reduction
//! over a test's conditions, ..."): the conditions alike in every axis that
//! it keeps, its `per`, form a group, and a group's members are the points
//! of the axes that it collapses, its `over`, each of the conditions that
//! have it. A point of an axis is its value in the test's conditions as the
//! runner resolves them, a supply above the PDK's cap at the cap; two values
//! equal in one unit are one point, a table of points' row by its columns'
//! values. Groups stand in the order of their first conditions, and a
//! group's members in the order of theirs, which names a tie and a value
//! that is no number.
//!
//! The rules that the plan holds before any solve: a test whose resolved
//! conditions hold one twice holds no reduction over conditions, as a group
//! has one member a point; and every group of a reduction covers the same
//! points of the collapsed axes, by their values, not their count, and at
//! least two.

use std::collections::BTreeMap;

use spec_format::Formulas;
use spec_format::axes::{self, TestAxes};
use spec_format::model::{AxisNames, Test};

use crate::conditions::Condition;

/// One axis's value at a condition, as a point compares it: a corner by its
/// name, a temperature in degC, a supply as its scale, and each name that an
/// axis of the block's own assigns by its value in the unit in which the
/// test's first condition states it, with its value and unit as stated.
#[derive(Clone, Debug)]
pub enum Value {
    Name(String),
    Temperature(f64),
    Supply(f64),
    Assigned(Vec<Assigned>),
}

/// A value that an axis of the block's own assigns: its name, its value in
/// the unit of the test's first condition's, and its value and unit as its
/// condition states it.
#[derive(Clone, Debug)]
pub struct Assigned {
    pub name: String,
    pub compared: f64,
    pub value: f64,
    pub unit: String,
}

impl PartialEq for Value {
    fn eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Name(a), Value::Name(b)) => a == b,
            (Value::Temperature(a), Value::Temperature(b))
            | (Value::Supply(a), Value::Supply(b)) => a == b,
            (Value::Assigned(a), Value::Assigned(b)) => {
                a.len() == b.len()
                    && a.iter()
                        .zip(b)
                        .all(|(a, b)| a.name == b.name && a.compared == b.compared)
            }
            _ => false,
        }
    }
}

impl Value {
    /// It in words, as an error names a point: `ss`, `-40 degC`, `1.1`,
    /// `5e-06 A`, `g2 = 0 1, common_mode = 0.5 1`.
    pub fn words(&self) -> String {
        match self {
            Value::Name(name) => name.clone(),
            Value::Temperature(t) => format!("{} degC", python_format::format_g(*t)),
            Value::Supply(scale) => python_format::format_g(*scale),
            Value::Assigned(values) if values.len() == 1 => {
                let one = &values[0];
                format!("{} {}", python_format::format_g(one.value), one.unit)
            }
            Value::Assigned(values) => values
                .iter()
                .map(|v| {
                    format!(
                        "{} = {} {}",
                        v.name,
                        python_format::format_g(v.value),
                        v.unit
                    )
                })
                .collect::<Vec<_>>()
                .join(", "),
        }
    }
}

/// A point of some of a test's axes: each axis's name and its value there.
pub type Point = Vec<(String, Value)>;

/// `point` in words: each axis by its name and its value, as `corner ss,
/// supply 1.1`; "the whole test" of a point of no axes.
pub fn words(point: &Point) -> String {
    if point.is_empty() {
        return "the whole test".to_string();
    }
    point
        .iter()
        .map(|(axis, value)| match value {
            Value::Assigned(values) if values.len() > 1 => format!("{axis} ({})", value.words()),
            _ => format!("{axis} {}", value.words()),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// `point`'s values in words, without its axes' names: `-40 degC`, of a
/// point of several axes `(-40 degC, 1.1)`.
pub fn values(point: &Point) -> String {
    match point.as_slice() {
        [(_, one)] => one.words(),
        several => format!(
            "({})",
            several
                .iter()
                .map(|(_, value)| value.words())
                .collect::<Vec<_>>()
                .join(", ")
        ),
    }
}

/// The values of a test's conditions on its axes (`TestAxes`): each
/// condition's point of every axis, in the test's conditions' order.
pub struct Points {
    pub axes: TestAxes,
    pub points: Vec<Point>,
}

impl Points {
    /// The points of `conditions`, a test's resolved, of axes `axes`; or
    /// why a value of an axis of the block's own doesn't convert to the
    /// unit of the first condition's.
    pub fn of(axes: TestAxes, conditions: &[Condition]) -> Result<Points, String> {
        // Each name that an axis of the block's own assigns, by its axis.
        let mut assigns: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (name, axis) in &axes.assigned {
            assigns
                .entry(axis.as_str())
                .or_default()
                .push(name.as_str());
        }
        let mut units: BTreeMap<&str, &str> = BTreeMap::new();
        if let Some(first) = conditions.first() {
            for (name, _, unit) in &first.values {
                units.insert(name.as_str(), unit.as_str());
            }
        }
        let mut points = Vec::with_capacity(conditions.len());
        for condition in conditions {
            let mut point = Vec::with_capacity(axes.axes.len());
            for axis in &axes.axes {
                let value = match axis.as_str() {
                    "corner" => Value::Name(condition.corner.clone()),
                    "passive_corner" => Value::Name(condition.passive_corner.clone()),
                    "temperature" => Value::Temperature(condition.temperature_c),
                    "supply" => Value::Supply(condition.supply_scale),
                    own => {
                        let mut values = Vec::new();
                        for name in assigns.get(own).map(Vec::as_slice).unwrap_or_default() {
                            let Some((value, unit)) = condition.swept_value(name) else {
                                continue;
                            };
                            let first = units.get(name).copied().unwrap_or(unit);
                            let compared = quantity::convert(value, unit, first)
                                .map_err(|why| format!("the axis {own}'s {name}: {why}"))?;
                            values.push(Assigned {
                                name: name.to_string(),
                                compared,
                                value,
                                unit: unit.to_string(),
                            });
                        }
                        Value::Assigned(values)
                    }
                };
                point.push((axis.clone(), value));
            }
            points.push(point);
        }
        Ok(Points { axes, points })
    }

    /// The point of condition `index` on `axes`, in their order.
    pub fn on(&self, index: usize, axes: &[String]) -> Point {
        axes.iter()
            .filter_map(|axis| {
                self.points[index]
                    .iter()
                    .find(|(found, _)| found == axis)
                    .cloned()
            })
            .collect()
    }

    /// The conditions of a test that hold one point twice: the first two.
    pub fn twice(&self) -> Option<(usize, usize)> {
        for (later, point) in self.points.iter().enumerate() {
            if let Some(earlier) = self.points[..later].iter().position(|found| found == point) {
                return Some((earlier, later));
            }
        }
        None
    }

    /// The groups of a reduction that keeps `per` and collapses `over`, in
    /// the order of their first conditions, each's members in theirs.
    pub fn groups(&self, over: &[String], per: &[String]) -> Vec<Group> {
        let mut groups: Vec<Group> = Vec::new();
        for index in 0..self.points.len() {
            let key = self.on(index, per);
            let point = self.on(index, over);
            let group = match groups.iter().position(|group| group.key == key) {
                Some(found) => &mut groups[found],
                None => {
                    groups.push(Group {
                        key,
                        members: Vec::new(),
                    });
                    groups.last_mut().expect("just pushed")
                }
            };
            match group
                .members
                .iter_mut()
                .find(|member| member.point == point)
            {
                Some(member) => member.conditions.push(index),
                None => group.members.push(Member {
                    point,
                    conditions: vec![index],
                }),
            }
        }
        groups
    }
}

/// A group of a reduction over conditions: its point of the axes that the
/// reduction keeps, and its members.
#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub key: Point,
    pub members: Vec<Member>,
}

/// A member of a group: its point of the axes that the reduction collapses,
/// and the conditions that have it, by their indices, the first of which
/// its value is read at.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub point: Point,
    pub conditions: Vec<usize>,
}

/// What a reduction over conditions of `test` names, as an error names it:
/// its expectation's label, or its derived value's name.
fn named(test: &Test, label: Option<&str>, derived: Option<&str>) -> String {
    match (label, derived) {
        (Some(label), _) => format!("test {}'s {label}", test.name),
        (_, Some(name)) => format!("test {}'s derived value {name}", test.name),
        _ => format!("test {}", test.name),
    }
}

/// Each reduction over conditions of `test`: its words, as an error names
/// it, its `over` and its `per`.
pub fn reductions(test: &Test) -> Vec<(String, &AxisNames, Option<&AxisNames>)> {
    let mut found = Vec::new();
    for entry in &test.derived {
        if let Some(over) = entry.over.as_option() {
            found.push((
                named(test, None, Some(&entry.name)),
                over,
                entry.per.as_option(),
            ));
        }
    }
    for expectation in &test.expectations {
        if let Some(over) = expectation.over.as_option() {
            found.push((
                named(test, Some(&expectation.label), None),
                over,
                expectation.per.as_option(),
            ));
        }
    }
    found
}

/// That `test`'s reductions over conditions hold to their rules at its
/// resolved conditions, `points`, of the spec's `formulas`: no condition
/// twice, and every group of each covering the same points of the axes
/// that it collapses, at least two; each refusal in words.
pub fn held(test: &Test, points: &Points, formulas: &Formulas) -> Vec<String> {
    let found = reductions(test);
    if found.is_empty() {
        return Vec::new();
    }
    if let Some((earlier, later)) = points.twice() {
        return vec![format!(
            "test {}'s conditions {} and {} are one point, {}, and a test that reduces over its conditions holds each once, as a group has one member a point: state it once",
            test.name,
            earlier,
            later,
            words(&points.points[earlier])
        )];
    }
    let mut errors = Vec::new();
    for (what, over, per) in found {
        let over = axes::names(over, formulas);
        let per = per
            .map(|per| axes::names(per, formulas))
            .unwrap_or_default();
        let groups = points.groups(&over, &per);
        let collapsed = over.join(", ");
        for group in &groups {
            if group.members.len() < 2 {
                errors.push(format!(
                    "{what}: its group at {} has one point of {collapsed}, {}, and a reduction over conditions takes at least two",
                    words(&group.key),
                    values(&group.members[0].point)
                ));
            }
        }
        let first = &groups[0];
        for group in &groups[1..] {
            let alike = group.members.len() == first.members.len()
                && group
                    .members
                    .iter()
                    .all(|member| first.members.iter().any(|m| m.point == member.point));
            if !alike {
                let listed = |group: &Group| {
                    let points: Vec<String> = group
                        .members
                        .iter()
                        .map(|member| values(&member.point))
                        .collect();
                    match points.as_slice() {
                        [] => String::new(),
                        [one] => one.clone(),
                        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
                    }
                };
                errors.push(format!(
                    "{what}: its groups cover unlike points of {collapsed}, {} at {} but {} at {}, and every group covers the same points of the axes that it collapses, as one claim: a spec that reduces over unlike sets states each as a test of its own",
                    listed(first),
                    words(&first.key),
                    listed(group),
                    words(&group.key)
                ));
                break;
            }
        }
    }
    errors
}

/// That `test`'s `after_layout` subset, its conditions by their indices in
/// `points`, runs each group of each of its reductions over conditions whole
/// or not at all: so that a group after layout covers the points that it
/// covers before layout, one claim under its label at both stages, the
/// subset dropping whole groups alone; each refusal in words.
pub fn whole_after_layout(
    test: &Test,
    points: &Points,
    formulas: &Formulas,
    subset: &[usize],
) -> Vec<String> {
    whole(test, points, formulas, subset, |run, of, key| {
        format!(
            "after_layout runs {run} of the {of} conditions of its group at {key} and not the rest, and a reduction over conditions after layout covers the points that it covers before layout: narrow after layout by whole groups, the axes that it keeps, or give the reduction a test of its own"
        )
    })
}

/// That `test`'s `run_only` mark, the conditions that the check runs by
/// their indices in `points` (`run`), runs each group of each of its
/// reductions over conditions whole or not at all: so that a reading's
/// figure under a label reduces the points that the whole check's does at
/// each group that it runs, the mark dropping whole groups alone; each
/// refusal in words.
pub fn whole_marked(
    test: &Test,
    points: &Points,
    formulas: &Formulas,
    run: &[usize],
) -> Vec<String> {
    whole(test, points, formulas, run, |run, of, key| {
        format!(
            "run_only runs {run} of the {of} conditions of its group at {key} and not the rest, and a reduction over conditions reduces each group whole: mark it by whole groups, the axes that it keeps"
        )
    })
}

/// Each refusal of a group of a reduction over conditions of `test` that
/// `subset` runs part of, its conditions by their indices in `points`, in
/// the words of `said`, of the conditions run, of the group's, and of the
/// group's key: one a reduction, of its first such group.
fn whole(
    test: &Test,
    points: &Points,
    formulas: &Formulas,
    subset: &[usize],
    said: impl Fn(usize, usize, String) -> String,
) -> Vec<String> {
    let mut errors = Vec::new();
    for (what, over, per) in reductions(test) {
        let over = axes::names(over, formulas);
        let per = per
            .map(|per| axes::names(per, formulas))
            .unwrap_or_default();
        for group in points.groups(&over, &per) {
            let conditions: Vec<usize> = group
                .members
                .iter()
                .flat_map(|member| member.conditions.iter().copied())
                .collect();
            let run = conditions.iter().filter(|c| subset.contains(c)).count();
            if run > 0 && run < conditions.len() {
                errors.push(format!(
                    "{what}: {}",
                    said(run, conditions.len(), words(&group.key))
                ));
                break;
            }
        }
    }
    errors
}
