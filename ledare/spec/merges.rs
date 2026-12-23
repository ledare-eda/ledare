// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The reports of a check's shards merged into one, without losing any
//! shard's worst case or count (decisions/specs.md, "A margin is the signed
//! distance from the value to the bound that applies, ..."), as reading.py's
//! `merge` and reports.py's `combined` made them: the checks and their
//! labels in the order in which the shards first name them, each repeated
//! field in the shards' order, a report's other fields its first shard's,
//! and its errors' words.

use std::borrow::Cow;
use std::collections::HashMap;

use buffa::MessageField;
use expectations::order;
use measurement_rust_proto::ledare::Measurement;
use reports::summaries::{self, Key, int32};
use spec_report_rust_proto::ledare::{ExpectationSummary, SpecReport};

use crate::Error;

/// What a shard holds of a label: its summary, if any, and its
/// measurements of the label.
pub type Shard<'a> = (Option<&'a ExpectationSummary>, Vec<&'a Measurement>);

/// Whether a shard's measurements are all of its label's: unless they are
/// fewer than its summary counts, as of a report merged from one without
/// them.
fn whole(given: Option<&ExpectationSummary>, measurements: &[&Measurement]) -> bool {
    !measurements.is_empty()
        && given.is_none_or(|given| measurements.len() as i64 >= i64::from(given.evaluations))
}

/// The summary of `test`'s `label` over `shards`, as a merge of a check's
/// shards makes it. Where every shard holds its measurements, it is
/// theirs, as `summaries::summarize` makes it. Else each shard's counts
/// are combined, of its measurements where it holds them, else of its
/// summary, and the worst is the least of their worsts where they are
/// ranked alike, by relative margin or by margin, which gives what the
/// measurements would, as a label's measurements are all marked or none
/// (`summaries::unit_problems`). Where some are ranked by relative margin
/// and others by margin, the summaries can't give the worst of all the
/// measurements, and it is an error, as it is where no shard has either.
/// Every report that a check writes holds its measurements; summaries
/// alone are tables' fixtures'.
pub fn combined(test: &str, label: &str, shards: &[Shard]) -> Result<ExpectationSummary, Error> {
    if shards
        .iter()
        .all(|(given, measured)| whole(*given, measured))
    {
        let all: Vec<&Measurement> = shards
            .iter()
            .flat_map(|(_, measured)| measured.iter().copied())
            .collect();
        return summaries::summary(test, label, &all).map_err(Error::from);
    }
    let mut parts: Vec<(Cow<ExpectationSummary>, bool)> = Vec::new();
    for (given, measured) in shards {
        if whole(*given, measured) {
            let made = summaries::summary(test, label, measured)?;
            parts.push((Cow::Owned(made), order::by_margin(measured)));
        } else if let Some(given) = given {
            parts.push((Cow::Borrowed(given), given.worst.no_relative_margin));
        }
    }
    // None where no shard holds the label, which no merge gives.
    let Some(by_margin) = parts.first().map(|(_, by_margin)| *by_margin) else {
        return Err(Error(format!("{test}/{label}: no shard holds it")));
    };
    if parts.iter().any(|(_, ranked)| *ranked != by_margin) {
        return Err(Error(format!(
            "{test}/{label}: its shards' summaries can't be merged without their \
             measurements, as some rank them by relative margin and some by margin, \
             whose worst of all only the measurements give"
        )));
    }
    let failures: i64 = parts.iter().map(|(part, _)| i64::from(part.failures)).sum();
    let evaluations: i64 = parts
        .iter()
        .map(|(part, _)| i64::from(part.evaluations))
        .sum();
    let worsts: Vec<&Measurement> = parts.iter().map(|(part, _)| &*part.worst).collect();
    let worst = order::least(&worsts, by_margin)
        .ok_or_else(|| Error("min() iterable argument is empty".to_owned()))?;
    Ok(ExpectationSummary {
        test: test.to_owned(),
        label: label.to_owned(),
        passed: parts.iter().all(|(part, _)| part.passed),
        evaluations: int32(evaluations)?,
        failures: int32(failures)?,
        worst: MessageField::some(worsts[worst].clone()),
        ..Default::default()
    })
}

/// What `report` holds of each of its labels, in the order in which its
/// summaries, then its measurements, first name them: its summary of the
/// label, the last where it has several, and its measurements of it.
fn shards_of(report: &SpecReport) -> Vec<(Key<'_>, Shard<'_>)> {
    let mut keys: Vec<Key> = Vec::new();
    let mut given: HashMap<Key, &ExpectationSummary> = HashMap::new();
    for summary in &report.expectations {
        let key = (summary.test.as_str(), summary.label.as_str());
        if given.insert(key, summary).is_none() {
            keys.push(key);
        }
    }
    let mut measured: HashMap<Key, Vec<&Measurement>> = HashMap::new();
    for (key, of_label) in summaries::by_label(&report.measurements) {
        if !given.contains_key(&key) {
            keys.push(key);
        }
        measured.insert(key, of_label);
    }
    keys.into_iter()
        .map(|key| {
            let of_label = measured.remove(&key).unwrap_or_default();
            (key, (given.get(&key).copied(), of_label))
        })
        .collect()
}

