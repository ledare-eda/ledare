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

/// Each expectation whose `measurements` are in more than one unit, or are
/// quantities at some conditions and numbers at others, or are of a test's
/// conditions and of groups of them alike, with why that fails it, in the
/// order in which they first name it: a label's measurements are in one
/// unit at every condition, its limit's, all quantities or none, and of one
/// kind, so that its worst and the tables compare them alike and a reader
/// counts them as conditions or as groups. Units are compared as recorded,
/// "" and any other apart. A label of two kinds is one that the checker
/// can't see before a run, of `each(...)` over keys that only the
/// measurements know (proposals/spec_reductions.md, step 5).
pub fn unit_problems(measurements: &[Measurement]) -> Vec<(Key<'_>, String)> {
    let mut found = Vec::new();
    for ((test, label), measured) in by_label(measurements) {
        let mut units: Vec<&str> = Vec::new();
        for m in &measured {
            if !units.contains(&m.unit.as_str()) {
                units.push(&m.unit);
            }
        }
        if let [first @ .., last] = units.as_slice()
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

/// Records, as an error of its test, each expectation of `report` that
/// `unit_problems` finds, in the order of their tests and labels, once, as
/// a report merged from one that records it already has it, of no
/// condition, and of shards that each found it the first's alone; of a
/// label of two kinds, at the test's conditions and at groups of them,
/// with the label (`TestError.label`), whose line alone it is of; drops
/// its summary, so that no worst of them is read; and returns them, by
/// test and label. Every summary of a report, a run's, a shard's or a
/// merge's, passes through it (`summarize`, and the crate `reading`'s
/// `merges::merge`).
pub fn refuse_mixed_units(report: &mut SpecReport) -> HashSet<(String, String)> {
    let mut problems: Vec<((String, String), String)> = unit_problems(&report.measurements)
        .into_iter()
        .map(|((test, label), why)| ((test.to_owned(), label.to_owned()), why))
        .collect();
    let refused: HashSet<(String, String)> = problems.iter().map(|(key, _)| key.clone()).collect();
    if refused.is_empty() {
        return refused;
    }
    report
        .expectations
        .retain(|s| !refused.contains(&(s.test.clone(), s.label.clone())));
    problems.sort();
    // Each problem's error once, the first that a shard recorded.
    let said: HashSet<(&str, &str)> = problems
        .iter()
        .map(|((test, _), message)| (test.as_str(), message.as_str()))
        .collect();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    report.errors.retain(|e| {
        e.condition.is_set()
            || !said.contains(&(e.test.as_str(), e.message.as_str()))
            || seen.insert((e.test.clone(), e.message.clone()))
    });
    // Of a label of two kinds, the label, as `unit_problems` finds it.
    let kinds: HashSet<(String, String)> = by_label(&report.measurements)
        .into_iter()
        .filter(|(_, measured)| {
            measured.iter().any(|m| m.group.is_set()) && measured.iter().any(|m| !m.group.is_set())
        })
        .map(|((test, label), _)| (test.to_owned(), label.to_owned()))
        .collect();
    let recorded: HashSet<(&str, &str)> = report
        .errors
        .iter()
        .filter(|e| e.condition.is_unset())
        .map(|e| (e.test.as_str(), e.message.as_str()))
        .collect();
    let added: Vec<TestError> = problems
        .into_iter()
        .filter(|((test, _), message)| !recorded.contains(&(test.as_str(), message.as_str())))
        .map(|((test, label), message)| {
            let label = if kinds.contains(&(test.clone(), label.clone())) {
                label
            } else {
                String::new()
            };
            TestError {
                test,
                message,
                label,
                ..Default::default()
            }
        })
        .collect();
    report.errors.extend(added);
    refused
}

/// Fills in `report`'s summaries from its measurements, in place of any it
/// had, one for each of their tests and labels, sorted by them, but of a
/// label that `refuse_mixed_units` refuses, which it records as its test's
/// error instead, so that no worst of them is read.
pub fn summarize(report: &mut SpecReport) -> Result<(), Error> {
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
