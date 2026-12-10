// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A report's summaries of its expectations (`ledare.ExpectationSummary`),
//! a label's worst measurement with its counts, and the one check of a
//! label's units that every summary passes through (decisions/specs.md, "A
//! margin is the signed distance from the value to the bound that applies,
//! ..." and "A measurement's figures reach the core as quantities, ..."), as
//! reports.py made them: labels in the order of Python's dicts, sorted as
//! its tuples of strs sort, by code point, as Rust's strs sort by their
//! UTF-8 bytes, and its errors' words.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use buffa::MessageField;
use expectations::order;
use measurement_rust_proto::ledare::Measurement;
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport, TestError};

use crate::Error;

/// An expectation of a report: its test, the spec's method, and its label.
pub type Key<'a> = (&'a str, &'a str);

/// `items`, each a key and a value, by their keys: each key once, in the
/// order in which an item first names it, with its items' values in their
/// order, as `dict.setdefault(key, []).append(value)` groups them.
pub fn grouped<K: Copy + Eq + Hash, V>(
    items: impl IntoIterator<Item = (K, V)>,
) -> Vec<(K, Vec<V>)> {
    let mut groups: Vec<(K, Vec<V>)> = Vec::new();
    let mut at: HashMap<K, usize> = HashMap::new();
    for (key, value) in items {
        let index = *at.entry(key).or_insert_with(|| {
            groups.push((key, Vec::new()));
            groups.len() - 1
        });
        groups[index].1.push(value);
    }
    groups
}

/// `measurements` by their tests and labels, in their order
/// (reports.py's `by_label`).
pub fn by_label(measurements: &[Measurement]) -> Vec<(Key<'_>, Vec<&Measurement>)> {
    grouped(
        measurements
            .iter()
            .map(|m| ((m.test.as_str(), m.label.as_str()), m)),
    )
}

/// Of each label whose `measurements` are in more than one unit but held to
/// limits that the checker types in one (`Measurement.typed_unit`), into
/// which every one of their units converts within its kind, that typed
/// unit, by its test and label: the unit that the label is recorded in,
/// each of its records converted into it (`into_label_units`;
/// decisions/specs.md, "A label is recorded in one unit, ..."). A label
/// whose records take one unit keeps it, and one whose records are typed in
/// two units, or of which one records no typed unit, or whose units don't
/// convert within their kind, is left to `unit_problems`.
pub fn label_units<'m>(
    measurements: impl IntoIterator<Item = &'m Measurement>,
) -> HashMap<(String, String), String> {
    let groups = grouped(
        measurements
            .into_iter()
            .map(|m| ((m.test.as_str(), m.label.as_str()), m)),
    );
    let mut found = HashMap::new();
    for ((test, label), measured) in groups {
        let mut units: Vec<&str> = Vec::new();
        let mut typed: Vec<&str> = Vec::new();
        for m in &measured {
            if !units.contains(&m.unit.as_str()) {
                units.push(&m.unit);
            }
            if !typed.contains(&m.typed_unit.as_str()) {
                typed.push(&m.typed_unit);
            }
        }
        let [into] = typed.as_slice() else {
            continue;
        };
        if units.len() < 2
            || into.is_empty()
            || !measured.iter().all(|m| m.quantity)
            || !units.iter().all(|unit| {
                expectations::recording::converts_within_kind(unit, into).unwrap_or(false)
            })
        {
            continue;
        }
        found.insert((test.to_owned(), label.to_owned()), (*into).to_owned());
    }
    found
}

/// `measurement`, recorded in its unit, as it is recorded in `into`, a unit
/// of its kind: its value, its limit's bounds, its statistic's estimate and
/// every member's figures converted, and its margin converted as the
/// difference that it is; its verdict and its relative margin kept as its
/// expectation evaluated them, as a conversion is how a record is shown and
/// never what it judged, and a relative margin is of its dimension's
/// normative unit where its limit has no size (`limits::margins_in`), so
/// that the label's counts and its worst stay its records'.
pub fn into_unit(measurement: &mut Measurement, into: &str) -> Result<(), Error> {
    use measurement_rust_proto::ledare::limit::Kind;
    let from = measurement.unit.clone();
    if from == into {
        return Ok(());
    }
    let named = format!("{}/{}", measurement.test, measurement.label);
    let failed = |error: quantity::Error| Error(format!("{named}: {error}"));
    let convert = |value: f64| -> Result<f64, Error> {
        quantity::convert(value, &from, into).map_err(failed)
    };
    let (differences, into_differences) = (
        quantity::difference_unit(&from).map_err(failed)?,
        quantity::difference_unit(into).map_err(failed)?,
    );
    measurement.margin =
        quantity::convert(measurement.margin, &differences, &into_differences).map_err(failed)?;
    measurement.value = convert(measurement.value)?;
    if let Some(limit) = measurement.limit.as_option_mut() {
        match &mut limit.kind {
            Some(Kind::AtLeast(bound) | Kind::AtMost(bound)) => *bound = convert(*bound)?,
            Some(Kind::Between(range)) => {
                range.low = convert(range.low)?;
                range.high = convert(range.high)?;
            }
            None => {}
        }
    }
    if let Some(sampled) = measurement.sampled.as_option_mut() {
        sampled.estimate = convert(sampled.estimate)?;
    }
    if let Some(every) = measurement.every.as_option_mut() {
        for member in &mut every.members {
            member.value = convert(member.value)?;
            if let Some(estimate) = member.estimate.as_mut() {
                *estimate = convert(*estimate)?;
            }
        }
    }
    measurement.unit = into.to_owned();
    Ok(())
}