/// The reports of each check, its shards' combined: one report per block,
/// PDK, module and netlist, in the order in which `reports` first name
/// them, its first shard's with every shard's measurements and errors,
/// each expectation's summary that of all its shards (`combined`), in the
/// order in which they first name it, but of a label that the one check of
/// a label's units refuses, of every shard's measurements and its
/// summaries' worsts, before any is combined (`summaries::refusals`), so
/// that a label recorded in more than one unit has no summary but its
/// error, once, however its shards came, its summaries alone too; first,
/// each label whose records, of all the shards, are in two units of its
/// typed unit's kind converted into it, as a whole run's summary converts
/// them (`summaries::label_units`). An error where a check's shards have different LVS
/// reports, or leave different tests to the check after layout
/// (`left_to_layout`, which each names whole), or that `run_only` narrows
/// differently (which each names whole too), or where `combined` can't
/// give a label's worst of all.
pub fn merge(reports: &[SpecReport]) -> Result<Vec<SpecReport>, Error> {
    let checks = summaries::grouped(reports.iter().map(|report| {
        (
            (
                report.block.as_str(),
                report.pdk.as_str(),
                report.module.as_str(),
                report.netlist.to_i32(),
            ),
            report,
        )
    }));
    let mut merged = Vec::with_capacity(checks.len());
    for (_, shards) in checks {
        // Each label recorded in one unit, of all the shards' records, as a
        // whole run's summary records it (`summaries::label_units`): each
        // shard's measurements and summaries' worsts converted into it, so
        // that the merge is the whole run's however the shards came.
        let units = summaries::label_units(shards.iter().flat_map(|report| {
            report.measurements.iter().chain(
                report
                    .expectations
                    .iter()
                    .filter_map(|s| s.worst.as_option()),
            )
        }));
        let converted: Vec<SpecReport>;
        let shards: Vec<&SpecReport> = if units.is_empty() {
            shards
        } else {
            converted = shards
                .iter()
                .map(|report| {
                    let mut report = (*report).clone();
                    summaries::into_label_units(&mut report.measurements, &units)?;
                    for summary in &mut report.expectations {
                        let key = (summary.test.clone(), summary.label.clone());
                        if let (Some(into), Some(worst)) =
                            (units.get(&key), summary.worst.as_option_mut())
                        {
                            summaries::into_unit(worst, into)?;
                        }
                    }
                    Ok(report)
                })
                .collect::<Result<_, Error>>()?;
            converted.iter().collect()
        };
        let mut target = shards[0].clone();
        for report in &shards[1..] {
            if target.lvs != report.lvs {
                return Err(Error(
                    "cannot combine shards with different LVS reports".to_owned(),
                ));
            }
            // Every shard names every test that the check leaves to the
            // check after layout, which the merge takes once.
            if target.left_to_layout != report.left_to_layout {
                return Err(Error(
                    "cannot combine shards that leave different tests to the check after layout"
                        .to_owned(),
                ));
            }
            if target.child_forms != report.child_forms {
                return Err(Error(
                    "cannot combine shards with different child forms".to_owned(),
                ));
            }
            if target.pex != report.pex {
                return Err(Error(
                    "cannot combine shards with different extracted wiring".to_owned(),
                ));
            }
            if target.postlayout_subsets != report.postlayout_subsets {
                return Err(Error(
                    "cannot combine shards with different post-layout subsets".to_owned(),
                ));
            }
            // Every shard names what the spec's `run_only` marks narrowed
            // the check to, which the merge takes once.
            if target.run_only != report.run_only {
                return Err(Error(
                    "cannot combine shards that run_only narrows differently".to_owned(),
                ));
            }
            target
                .measurements
                .extend(report.measurements.iter().cloned());
            target.errors.extend(report.errors.iter().cloned());
        }
        let labels = summaries::grouped(shards.iter().copied().flat_map(shards_of));
        // A label's records held to one unit, of every shard's measurements
        // and the worst of each summary that `combined` counts by, of a
        // shard that doesn't hold the label's measurements whole, by the
        // summary's test and label, before any counts are combined or a
        // worst chosen: a shard that holds a label's summary alone is held
        // as its measurements would be (`summaries::refusals`).
        let refusals = summaries::refusals(labels.iter().flat_map(|(key, parts)| {
            parts.iter().flat_map(move |(given, measured)| {
                let counted = given
                    .filter(|_| !whole(*given, measured))
                    .and_then(|summary| summary.worst.as_option());
                measured
                    .iter()
                    .copied()
                    .chain(counted)
                    .map(move |record| (*key, record))
            })
        }));
        let refused: Vec<(&str, &str)> = refusals
            .iter()
            .map(|((test, label), _, _)| (test.as_str(), label.as_str()))
            .collect();
        let mut expectations = Vec::with_capacity(labels.len());
        for ((test, label), parts) in &labels {
            if !refused.contains(&(*test, *label)) {
                expectations.push(combined(test, label, parts)?);
            }
        }
        target.expectations = expectations;
        summaries::record_refusals(&mut target, refusals);
        merged.push(target);
    }
    Ok(merged)
}

#[cfg(test)]
#[path = "merges_tests.rs"]
mod tests;
