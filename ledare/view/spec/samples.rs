// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! The samples of a line held at groups of its test's conditions, each
//! group's own: the figures that the run computed that group's statistic
//! from, taken from the run's own evaluation
//! (`spec_runner::evaluation::Evaluation::samples`), never evaluated again
//! by the view (decisions/specs.md, "The verification view draws a
//! statistic's samples that the run computed it from, ..."). The view
//! draws them by the rules that it draws a condition's samples by
//! (results.rs, `drawn_unit`, `drawn_values`, `moments`).

use quantity::evaluator::Value;
use spec_format::model::Test;
use spec_runner::evaluation::{Evaluation, Grouping, SampledAt};

use crate::proto;
use crate::results::{NO_ONE_UNIT, drawn_unit, drawn_values, moments};
use crate::statistic::{line_statistic, line_value};

/// A line of groups whose samples are drawn: its test, the spec's and the
/// view's, its label, and each of its groups (`Line.groups`), in their
/// order, with the expectation that it is of, by its position among its
/// test's, and of `each(...)` its key, and where its figures stand on its
/// samples' axis, as the run recorded its own measurement's statistic
/// (`statistic::recorded_axis`).
pub(crate) struct GroupLine<'l> {
    pub test: &'l str,
    pub spec_test: &'l Test,
    pub label: &'l str,
    pub groups: Vec<GroupOf<'l>>,
}

/// A group of a line (`GroupLine`).
pub(crate) struct GroupOf<'l> {
    pub cell: &'l proto::GroupCell,
    pub expectation: usize,
    pub key: Option<&'l str>,
    pub axis: &'static str,
}

/// The samples of each group of `line` whose expectation's value, of
/// `each({...})` its key's entry's, reads a statistic of Monte Carlo
/// samples (`statistic::line_statistic`), each the group's own
/// (`Samples.group`), the run's figures of its statistic at its conditions
/// (`Evaluation::samples`, of `evaluation` and the test's `grouping`): drawn
/// in one unit with their moments, or why there are none, in the run's
/// words (`Samples.error`), as a sample that the pool extracted no result
/// of, or a note of why the view draws none; none of a line of no such
/// group.
pub(crate) fn group_samples(
    line: &GroupLine<'_>,
    grouping: &Grouping<'_>,
    evaluation: &Evaluation<'_>,
) -> Option<Vec<proto::Samples>> {
    let mut found = Vec::new();
    for (place, group) in line.groups.iter().enumerate() {
        let Some(expectation) = line.spec_test.expectations.get(group.expectation) else {
            continue;
        };
        let Some(statistic) = line_value(expectation, group.key)
            .and_then(|value| line_statistic(line.spec_test, value))
        else {
            continue;
        };
        let geometric = bounds::geometric(statistic.read.statistic.name);
        let mut samples = proto::Samples {
            test: line.test.to_string(),
            label: line.label.to_string(),
            group: Some(u32::try_from(place).unwrap_or(u32::MAX)),
            statistic: crate::fill::written(statistic.value),
            axis: group.axis.to_string(),
            geometric,
            ..Default::default()
        };
        let conditions: Vec<usize> = group
            .cell
            .indices
            .iter()
            .filter_map(|&index| usize::try_from(index).ok())
            .collect();
        let at = SampledAt::Group {
            conditions: &conditions,
            grouping,
        };
        match evaluation.samples(line.spec_test, at, &statistic.read) {
            Ok(figures) => {
                // A figure of no value or unit is no number, which `drawn_values`
                // refuses, never drawn as one.
                let values: Vec<Value> = figures
                    .iter()
                    .map(|figure| {
                        Value::new(
                            figure.value.unwrap_or(f64::NAN),
                            figure.unit.as_deref().unwrap_or_default(),
                        )
                    })
                    .collect();
                let units: Vec<&str> = values.iter().map(|value| value.unit.as_str()).collect();
                match drawn_unit(&units, statistic.read.statistic.name, geometric) {
                    None => samples.note = NO_ONE_UNIT.to_string(),
                    Some(unit) => {
                        let logarithmic = quantity::kind(&unit) == Ok("level");
                        match drawn_values(&values, &unit).and_then(|drawn| {
                            let (mean, sigma) = moments(&drawn, geometric, logarithmic)?;
                            Ok((drawn, mean, sigma))
                        }) {
                            Ok((drawn, mean, sigma)) => {
                                samples.values = drawn;
                                samples.mean = mean;
                                samples.sigma = sigma;
                                samples.unit = unit;
                            }
                            Err(note) => samples.note = note,
                        }
                    }
                }
            }
            Err(why) => samples.error = why,
        }
        found.push(samples);
    }
    (!found.is_empty()).then_some(found)
}

#[cfg(test)]
#[path = "samples_tests.rs"]
mod tests;
