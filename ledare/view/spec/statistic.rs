// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! What a line of a spec check's results is of, as the verification view
//! reads it, each answer found once (decisions/specs.md, "A statistic's
//! arithmetic is defined once, ..."): which statistic of Monte Carlo
//! samples a line's value reads, itself or through the plain derived values
//! that it names (`line_statistic`); where its figures stand on its
//! samples' axis, which the run records of each measurement from the one
//! definition of a statistic's arithmetic (`recorded_axis`); and the ratio
//! that a margin in dB stands for, a power's or an amplitude's, which the
//! run records of each measurement as the quantity crate typed its value
//! (`recorded_decibels`; decisions/specs.md, "A value in dB carries the
//! ratio that its word says it is of, ..."), or a level's unit
//! (`results::ratio_of`). Neither is read from the expression's text.

use std::collections::BTreeSet;

use bounds::arithmetic::Axis;
use measurement_rust_proto::ledare::{Measurement, SampleAxis};
use quantity::evaluator::{Decibels, Expr, Node, Ratio};
use quantity_from_python::Location;
use spec_format::model::{Derived, Expectation, Expression, Test};
use spec_format::{Population, Read};

/// The derived value of `test` named `name`, with its position among the
/// test's, that a name reads as its value: one of the test's figures, not a
/// reduction over a collection or over the test's conditions, whose value
/// is a figure of its own; none of a measure's name.
pub(crate) fn plain<'t>(test: &'t Test, name: &str) -> Option<(usize, &'t Derived)> {
    if test.measures.iter().any(|measure| measure.name == name) {
        return None;
    }
    test.derived.iter().enumerate().find(|(_, entry)| {
        entry.name == name
            && !(entry.sum
                || entry.greatest
                || entry.least
                || entry.peak_to_peak
                || entry.greatest_to_least_ratio)
    })
}

/// The one name that `expr` is, a derived value's or a measure's read
/// alone, `spread` of `at_most(spread, ...)`; none of any other expression.
fn alone(expr: &Expr<Location>) -> Option<&str> {
    match &expr.node {
        Node::Name(path) => match path.as_slice() {
            [name] => Some(name),
            _ => None,
        },
        _ => None,
    }
}

/// A line's statistic of Monte Carlo samples: the expression that states
/// it, the line's value or the plain derived value that it reads alone,
/// through each such alias, `spread := 3 * sigma(...)` of `alias :=
/// spread`, of which the view writes the text; and the statistic that it
/// reads, itself or through the plain derived values that it names,
/// `sigma(offsets.offset)` of `3 * spread` where `spread :=
/// sigma(offsets.offset)`, with its argument, the samples' figure.
pub(crate) struct LineStatistic<'t> {
    pub value: &'t Expression,
    pub read: Read,
}

/// The statistic of Monte Carlo samples that `value`, of `test`, reads
/// (`LineStatistic`), each derived value followed once; none of a value
/// that reads none.
pub(crate) fn line_statistic<'t>(
    test: &'t Test,
    value: &'t Expression,
) -> Option<LineStatistic<'t>> {
    let mut value = value;
    let mut converted = spec_format::tree(value, true).ok()?;
    let mut seen = BTreeSet::new();
    while converted.statistics.is_empty() {
        let Some((index, entry)) = alone(&converted.tree).and_then(|name| plain(test, name)) else {
            break;
        };
        if !seen.insert(index) {
            break;
        }
        let Some(next) = entry.value.as_option() else {
            break;
        };
        let Ok(next_converted) = spec_format::tree(next, true) else {
            break;
        };
        value = next;
        converted = next_converted;
    }
    let read = monte_carlo(test, converted, &mut seen)?;
    Some(LineStatistic { value, read })
}