/// Each of `measurements` whose label `units` names converted into its
/// unit (`label_units`, `into_unit`).
pub fn into_label_units(
    measurements: &mut [Measurement],
    units: &HashMap<(String, String), String>,
) -> Result<(), Error> {
    if units.is_empty() {
        return Ok(());
    }
    for measurement in measurements {
        if let Some(into) = units.get(&(measurement.test.clone(), measurement.label.clone())) {
            into_unit(measurement, into)?;
        }
    }
    Ok(())
}

/// A count as an `int32` field takes it, or the error in the words with
/// which Python's protobuf refuses one out of its range.
pub fn int32(count: i64) -> Result<i32, Error> {
    i32::try_from(count).map_err(|_| Error(format!("Value out of range: {count}")))
}

/// The summary of `measurements`, all of `test`'s `label`: whether they
/// all passed, how many there are and how many failed, and the worst of
/// them (`order::worst`); an error of none, as Python's `min` raises.
pub fn summary(
    test: &str,
    label: &str,
    measurements: &[&Measurement],
) -> Result<ExpectationSummary, Error> {
    let failures = measurements.iter().filter(|m| !m.passed).count();
    let worst = order::worst(measurements)
        .ok_or_else(|| Error("min() iterable argument is empty".to_owned()))?;
    Ok(ExpectationSummary {
        test: test.to_owned(),
        label: label.to_owned(),
        passed: failures == 0,
        evaluations: int32(measurements.len() as i64)?,
        failures: int32(failures as i64)?,
        worst: MessageField::some(measurements[worst].clone()),
        ..Default::default()
    })
}

/// A unit as a refusal names it: "" is "no unit".
fn named(unit: &str) -> &str {
    if unit.is_empty() { "no unit" } else { unit }
}

/// Each expectation whose `measurements` are held to limits that the
/// checker types in more than one unit (`Measurement.typed_unit`), or are
/// in more than one unit, or are quantities at some conditions and numbers
/// at others, or are of a test's conditions and of groups of them alike,
/// with why that fails it, in the order in which they first name it: a
/// label's measurements are typed in one unit and recorded in one, all
/// quantities or none, and of one kind, so that its worst and the tables
/// compare them alike and a reader counts them as conditions or as groups.
/// Units are compared as recorded, "" and any other apart, and a
/// measurement that records no typed unit is compared by its unit alone.
/// A label typed in two units, or of two kinds, is one that the checker
/// can't see before a run, of `each(...)` over keys that only the
/// measurements know (proposals/done/spec_reductions.md, step 5), and so is
/// a label recorded in two units whose limits' units the run alone gives
/// (decisions/specs.md, "A label is recorded in one unit, ...").
pub fn unit_problems(measurements: &[Measurement]) -> Vec<(Key<'_>, String)> {
    problems(by_label(measurements))
}

/// `unit_problems` of records grouped by the test and label that each is
/// of.
fn problems<'m>(groups: Vec<(Key<'m>, Vec<&'m Measurement>)>) -> Vec<(Key<'m>, String)> {
    let mut found = Vec::new();
    for ((test, label), measured) in groups {
        // Its units in their sorted order, as recorded, so that the words of
        // a merge are the same however its shards came.
        let mut units: Vec<&str> = Vec::new();
        for m in &measured {
            if !units.contains(&m.unit.as_str()) {
                units.push(&m.unit);
            }
        }
        units.sort_unstable();
        // The units that the checker typed their limits in, of those that
        // record one, sorted alike.
        let mut typed: Vec<&str> = Vec::new();
        for m in &measured {
            if !m.typed_unit.is_empty() && !typed.contains(&m.typed_unit.as_str()) {
                typed.push(&m.typed_unit);
            }
        }
        typed.sort_unstable();
        if let [first @ .., last] = typed.as_slice()
            && !first.is_empty()
        {
            found.push((
                (test, label),
                format!(
                    "{test}/{label} is held to limits that the checker types in {} and in {last}: \
                     a label is recorded in one unit, so expectations that share it state their \
                     limits in one",
                    first.join(", ")
                ),
            ));
        } else if let [first @ .., last] = units.as_slice()
            && !first.is_empty()
        {
            let earlier: Vec<&str> = first.iter().copied().map(named).collect();
            found.push((
                (test, label),
                format!(
                    "{test}/{label} is recorded in {} and in {}: a label's measurements \
                     are in one unit at every condition, its limit's",
                    earlier.join(", "),
                    named(last)
                ),
            ));
        } else if measured.iter().any(|m| m.quantity) && measured.iter().any(|m| !m.quantity) {
            found.push((
                (test, label),
                format!(
                    "{test}/{label} is recorded as a quantity at some conditions and as a \
                     number at others: a label's measurements are all quantities or none"
                ),
            ));
        } else if measured.iter().any(|m| m.group.is_set())
            && measured.iter().any(|m| !m.group.is_set())
        {
            found.push((
                (test, label),
                format!(
                    "{test}/{label} is recorded at the test's conditions and at groups of \
                     them, of a reduction over conditions: a label's measurements are of one \
                     kind, so give each kind a label of its own, as of an each(...) whose key \
                     names another expectation's label"
                ),
            ));
        }
    }
    found
}