/// The statistic of Monte Carlo samples that `converted` reads: its own,
/// else the first that a plain derived value that it names reads, each
/// once of those in `seen`.
fn monte_carlo(
    test: &Test,
    converted: spec_format::Converted,
    seen: &mut BTreeSet<usize>,
) -> Option<Read> {
    let names: Vec<String> = spec_format::names(&converted.tree)
        .into_iter()
        .filter_map(|(path, _)| match path {
            [name] => Some(name.clone()),
            _ => None,
        })
        .collect();
    if let Some(read) = converted
        .statistics
        .into_iter()
        .find(|read| read.statistic.population == Population::MonteCarlo)
    {
        return Some(read);
    }
    names.iter().find_map(|name| {
        let (index, entry) = plain(test, name)?;
        if !seen.insert(index) {
            return None;
        }
        let inner = spec_format::tree(entry.value.as_option()?, true).ok()?;
        monte_carlo(test, inner, seen)
    })
}

/// The value of a line of `expectation` whose key is `key`: of a member of
/// `each({...})`, its entry's; else the expectation's own.
pub(crate) fn line_value<'e>(
    expectation: &'e Expectation,
    key: Option<&str>,
) -> Option<&'e Expression> {
    match key.and_then(|key| expectation.entries.iter().find(|entry| entry.name == key)) {
        Some(entry) => entry.value.as_option(),
        None => expectation.value.as_option(),
    }
}

/// Where a line's figures stand on its samples' axis, as the page names it
/// (`Samples.axis`): `axis`, the run's record of its statistic, of a
/// geometric one too (`geometric`); "mean" and "geometric_mean" at their
/// point, "abs" either side of 0, "spread" a distance either side of the
/// samples' mean, "geometric_spread" a factor either side of their
/// geometric mean, and "" off it.
pub(crate) fn axis_word(axis: Axis, geometric: bool) -> &'static str {
    match (axis, geometric) {
        (Axis::Point, false) => "mean",
        (Axis::Point, true) => "geometric_mean",
        (Axis::Mirrored, _) => "abs",
        (Axis::Distance, _) => "spread",
        (Axis::Factor, _) => "geometric_spread",
        (Axis::Off, _) => "",
    }
}

/// Where the figures of a line of `measurements` stand on its samples'
/// axis (`axis_word`), as the run recorded its statistic's of the first
/// that records one (`Sampled.axis`): every measurement of a line is of one
/// expression, whose arithmetic decides it. A statistic whose axis is
/// unrecorded (`SAMPLE_AXIS_UNSPECIFIED`) is passed over, as no record of
/// one off it; "", of no marks, of a line that records none.
pub(crate) fn recorded_axis<'m>(
    measurements: impl IntoIterator<Item = &'m Measurement>,
) -> &'static str {
    measurements
        .into_iter()
        .filter_map(|measurement| measurement.sampled.as_option())
        .find(|sampled| {
            !matches!(
                sampled.axis.as_known(),
                Some(SampleAxis::SAMPLE_AXIS_UNSPECIFIED) | None
            )
        })
        .map_or("", |sampled| {
            axis_word(
                expectations::estimates::axis_of(&sampled.axis),
                sampled.geometric,
            )
        })
}

/// The ratio that the values in dB of a line of `measurements` are of, as
/// the run records it of each (`Measurement.decibels`), from its typing of
/// the expression that gave it: the one that every measurement records,
/// at its conditions and at its groups alike, which the page writes a
/// margin as; none where any records another or none, as of a literal in
/// dB, of words that disagree (`CONFLICTING_RATIOS`), of a report that
/// spec.py made, and of a line that records none, so that no line's
/// percentage stands for a ratio that one of its measurements isn't of.
pub(crate) fn recorded_decibels<'m>(
    measurements: impl IntoIterator<Item = &'m Measurement>,
) -> Option<Decibels> {
    let mut said = measurements
        .into_iter()
        .map(|measurement| expectations::estimates::ratio_of(&measurement.decibels));
    let first = said.next()?;
    match first {
        Ratio::Of(decibels) if said.all(|other| other == first) => Some(decibels),
        _ => None,
    }
}

#[cfg(test)]
#[path = "statistic_tests.rs"]
mod tests;