/// Each expectation of `records` that `unit_problems` finds, as a refusal
/// records it (`record_refusals`): its test and label, why, and, where its
/// records are of one expectation held at groups alone, that expectation's
/// position (`TestError.expectation`), in the order of their tests and
/// labels.
pub type Refusals = Vec<((String, String), String, Option<i32>)>;

/// The refusals of `records` (`Refusals`), each by the test and label that
/// it is of: a report's measurements, or of a merge, every shard's
/// measurements and the worst of each summary that it counts by, so that a
/// shard that holds a label's summary alone is held to one unit as its
/// measurements would be.
pub fn refusals<'m>(records: impl IntoIterator<Item = (Key<'m>, &'m Measurement)>) -> Refusals {
    let groups = grouped(records);
    let owners: HashMap<Key, Option<i32>> = groups
        .iter()
        .map(|(key, measured)| {
            let mut of: Vec<i32> = Vec::new();
            for m in measured {
                if m.group.is_set() && !of.contains(&m.group.expectation) {
                    of.push(m.group.expectation);
                }
            }
            let one = match of.as_slice() {
                [only] if measured.iter().all(|m| m.group.is_set()) => Some(*only),
                _ => None,
            };
            (*key, one)
        })
        .collect();
    let mut found: Refusals = problems(groups)
        .into_iter()
        .map(|(key, why)| {
            let owner = owners.get(&key).copied().flatten();
            ((key.0.to_owned(), key.1.to_owned()), why, owner)
        })
        .collect();
    found.sort();
    found
}

/// Records, as an error of its test, each of `refusals` (`refusals`), of no
/// condition, with its label (`TestError.label`), whose line alone it is
/// of, and its expectation's position where it has one: once, made again of
/// the records, so that a merge of shards that each found it, in any order,
/// says it once and alike; drops its summary, so that no worst of them is
/// read; and returns them, by test and label.
pub fn record_refusals(report: &mut SpecReport, refusals: Refusals) -> HashSet<(String, String)> {
    let refused: HashSet<(String, String)> =
        refusals.iter().map(|(key, _, _)| key.clone()).collect();
    if refused.is_empty() {
        return refused;
    }
    report
        .expectations
        .retain(|s| !refused.contains(&(s.test.clone(), s.label.clone())));
    // A refusal's error, of its test and label, which a shard recorded:
    // made again below, once.
    report.errors.retain(|e| {
        !(e.condition.is_unset()
            && e.group_conditions.is_empty()
            && refused.contains(&(e.test.clone(), e.label.clone())))
    });
    report.errors.extend(
        refusals
            .into_iter()
            .map(|((test, label), message, expectation)| TestError {
                test,
                message,
                label,
                expectation,
                ..Default::default()
            }),
    );
    refused
}

/// Records, as an error of its test, each expectation of `report` that
/// `unit_problems` finds of its measurements (`refusals`,
/// `record_refusals`). Every summary of a report, a run's, a shard's or a
/// merge's, is held so (`summarize`, and the crate `reading`'s
/// `merges::merge`, which holds its shards' summaries' worsts too).
pub fn refuse_mixed_units(report: &mut SpecReport) -> HashSet<(String, String)> {
    let found = refusals(
        report
            .measurements
            .iter()
            .map(|m| ((m.test.as_str(), m.label.as_str()), m)),
    );
    record_refusals(report, found)
}

/// Fills in `report`'s summaries from its measurements, in place of any it
/// had, one for each of their tests and labels, sorted by them, but of a
/// label that `refuse_mixed_units` refuses, which it records as its test's
/// error instead, so that no worst of them is read; first, each label whose
/// records are in two units of its typed unit's kind converted into it
/// (`label_units`).
pub fn summarize(report: &mut SpecReport) -> Result<(), Error> {
    let units = label_units(&report.measurements);
    into_label_units(&mut report.measurements, &units)?;
    let refused = refuse_mixed_units(report);
    let mut groups = by_label(&report.measurements);
    groups.sort_by_key(|(key, _)| *key);
    let mut summaries = Vec::with_capacity(groups.len());
    for ((test, label), measured) in groups {
        if !refused.contains(&(test.to_owned(), label.to_owned())) {
            summaries.push(summary(test, label, &measured)?);
        }
    }
    report.expectations = summaries;
    Ok(())
}

#[cfg(test)]
#[path = "summaries_tests.rs"]
mod tests;
