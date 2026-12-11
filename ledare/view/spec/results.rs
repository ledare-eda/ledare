// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's results as the view shows them (bench_view.proto,
//! `Results`): its reports' shards merged as the check's test merges them
//! (the reading crate's `merges`), each expectation's measurements laid out
//! by its test's conditions as the runner resolves them, what the check found
//! wrong, what its results rest on in the words of the spec test and the
//! tables (`words`), and what each call's measurement returned, decoded from
//! the pool's extractions (`extracted.binpb`) by the types' descriptors, as
//! the runner's `figures` decodes them.
//!
//! A call is named `<test>/<index>/<measure>/<sample>`, its index its
//! condition's among its test's in the runner's order, which the view's
//! conditions keep (decisions/specs.md, "The runner plans a spec check as
//! calls on its types' programs, ...").

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use buffa::Message as _;
use buffa_descriptor::reflect::{DynamicMessage, MapKey, ReflectMessage, Value as Field};
use buffa_descriptor::{DescriptorPool, FieldKind, SingularKind};
use measurement_rust_proto::ledare::{Condition as Recorded, Limit, Measurement, limit};
use quantity::evaluator::{Value, check, evaluate};
use quantity_rust_proto::ledare::Quantity;
use spec_fixtures::protocol;
use spec_fixtures::protocol::response::Outcome;
use spec_fixtures::scope::{Crossing, Scope, crossing, read};
use spec_format::estimates::{Operand, analysis};
use spec_format::model::{Expectation, Test, measure};
use spec_report_rust_proto::ledare::SpecReport;
use spec_report_rust_proto::ledare::spec_report::Netlist;
use spec_runner::evaluation::{DerivedCache, Evaluation, Figure};
use spec_runner::figures::{ExpectedResults, Extracted, decode_result};

use crate::fill::{Filler, Of, significant};
use crate::proto;

/// Whether two measurements are one record of the report: equal where each,
/// encoded again, gives the same bytes. That tells +0 from -0 and takes two
/// NaN of the same bits for equal, where `==` on their doubles does neither.
fn same_record(a: &Measurement, b: &Measurement) -> bool {
    a.encode_to_vec() == b.encode_to_vec()
}

/// What a check gives the view: its reports' shards, binary `SpecReport`s,
/// its pool's extractions, a binary `Responses`, and where its pool's
/// results are, of which the view draws its calls' curves (`curves`).
pub struct Check {
    pub reports: Vec<SpecReport>,
    pub extracted: Vec<u8>,
    pub pool: Option<crate::curves::Pool>,
    /// The types' answers to the view's show calls, binary `Responses`, a
    /// file a type that shows.
    pub figures: Vec<Vec<u8>>,
    /// Of a check after layout, the block under test as its pool's
    /// simulations placed it: its fixture, whose DUT's element names the
    /// cards that its operating points join (`op::Join`), and its layout's
    /// coupling, which `layout().coupling[...]` reads across
    /// (`collection_keys`).
    pub block_under_test: Option<spec_fixtures::BlockUnderTest>,
}

/// The most points of a curve that the view keeps.
const MOST_POINTS: usize = 64;
/// The most rows of a repeated message that the view keeps.
const MOST_ROWS: usize = 40;
/// The most fields of a call's result that the view keeps.
const MOST_FIELDS: usize = 60;

/// A condition's identity, as a report records it and as the view resolves
/// it: every field that the runner's `resolve` sets of a test's condition
/// and that reaches its simulations and its evaluation, its corner, its
/// passive corner, its temperature, its supply (as the report records it,
/// in V) and each axis of the block's own by its name, value and unit; and
/// its sample, 0 of every test's condition. Each number by its shortest
/// text that reads back as it, so that two that differ at all, 1 A and
/// 1.00000000001 A, are two.
fn identity(
    corner: &str,
    passive: &str,
    temperature: f64,
    vdd: f64,
    swept: &[(String, f64, String)],
    sample: i32,
) -> String {
    let mut key = format!(
        "{corner}|{}|{temperature:?}|{vdd:?}|s{sample}",
        if passive == "tt" { "" } else { passive },
    );
    for (name, value, unit) in swept {
        key.push_str(&format!("|{name}={value:?}{unit}"));
    }
    key
}

/// What the groups of a line read beside its measurements: each expectation
/// that it is of, by its position among its test's expectations, with its
/// planned groups where the plan has them, its test's conditions' points,
/// resolved conditions and PDK, and its test's errors.
struct PlannedGroups<'p> {
    owners: Vec<(usize, Option<&'p spec_runner::report::GroupedCases<'p>>)>,
    points: Option<&'p spec_runner::groups::Points>,
    resolved: &'p [spec_fixtures::conditions::Condition],
    pdk: &'p pdk_rust_proto::ledare::Pdk,
    errors: Vec<&'p spec_report_rust_proto::ledare::TestError>,
}

/// Each group's place of a line of `grouped`, its groups' measurements in
/// the report's order, of `conditions`, its test's, with the expectation
/// that it is of: of each expectation of `planned` in their order, every
/// group that the plan holds, else each that its measurements are of, as
/// the records name them, its expectation by its position
/// (`Group.expectation`) and its conditions: its name, as its record says
/// it, its measurement's cell, in `unit`, ranked among the groups by the
/// report's own order, with each of its evaluations where it has several,
/// or of a group that no measurement is of why, its expectation's error at
/// it, which the report records with the expectation's position and the
/// group's conditions (`TestError.expectation`), else no measurement, as of
/// a check that left its test out; the page's indices of the test's
/// conditions whose calls its reductions' members read, directly or through
/// earlier reductions; and its own conditions by the runner's indices, its
/// identity.
fn group_cells(
    grouped: &[&Measurement],
    unit: &str,
    ratio: MarginRatio,
    conditions: &[proto::Condition],
    planned: &PlannedGroups,
) -> Vec<(usize, proto::GroupCell)> {
    let page = |index: i32| -> Option<u32> {
        let index = u32::try_from(index).ok()?;
        conditions
            .iter()
            .position(|c| c.indices.contains(&index))
            .and_then(|at| u32::try_from(at).ok())
    };
    let position = |owner: usize| i32::try_from(owner).unwrap_or(i32::MAX);
    // Each expectation's groups: the plan's, else those that its
    // measurements are of, in the order of their first conditions.
    let mut places: Vec<(
        usize,
        Option<&spec_runner::report::GroupedCases>,
        Vec<usize>,
    )> = Vec::new();
    for &(owner, case) in &planned.owners {
        match case {
            Some(case) => places.extend(case.groups.iter().map(|g| (owner, Some(case), g.clone()))),
            None => {
                let mut found: Vec<Vec<usize>> = Vec::new();
                for m in grouped
                    .iter()
                    .filter(|m| m.group.expectation == position(owner))
                {
                    let members: Vec<usize> = m
                        .group
                        .conditions
                        .iter()
                        .filter_map(|&c| usize::try_from(c).ok())
                        .collect();
                    if !found.contains(&members) {
                        found.push(members);
                    }
                }
                found.sort();
                places.extend(found.into_iter().map(|g| (owner, None, g)));
            }
        }
    }
    let mut shown: Vec<(usize, &Measurement)> = Vec::new();
    let mut cells: Vec<(usize, proto::GroupCell)> = places
        .iter()
        .enumerate()
        .map(|(place, (owner, case, members))| {
            let indices: Vec<i32> = members
                .iter()
                .map(|&i| i32::try_from(i).unwrap_or(i32::MAX))
                .collect();
            let identity: Vec<u32> = members
                .iter()
                .map(|&i| u32::try_from(i).unwrap_or(u32::MAX))
                .collect();
            // Its measurements, each that differs from the others once.
            let mut of: Vec<&Measurement> = Vec::new();
            for measurement in grouped.iter().filter(|m| {
                m.group.expectation == position(*owner) && m.group.conditions == indices
            }) {
                if !of.iter().any(|m| same_record(m, measurement)) {
                    of.push(measurement);
                }
            }
            let ranked = worst_first(&of);
            let cell = match (ranked.first(), case) {
                (Some(&first), _) => {
                    let measurement = of[first];
                    let group = &*measurement.group;
                    let mut read: BTreeSet<u32> = BTreeSet::new();
                    for m in &of {
                        let group = &*m.group;
                        for index in group.conditions.iter().chain(
                            group
                                .reductions
                                .iter()
                                .flat_map(|r| r.members.iter().flat_map(|m| m.conditions.iter())),
                        ) {
                            read.extend(page(*index));
                        }
                    }
                    let mut cell = cell_of(measurement, 0, unit, ratio);
                    if of.len() > 1 {
                        cell.evaluations = ranked
                            .iter()
                            .map(|at| evaluation_text(of[*at], unit))
                            .collect();
                    }
                    shown.push((place, measurement));
                    proto::GroupCell {
                        name: measurement
                            .condition
                            .as_option()
                            .and_then(|c| reading::words::describe_group_condition(c, group).ok())
                            .unwrap_or_default(),
                        cell: buffa::MessageField::some(cell),
                        conditions: read.into_iter().collect(),
                        indices: identity,
                        ..Default::default()
                    }
                }
                (None, case) => {
                    // No measurement of it: its condition, which names it,
                    // and its expectation's error at it, as the error
                    // records them, never another expectation's at the
                    // same condition.
                    let kept = case.map(|c| c.kept.clone()).unwrap_or_default();
                    let collapsed = case.map(|c| c.collapsed.clone()).unwrap_or_default();
                    let first = members[0];
                    let recorded = planned.resolved.get(first).and_then(|condition| {
                        let axes = &planned.points?.axes;
                        let vdd = condition.vdd(planned.pdk).ok()?;
                        Some(spec_runner::evaluation::group_condition(
                            condition, vdd, axes, &kept,
                        ))
                    });
                    let error = planned
                        .errors
                        .iter()
                        .find(|e| {
                            e.expectation == Some(position(*owner)) && e.group_conditions == indices
                        })
                        .map_or_else(
                            || crate::fill::NO_MEASUREMENT.to_string(),
                            |e| e.message.clone(),
                        );
                    let record = measurement_rust_proto::ledare::Group {
                        kept,
                        reductions: vec![measurement_rust_proto::ledare::ConditionReduction {
                            over: collapsed,
                            ..Default::default()
                        }],
                        ..Default::default()
                    };
                    proto::GroupCell {
                        name: recorded
                            .as_ref()
                            .and_then(|c| reading::words::describe_group_condition(c, &record).ok())
                            .unwrap_or_default(),
                        cell: buffa::MessageField::some(proto::Cell {
                            error,
                            ..Default::default()
                        }),
                        conditions: members
                            .iter()
                            .filter_map(|&i| page(i32::try_from(i).ok()?))
                            .collect::<BTreeSet<u32>>()
                            .into_iter()
                            .collect(),
                        indices: identity,
                        ..Default::default()
                    }
                }
            };
            (*owner, cell)
        })
        .collect();
    // Each measured place's rank in the report's own order, of the
    // measurement that it shows.
    let measurements: Vec<&Measurement> = shown.iter().map(|(_, m)| *m).collect();
    for (rank, at) in worst_first(&measurements).into_iter().enumerate() {
        if let Some(cell) = cells[shown[at].0].1.cell.as_option_mut() {
            cell.rank = u32::try_from(rank + 1).unwrap_or(u32::MAX);
        }
    }
    cells
}

/// The identity of `condition`, a recorded one (`identity`).
pub(crate) fn recorded_identity(condition: &Recorded) -> Option<String> {
    let temperature = quantity::value_in(&condition.temperature, "degC").ok()?;
    let vdd = quantity::value_in(&condition.vdd, "V").ok()?;
    let swept: Vec<(String, f64, String)> = condition
        .swept
        .iter()
        .map(|named| {
            let found = &*named.quantity;
            (
                named.name.clone(),
                found.value.unwrap_or(0.0),
                found.unit.clone().unwrap_or_default(),
            )
        })
        .collect();
    Some(identity(
        &condition.corner,
        &condition.passive_corner,
        temperature,
        vdd,
        &swept,
        condition.sample,
    ))
}

/// The identity of `condition`, a test's (`identity`), by which the page
/// holds one condition of each and a report's measurements join it.
pub(crate) fn condition_identity(condition: &proto::Condition) -> String {
    let swept: Vec<(String, f64, String)> = condition
        .swept
        .iter()
        .map(|named| {
            let found = named.value.as_option();
            (
                named.name.clone(),
                found.map_or(0.0, |f| f.value),
                found.map(|f| f.unit.clone()).unwrap_or_default(),
            )
        })
        .collect();
    identity(
        &condition.corner,
        &condition.passive_corner,
        condition.temperature_c,
        condition.vdd,
        &swept,
        0,
    )
}

/// The index in the runner's order of `conditions`' condition `i`, the
/// page's, by which its calls are named: its first (`Condition.indices`).
pub(crate) fn runner_index(conditions: &[proto::Condition], i: usize) -> u32 {
    conditions
        .get(i)
        .and_then(|c| c.indices.first().copied())
        .unwrap_or_else(|| u32::try_from(i).unwrap_or(u32::MAX))
}

/// Whether the report's test `found` is the spec's `test`: a report names
/// each test as the Python check did, `test_` before its name.
fn same_test(found: &str, test: &str) -> bool {
    found == test || found.strip_prefix("test_") == Some(test)
}

/// The expectation of `test` that `found` names (`owner`): of a member of
/// `each({...})`, the expectation of that member alone, its value and
/// measures the member's; else the expectation itself; none of a line of
/// none, or of several.
pub(crate) fn expectation_of<'t>(
    test: &'t proto::Test,
    found: &Owner,
) -> Option<std::borrow::Cow<'t, proto::Expectation>> {
    let Owner::Of(index, key) = found else {
        return None;
    };
    let expectation = test.expectations.get(*index)?;
    match key
        .as_ref()
        .and_then(|key| expectation.members.iter().find(|m| &m.key == key))
    {
        Some(member) => Some(std::borrow::Cow::Owned(proto::Expectation {
            value: member.value.clone(),
            measures: member.measures.clone(),
            members: Vec::new(),
            ..expectation.clone()
        })),
        None => Some(std::borrow::Cow::Borrowed(expectation)),
    }
}

/// A prefix of `#`s longer than any that one of `labels` begins with, so
/// that an id that it begins, of a position and of `each(...)` a key, is
/// none of them: no label holds `#`, but a key that only the run knows,
/// which a label's `{}` expands, may begin a row's label with it.
pub(crate) fn id_prefix<'l>(labels: impl IntoIterator<Item = &'l str>) -> String {
    let longest = labels
        .into_iter()
        .map(|label| label.chars().take_while(|c| *c == '#').count())
        .max()
        .unwrap_or(0);
    "#".repeat(longest + 1)
}

/// The key of `test`'s expectation at `index` by which the view's lines
/// and its page's data name it (`Line.expectation`): its label, as the spec
/// writes it, where no other expectation of the test has that label, else
/// `#` and its position, which no label is, as no label holds `#`
/// (decisions/specs.md, "An expectation's label is ASCII letters, ..."),
/// as a label is no expectation's identity; its label shows apart.
pub(crate) fn expectation_key(test: &proto::Test, index: usize) -> String {
    let label = &test.expectations[index].label;
    if test
        .expectations
        .iter()
        .filter(|e| e.label == *label)
        .count()
        > 1
    {
        format!("#{index}")
    } else {
        label.clone()
    }
}

/// Each reader's row names of `view` (`Reader.rows`), of a test whose
/// expectations share a label or some of whose rows have ids, whose labels
/// name no one row, or of which one reads the measure in its limit alone
/// (`Expectation.limit_only`), whose label, a template's, may name none:
/// of each expectation that reads its measure, its first
/// row that reads it, of the view's checks' rows, `rows` (`assign_rows`),
/// else its first row that they hold, else of its bench's
/// (`results_html::bench_rows`), where a member of `each(...)` is a row
/// and reads its own measures, so that a link to it selects the row that
/// reads the measure. A link of any other test stays
/// its expectation's label, which names its row, or of a template none, as
/// before.
pub(crate) fn reader_rows(view: &mut proto::BenchView, rows: &[NamedRow]) {
    let tests = view.tests.clone();
    for measurement in &mut view.measurements {
        for reader in &mut measurement.readers {
            let Some(test) = tests.iter().find(|t| t.name == reader.test) else {
                continue;
            };
            let bench = crate::results_html::bench_rows(test);
            let lines: Vec<&NamedRow> = rows.iter().filter(|row| row.test == test.name).collect();
            let shared = test.expectations.iter().any(|e| {
                test.expectations
                    .iter()
                    .filter(|o| o.label == e.label)
                    .count()
                    > 1
            });
            let ids = bench.iter().any(|row| row.name != row.label)
                || lines.iter().any(|row| row.name != row.label);
            // An expectation that reads the measure in its limit alone,
            // which no link of the view's named before, a template's too.
            let limit_only = test
                .expectations
                .iter()
                .any(|e| e.limit_only.contains(&reader.measure));
            if !shared && !ids && !limit_only {
                continue;
            }
            // Whether the `at`th expectation's row of member `key` reads
            // the measure.
            let reads = |at: usize, key: Option<&str>| {
                test.expectations.get(at).is_some_and(|e| {
                    match key.and_then(|key| e.members.iter().find(|m| m.key == key)) {
                        Some(member) => member.measures.contains(&reader.measure),
                        None => e.measures.contains(&reader.measure),
                    }
                })
            };
            reader.rows = test
                .expectations
                .iter()
                .enumerate()
                .filter(|(_, e)| e.measures.contains(&reader.measure))
                .map(|(k, e)| {
                    let of = |row: &&&NamedRow, reading: bool| {
                        row.owners
                            .iter()
                            .any(|(at, key)| *at == k && (!reading || reads(k, key.as_deref())))
                    };
                    // Of an expectation none of whose rows that the checks
                    // hold reads it, its first row that they hold.
                    lines
                        .iter()
                        .find(|row| of(row, true))
                        .or_else(|| lines.iter().find(|row| of(row, false)))
                        .map(|row| row.name.clone())
                        .or_else(|| {
                            bench
                                .iter()
                                .find(|row| {
                                    row.expectation == k && row.measures.contains(&reader.measure)
                                })
                                .map(|row| row.name.clone())
                        })
                        .unwrap_or_else(|| e.label.clone())
                })
                .collect();
        }
    }
}

/// Whether `a` and `b`, lines of the two checks, are one row: of one test,
/// one label and one row id (`Line.row`), which tells apart the rows of a
/// label that several rows of a test have (`assign_rows`).
pub(crate) fn same_row(a: &proto::Line, b: &proto::Line) -> bool {
    a.test == b.test && a.label == b.label && a.row == b.row
}

/// The expectations that a row id's body names (`results`, `Line.row`):
/// each's position, and of `each(...)` its key, its length first; none of
/// `?`, a row of no expectation.
fn owners_of_body(body: &str) -> Owners {
    let mut found: Owners = Vec::new();
    let mut rest = body;
    while !rest.is_empty() && rest != "?" {
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        let Ok(at) = rest[..digits].parse::<usize>() else {
            break;
        };
        rest = &rest[digits..];
        let mut key = None;
        if let Some(after) = rest.strip_prefix('.') {
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            let Ok(len) = after[..digits].parse::<usize>() else {
                break;
            };
            let after = &after[digits..];
            let Some(text) = after.strip_prefix('.').and_then(|t| t.get(..len)) else {
                break;
            };
            key = Some(text.to_owned());
            rest = &after[1 + len..];
        }
        found.push((at, key));
        rest = rest.strip_prefix(',').unwrap_or(rest);
    }
    found
}

/// A row of a view's checks (`assign_rows`).
pub(crate) struct NamedRow {
    test: String,
    /// Its name (`results_html::row_name`), its label but of a row with an
    /// id.
    name: String,
    label: String,
    /// The expectations that it is of.
    owners: Owners,
}

/// Each line's row id of `before` and `after`, the two checks' results of
/// `tests`: of a line whose label another line of its test has, in either
/// check, or whose label's lines across the two checks are of different
/// expectations, the id of the expectations that it is of, which `results`
/// left in it, begun with a prefix that no label of the test begins with
/// (`id_prefix`), so that one row has one id in both checks, two rows of
/// one label are never paired, and no label is one; of any other line
/// none, so that its row is its label, as before. Returns each row once,
/// the extracted check's first.
pub(crate) fn assign_rows(
    tests: &[proto::Test],
    mut before: Option<&mut proto::Results>,
    mut after: Option<&mut proto::Results>,
) -> Vec<NamedRow> {
    let mut named: Vec<NamedRow> = Vec::new();
    for test in tests {
        let mut labels: Vec<String> = test
            .expectations
            .iter()
            .flat_map(|e| {
                std::iter::once(e.label.clone()).chain(e.members.iter().map(|m| m.label.clone()))
            })
            .collect();
        let mut shared: BTreeSet<String> = BTreeSet::new();
        let mut bodies: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for results in [before.as_deref(), after.as_deref()].into_iter().flatten() {
            let mut seen: BTreeSet<&str> = BTreeSet::new();
            for line in results.lines.iter().filter(|l| l.test == test.name) {
                labels.push(line.label.clone());
                if !seen.insert(line.label.as_str()) {
                    shared.insert(line.label.clone());
                }
                bodies
                    .entry(line.label.clone())
                    .or_default()
                    .insert(line.row.clone());
            }
        }
        // A label of lines of other expectations in the two checks.
        shared.extend(
            bodies
                .into_iter()
                .filter(|(_, of)| of.len() > 1)
                .map(|(label, _)| label),
        );
        let prefix = id_prefix(labels.iter().map(String::as_str));
        // The extracted check's rows first, as the page lists them.
        for results in [after.as_deref_mut(), before.as_deref_mut()]
            .into_iter()
            .flatten()
        {
            for line in results.lines.iter_mut().filter(|l| l.test == test.name) {
                let owners = owners_of_body(&line.row);
                line.row = if shared.contains(&line.label) {
                    format!("{prefix}{}", line.row)
                } else {
                    String::new()
                };
                let name = crate::results_html::row_name(line).to_owned();
                if !named
                    .iter()
                    .any(|row| row.test == line.test && row.name == name)
                {
                    named.push(NamedRow {
                        test: line.test.clone(),
                        name,
                        label: line.label.clone(),
                        owners,
                    });
                }
            }
        }
    }
    named
}

/// The index of `test`'s expectation whose key is `key`
/// (`expectation_key`).
pub(crate) fn expectation_index(test: &proto::Test, key: &str) -> Option<usize> {
    (0..test.expectations.len()).find(|&index| expectation_key(test, index) == key)
}

/// The expectation of `test` that `line` is of, as the reader found it
/// (`expectation_of` of its `expectation`, by its key, and its `key`,
/// `owner`'s).
pub(crate) fn line_expectation<'t>(
    test: &'t proto::Test,
    line: &proto::Line,
) -> Option<std::borrow::Cow<'t, proto::Expectation>> {
    if line.expectation.is_empty() {
        return None;
    }
    let index = expectation_index(test, &line.expectation)?;
    expectation_of(test, &Owner::Of(index, line.key.clone()))
}

/// The expectations that a row is of, each by its position among its
/// test's and of `each(...)` its key, in their order.
type Owners = Vec<(usize, Option<String>)>;

/// A row of a test's results: its label, as shown, the spec's expectation
/// that it is of alone, if one, the owner that the reader found, the
/// expectations that it is of, and whether it is the report's row of its
/// label, which its summary and its measurements at conditions are of, or
/// an expectation's that no row of the report is of.
type Row<'s> = (String, Option<&'s Expectation>, Owner, Owners, bool);

/// Which expectation of a test a report's line is of (`owner`): its index
/// among the test's, and of `each(...)` its key; or why it is of none.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    Of(usize, Option<String>),
    Unowned(String),
}

/// Which expectation of `test` the report's line `label` is of: the one
/// whose label it is exactly, a literal label's or a declared member's of
/// `each({...})` (its label with the member's key in place of `{}`), or of
/// `each(...)` across a collection, whose keys no file declares, the
/// pattern that gives it with a key of the collection as the pool's
/// results have it (`keys`, of each expectation by its index; none where
/// no result gives them), and that key; never a declared expectation's
/// pattern by its prefix and suffix. Of several, a literal and a pattern
/// among them, or of none, a sentence that says so rather than a guess.
pub(crate) fn owner(
    test: &proto::Test,
    keys: &dyn Fn(usize) -> Option<Vec<String>>,
    label: &str,
) -> Owner {
    let (found, refused) = candidates(test, keys, label);
    match found.as_slice() {
        [(index, key)] => Owner::Of(*index, key.clone()),
        [] if refused.is_empty() => Owner::Unowned(format!(
            "the report's line {label} is of no expectation of the spec"
        )),
        [] => Owner::Unowned(format!(
            "the report's line {label} is of no expectation of the spec: {}",
            refused.join("; ")
        )),
        _ => {
            let names: Vec<&str> = found
                .iter()
                .map(|(i, _)| test.expectations[*i].label.as_str())
                .collect();
            Owner::Unowned(format!(
                "the report's line {label} is of several of the spec's expectations: {}",
                names.join(", ")
            ))
        }
    }
}

/// Each expectation of `test` whose measurements the spec labels `label`,
/// as `owner` finds them, by its index and of `each(...)` its key, and why
/// each pattern that gives the label is none of them.
fn candidates(
    test: &proto::Test,
    keys: &dyn Fn(usize) -> Option<Vec<String>>,
    label: &str,
) -> (Vec<(usize, Option<String>)>, Vec<String>) {
    let mut found: Vec<(usize, Option<String>)> = Vec::new();
    for (i, expectation) in test.expectations.iter().enumerate() {
        if !expectation.label.contains("{}") && expectation.label == label {
            found.push((i, None));
        }
        for member in expectation.members.iter().filter(|m| m.label == label) {
            found.push((i, Some(member.key.clone())));
        }
    }
    // Why a pattern that gives the label is none of its owners.
    let mut refused: Vec<String> = Vec::new();
    for (i, expectation) in test.expectations.iter().enumerate() {
        if !expectation.members.is_empty() {
            continue;
        }
        let Some((before, after)) = expectation.label.split_once("{}") else {
            continue;
        };
        // Any key, the empty one too, as the runner labels a member of a
        // map's empty key (several.rs, `Expectations::new`).
        let Some(key) = label
            .strip_prefix(before)
            .and_then(|rest| rest.strip_suffix(after))
        else {
            continue;
        };
        let pattern = &expectation.label;
        match keys(i) {
            Some(all) if all.iter().any(|k| k == key) => found.push((i, Some(key.to_string()))),
            Some(all) => refused.push(format!(
                "{pattern} gives it with the key {key}, which the collection that it reads doesn't have ({})",
                all.join(", ")
            )),
            None => refused.push(format!(
                "{pattern} gives it with the key {key}, but no extracted result gives the keys of the collection that it reads"
            )),
        }
    }
    (found, refused)
}

/// A unit with the prefix in which a line's values are written: that of its
/// largest value, as a table writes it (`quantity::with_prefix`), where its
/// measurements are quantities; else its own.
fn line_unit(measurements: &[&Measurement]) -> String {
    let Some(first) = measurements.first() else {
        return String::new();
    };
    if !first.quantity {
        return first.unit.clone();
    }
    let largest = measurements
        .iter()
        .map(|m| m.value.abs())
        .filter(|v| v.is_finite())
        .fold(0.0, f64::max);
    if largest == 0.0 {
        return first.unit.clone();
    }
    quantity::with_prefix(largest, &first.unit).1
}

fn converted(value: f64, from: &str, to: &str) -> f64 {
    if from == to {
        return value;
    }
    quantity::convert(value, from, to).unwrap_or(value)
}

/// `value`, of `from`, in `to` where it converts, else in `from`, its own,
/// and the unit that it is in: never a number under a unit that it wasn't
/// converted to.
fn in_unit<'u>(value: f64, from: &'u str, to: &'u str) -> (f64, &'u str) {
    if from == to {
        return (value, to);
    }
    match quantity::convert(value, from, to) {
        Ok(found) => (found, to),
        Err(_) => (value, from),
    }
}

/// A cell of a line of different quantities (`Line.mixed`): its value and
/// limit in its own unit, written with it, and no place on a strip or in
/// the ranking.
fn own_cell(measurement: &Measurement, index: u32, ratio: MarginRatio) -> proto::Cell {
    let mut cell = cell_of(measurement, index, &measurement.unit, ratio);
    cell.text = with_unit(cell.text.clone(), &measurement.unit);
    cell.low = None;
    cell.high = None;
    cell.ranked = false;
    cell
}

/// Why a line of measurements and no summary has no worst: its evaluations
/// are of different quantities, their units named.
fn mixed_words(measurements: &[&Measurement]) -> String {
    let mut units: Vec<String> = Vec::new();
    for m in measurements {
        let shown = if m.unit.is_empty() || m.unit == "1" {
            "a number".to_string()
        } else {
            crate::display::unit(&m.unit)
        };
        if !units.contains(&shown) {
            units.push(shown);
        }
    }
    let named = match units.as_slice() {
        [rest @ .., last] if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => units.join(""),
    };
    format!(
        "The report gives this line no worst: its evaluations are of different quantities, in {named}, which its test's error says; each is written in its own unit."
    )
}

/// One evaluation of a line, as a list of several writes it: its value,
/// its limit and whether it passes, in `unit` where its own converts to
/// it, else in its own, so that two of one rounded value are told apart.
pub(crate) fn evaluation_text(measurement: &Measurement, unit: &str) -> String {
    let (value, shown) = in_unit(measurement.value, &measurement.unit, unit);
    let limit = measurement
        .limit
        .as_option()
        .map(|limit| limit_text(limit, &measurement.unit, unit))
        .unwrap_or_default();
    let verdict = if measurement.passed {
        "passes"
    } else {
        "fails"
    };
    let mut text = crate::display::text(&with_unit(significant(value), shown));
    if !limit.is_empty() {
        text.push_str(&format!(" against {}", crate::display::text(&limit)));
    }
    format!("{text}, {verdict}")
}

fn with_unit(number: String, unit: &str) -> String {
    match unit {
        "" | "1" => number,
        "degC" => format!("{number} °C"),
        unit => format!("{number} {unit}"),
    }
}

/// A limit in short, in `unit`: "≥ 40 dB", "≤ 33 uA", "24 uA to 36 uA".
pub(crate) fn limit_text(limit: &Limit, from: &str, unit: &str) -> String {
    let shown = |bound: f64| {
        let (value, shown) = in_unit(bound, from, unit);
        with_unit(significant(value), shown)
    };
    match &limit.kind {
        Some(limit::Kind::AtLeast(bound)) => format!("≥ {}", shown(*bound)),
        Some(limit::Kind::AtMost(bound)) => format!("≤ {}", shown(*bound)),
        Some(limit::Kind::Between(range)) => {
            format!("{} to {}", shown(range.low), shown(range.high))
        }
        None => String::new(),
    }
}

/// The limit that `e` states, and its unit, exactly as the runner records
/// it of every measurement (ledare/spec/recording.rs, `Stated`), where it
/// is one limit at every condition: of `at_least`, `at_most`, `between` and
/// `within`, each of its bounds the same at every condition
/// (`Evaluated.fixed`) and finite. Each is made by the runner's own
/// functions (ledare/spec/limits.rs, and recording.rs's `range_limit` and
/// `band_limit`) under the runner's unit rules: a range's upper bound
/// converted into its lower bound's unit, and a band of a kind that its
/// target takes, its tolerance in a unit that it takes there; a number's
/// unit is "1", as the runner's. None where the runner would refuse it, as
/// of an empty range or a negative tolerance, or of a limit that holds a
/// guideline (`holds`) and has no upper bound (`at_least`), which recording
/// refuses; of `is_true`; and of a bound that varies with the condition,
/// that is each key's own or that the view can't evaluate: no one figure. A
/// limit that holds a guideline otherwise is its own bound, which `holds`
/// only names.
pub(crate) fn stated_limit(e: &proto::Expectation) -> Option<(Limit, String)> {
    use expectations::limits;
    use expectations::recording::{Band, band_limit, range_limit};
    let fixed = |role: &str| -> Option<(f64, &str)> {
        let bound = e.limits.iter().find(|l| l.role == role)?;
        match bound.evaluated.as_option()?.value.as_ref()? {
            proto::evaluated::Value::Fixed(figure) if figure.value.is_finite() => {
                // A number is in "1", as the runner's `Figure::quantity`
                // holds it.
                let unit = match figure.unit.as_str() {
                    "" => "1",
                    unit => unit,
                };
                // A unit that the runner knows, as its recording checks.
                quantity::check_unit(unit).ok()?;
                Some((figure.value, unit))
            }
            _ => None,
        }
    };
    let quantity = |role: &str| -> Option<Quantity> {
        let (value, unit) = fixed(role)?;
        Some(Quantity {
            value: Some(value),
            unit: Some(unit.to_string()),
            ..Default::default()
        })
    };
    let (limit, unit) = match e.kind.as_str() {
        "at_least" if e.holds.is_empty() => {
            let (bound, unit) = fixed("limit")?;
            (limits::at_least(bound), unit.to_string())
        }
        "at_most" => {
            let (bound, unit) = fixed("limit")?;
            (limits::at_most(bound), unit.to_string())
        }
        "between" => range_limit(&e.label, &quantity("low")?, &quantity("high")?).ok()?,
        "within" => {
            let (band, role) = [
                (Band::Absolute, "absolute"),
                (Band::Relative, "relative"),
                (Band::Factor, "factor"),
            ]
            .into_iter()
            .find(|(_, role)| e.limits.iter().any(|l| l.role == *role))?;
            band_limit(&e.label, &quantity("target")?, band, &quantity(role)?).ok()?
        }
        _ => return None,
    };
    let (low, high) = bounds(&limit);
    if low.into_iter().chain(high).any(|b| !b.is_finite()) {
        return None;
    }
    Some((limit, unit))
}

/// A limit's lower and upper bounds, as a cell holds them.
fn bounds(limit: &Limit) -> (Option<f64>, Option<f64>) {
    match &limit.kind {
        Some(limit::Kind::AtLeast(bound)) => (Some(*bound), None),
        Some(limit::Kind::AtMost(bound)) => (None, Some(*bound)),
        Some(limit::Kind::Between(range)) => (Some(range.low), Some(range.high)),
        None => (None, None),
    }
}

/// `limit`'s bounds, of `from`, in `to`, where each converts to a finite
/// value: never a number under a unit that it wasn't converted to.
fn bounds_in(limit: &Limit, from: &str, to: &str) -> Option<(Option<f64>, Option<f64>)> {
    let into = |bound: Option<f64>| -> Option<Option<f64>> {
        let Some(bound) = bound else {
            return Some(None);
        };
        let value = if from == to {
            bound
        } else {
            quantity::convert(bound, from, to).ok()?
        };
        value.is_finite().then_some(Some(value))
    };
    let (low, high) = bounds(limit);
    Some((into(low)?, into(high)?))
}

/// The unit with the prefix in which a line of `limit`, in `unit`, and of no
/// measurement is written: that of its largest bound, as `line_unit` writes
/// a line by its largest value.
fn stated_unit(limit: &Limit, unit: &str) -> String {
    let (low, high) = bounds(limit);
    let largest = low
        .into_iter()
        .chain(high)
        .map(f64::abs)
        .fold(0.0, f64::max);
    if largest == 0.0 || !largest.is_finite() {
        return unit.to_string();
    }
    quantity::with_prefix(largest, unit).1
}

/// A line's stated limit (`stated_limit`) as the line holds it: its text,
/// as `limit_text` writes a measured line's, and its bounds, in `unit`,
/// where each converts to it.
pub(crate) struct Stated {
    pub text: String,
    pub low: Option<f64>,
    pub high: Option<f64>,
}

impl Stated {
    pub(crate) fn of(limit: &Limit, from: &str, unit: &str) -> Option<Stated> {
        let (low, high) = bounds_in(limit, from, unit)?;
        Some(Stated {
            text: limit_text(limit, from, unit),
            low,
            high,
        })
    }
}

/// Of each line of one check that the check holds nothing of and whose
/// limit is its expectation's own (`stated_limit`), its limit and unit
/// written in the unit of its line in the other check, where that one is
/// measured in a unit that every bound of the limit converts to, finite:
/// so that the two checks of one line read alike, as the line before
/// layout of a test that needs the drawn layout and the line after layout
/// that judges it do. Else the line keeps its own.
pub(crate) fn align_stated(
    tests: &[proto::Test],
    before: &mut proto::Results,
    after: &mut proto::Results,
) {
    fn align(tests: &[proto::Test], lines: &mut [proto::Line], others: &[proto::Line]) {
        for line in lines.iter_mut() {
            if line.checked || line.limit.is_empty() || line.cells.iter().any(|c| c.measured) {
                continue;
            }
            let Some(other) = others
                .iter()
                .find(|o| same_row(o, line) && o.cells.iter().any(|c| c.measured))
            else {
                continue;
            };
            if other.unit == line.unit || !other.mixed.is_empty() {
                continue;
            }
            let Some((limit, unit)) = tests
                .iter()
                .find(|t| t.name == line.test)
                .and_then(|t| {
                    expectation_index(t, &line.expectation).and_then(|i| t.expectations.get(i))
                })
                .and_then(stated_limit)
            else {
                continue;
            };
            let Some(stated) = Stated::of(&limit, &unit, &other.unit) else {
                continue;
            };
            line.limit = stated.text;
            line.stated_low = stated.low;
            line.stated_high = stated.high;
            line.unit = other.unit.clone();
            line.difference_unit = difference_unit(&line.unit);
        }
    }
    align(tests, &mut before.lines, &after.lines);
    align(tests, &mut after.lines, &before.lines);
}

/// The ratio that a margin in dB of a line stands for: its decibels a
/// decade, 20 of an amplitude's, 10 of a power's, and whether the line's
/// unit or its conversion says which (`stated`), so that the page writes
/// the ratio as a percentage beside other lines' (`ratio_of`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MarginRatio {
    pub(crate) multiplier: f64,
    pub(crate) stated: bool,
}

/// How near failing a measurement is, on one scale across the lines, and
/// whether the page writes it as a percentage of a margin in decibels: the
/// report's relative margin; where the report records none and the margin
/// is in dB, the ratio that it stands for less 1, by `ratio`'s decibels a
/// decade, written where `ratio` is stated; else none, and the line ranks
/// after those that have one.
pub(crate) fn tightness(measurement: &Measurement, ratio: MarginRatio) -> Option<(f64, bool)> {
    if !measurement.no_relative_margin {
        let relative = measurement.relative_margin;
        return relative.is_finite().then_some((relative, false));
    }
    if difference_unit(&measurement.unit) != "dB" {
        return None;
    }
    let found = 10f64.powf(measurement.margin / ratio.multiplier) - 1.0;
    found.is_finite().then_some((found, ratio.stated))
}

/// The ratio that a margin in dB of a line in `unit` stands for: of a
/// level against a reference, alone or of a density, as `dBm` or `dBm/Hz`,
/// its linear unit's, by its power degree, a power's of `W` and of `W/Hz`,
/// an amplitude's of `V`; of dB, the one that the line's conversion of its
/// field names, `amplitude_db` an amplitude's and `power_db` a power's;
/// else an amplitude's, which ranks the line and isn't written, as dB alone
/// doesn't say which.
pub(crate) fn ratio_of(
    unit: &str,
    conversion: Option<crate::results_html::Decibels>,
) -> MarginRatio {
    let referenced =
        quantity::kind(unit) == Ok("level") && quantity::unspecified_ratio_level(unit) == Ok(false);
    let degree = referenced
        .then(|| quantity::normative(unit).ok())
        .flatten()
        .and_then(|linear| quantity::power_degree(&linear).ok());
    match (degree, conversion) {
        (Some(degree), _) if degree == quantity::Rational::HALF => MarginRatio {
            multiplier: 20.0,
            stated: true,
        },
        (Some(degree), _) if degree == quantity::Rational::ONE => MarginRatio {
            multiplier: 10.0,
            stated: true,
        },
        (_, Some(conversion)) => MarginRatio {
            multiplier: conversion.multiplier(),
            stated: true,
        },
        _ => MarginRatio {
            multiplier: 20.0,
            stated: false,
        },
    }
}

/// The ratio that a margin in dB of a spread by ratio stands for, as its
/// members say it (`spread_ratio`): a power's of `W/W`, an amplitude's of
/// `V/V`, each written; of members that say neither, an amplitude's, which
/// ranks the line and isn't written, as a margin in plain dB's.
pub(crate) fn spread_margin(said: Option<&str>) -> MarginRatio {
    match said {
        Some("W/W") => MarginRatio {
            multiplier: 10.0,
            stated: true,
        },
        Some(_) => MarginRatio {
            multiplier: 20.0,
            stated: true,
        },
        None => MarginRatio {
            multiplier: 20.0,
            stated: false,
        },
    }
}

/// Of a line whose value is a spread by ratio, `greatest_to_least_ratio(...)`
/// of `test`, its expectation's own or a derived value's that `expectation`
/// reads alone, the ratio that its margin in dB stands for, where its
/// members say it (decisions/specs.md, "A spread by ratio is ..."):
/// `Some(Some(ratio))` of members that a conversion inside it gives,
/// `power_db(...)` a power's, W/W, and `amplitude_db(...)` an amplitude's,
/// V/V, or of levels against a reference, as `to(..., "dBm")` states them or
/// the record of a group of `grouped` has their unit
/// (`ConditionReduction.member_unit`), by their linear unit's power degree
/// (`level_ratio`); `Some(None)` where nothing says, whose margin the page
/// writes in dB alone; none of a line of another value.
pub(crate) fn spread_ratio(
    test: &Test,
    expectation: &Expectation,
    grouped: &[&Measurement],
) -> Option<Option<&'static str>> {
    let (argument, derived) = if expectation.greatest_to_least_ratio {
        (expectation.value.as_option()?, "")
    } else {
        let read = spec_format::tree(expectation.value.as_option()?, true).ok()?;
        let quantity::evaluator::Node::Name(path) = &read.tree.node else {
            return None;
        };
        let [name] = path.as_slice() else {
            return None;
        };
        let entry = test
            .derived
            .iter()
            .find(|entry| &entry.name == name && entry.greatest_to_least_ratio)?;
        (entry.value.as_option()?, entry.name.as_str())
    };
    let recorded = || {
        grouped
            .iter()
            .flat_map(|m| m.group.reductions.iter())
            .find(|r| {
                r.kind.as_known()
                    == Some(measurement_rust_proto::ledare::ReductionKind::GREATEST_TO_LEAST_RATIO)
                    && r.derived == derived
            })
            .and_then(|r| level_ratio(&r.member_unit))
    };
    Some(converted_ratio(test, argument).or_else(recorded))
}

/// The conversion to dB that `expectation` of `test` reads through a plain
/// derived value, `g := power_db(response.gain)` held as `at_least(g, ...)`,
/// as `converted_ratio` follows one: `power_db` a power's and `amplitude_db`
/// an amplitude's, so that its margin in dB is written as the conversion's
/// percentage, as of the conversion written in the expectation itself; none
/// of another value.
fn aliased_decibels(
    test: &Test,
    expectation: &Expectation,
) -> Option<crate::results_html::Decibels> {
    let value = expectation.value.as_option()?;
    let read = spec_format::tree(value, true).ok()?;
    if !matches!(read.tree.node, quantity::evaluator::Node::Name(_)) {
        return None;
    }
    match converted_ratio(test, value)? {
        "W/W" => Some(crate::results_html::Decibels::Power),
        "V/V" => Some(crate::results_html::Decibels::Amplitude),
        _ => None,
    }
}

/// The ratio that `argument`'s figures are levels of, of `test`, where its
/// text says it: a conversion of a ratio to dB around it, `power_db(...)` a
/// power's and `amplitude_db(...)` an amplitude's, or `to(..., unit)` of a
/// level against a reference (`level_ratio`), itself or a plain derived
/// value's that it reads alone; else none.
fn converted_ratio(test: &Test, argument: &spec_format::model::Expression) -> Option<&'static str> {
    use quantity::evaluator::Node;
    let mut read = spec_format::tree(argument, true).ok()?.tree;
    // A derived value read alone is its value, each once.
    for _ in 0..=test.derived.len() {
        match &read.node {
            Node::Call(name, _) if name == "power_db" => return Some("W/W"),
            Node::Call(name, _) if name == "amplitude_db" => return Some("V/V"),
            Node::Convert(_, unit) => return level_ratio(unit),
            Node::Name(path) => {
                let [name] = path.as_slice() else {
                    return None;
                };
                let entry = test.derived.iter().find(|entry| {
                    &entry.name == name
                        && !(entry.sum
                            || entry.greatest
                            || entry.least
                            || entry.peak_to_peak
                            || entry.greatest_to_least_ratio)
                })?;
                read = spec_format::tree(entry.value.as_option()?, true).ok()?.tree;
            }
            _ => return None,
        }
    }
    None
}

/// Of a line whose value is a geometric statistic of `test`,
/// `geometric_sigma(...)` or `geometric_mean(...)`, to a chain of powers or
/// not, its expectation's own or a plain derived value's that `expectation`
/// reads alone, each once, the argument of the statistic, the samples'
/// figure, as a tree; none of a line of another value.
pub(crate) fn geometric_argument(
    test: &Test,
    expectation: &Expectation,
) -> Option<quantity::evaluator::Expr<quantity_from_python::Location>> {
    use quantity::evaluator::{Binary, Node};
    let mut converted = spec_format::tree(expectation.value.as_option()?, true).ok()?;
    for _ in 0..=test.derived.len() {
        let mut node = &converted.tree;
        while let Node::Binary(Binary::Power, base, _) = &node.node {
            node = base;
        }
        let Node::Name(path) = &node.node else {
            return None;
        };
        let [name] = path.as_slice() else {
            return None;
        };
        if let Some(read) = converted.statistics.iter().find(|r| &r.marker == name) {
            return bounds::geometric(read.statistic.name).then(|| read.argument.clone());
        }
        let entry = test.derived.iter().find(|entry| {
            &entry.name == name
                && !(entry.sum
                    || entry.greatest
                    || entry.least
                    || entry.peak_to_peak
                    || entry.greatest_to_least_ratio)
        })?;
        converted = spec_format::tree(entry.value.as_option()?, true).ok()?;
    }
    None
}

/// The ratio that a geometric statistic's samples, `argument`'s figures of
/// `test`, are levels of, where its text says it: a conversion of a ratio
/// to dB, `power_db(...)` a power's and `amplitude_db(...)` an amplitude's,
/// `to(..., unit)` of a level against a reference (`level_ratio`), or a
/// plain derived value that it reads alone, each once; else none, as of a
/// measure's field, which a type declares in a linear unit alone.
fn samples_ratio(
    test: &Test,
    argument: &quantity::evaluator::Expr<quantity_from_python::Location>,
) -> Option<&'static str> {
    use quantity::evaluator::Node;
    let mut read = argument.clone();
    for _ in 0..=test.derived.len() {
        match &read.node {
            Node::Call(name, _) if name == "power_db" => return Some("W/W"),
            Node::Call(name, _) if name == "amplitude_db" => return Some("V/V"),
            Node::Convert(_, unit) => return level_ratio(unit),
            Node::Name(path) => {
                let [name] = path.as_slice() else {
                    return None;
                };
                let entry = test.derived.iter().find(|entry| {
                    &entry.name == name
                        && !(entry.sum
                            || entry.greatest
                            || entry.least
                            || entry.peak_to_peak
                            || entry.greatest_to_least_ratio)
                })?;
                read = spec_format::tree(entry.value.as_option()?, true).ok()?.tree;
            }
            _ => return None,
        }
    }
    None
}

/// The ratio that levels in `unit` against a reference are of, by their
/// linear unit's power degree: an amplitude's, V/V, of `dBV`, a power's,
/// W/W, of `dBm`; none of `dB`, which says neither, and of a linear unit.
fn level_ratio(unit: &str) -> Option<&'static str> {
    let referenced =
        quantity::kind(unit) == Ok("level") && quantity::unspecified_ratio_level(unit) == Ok(false);
    if !referenced {
        return None;
    }
    let degree = quantity::power_degree(&quantity::normative(unit).ok()?).ok()?;
    if degree == quantity::Rational::HALF {
        Some("V/V")
    } else if degree == quantity::Rational::ONE {
        Some("W/W")
    } else {
        None
    }
}

/// Which of the report's figures of a line of a Monte Carlo statistic
/// stand on its samples' axis, by the line's value, `converted`: of a bare
/// `mean(x)`, all of them, "mean"; of `abs(mean(x))`, its estimate as the
/// mean and its bound and limit either side of 0, "abs"; of `sigma(x)` and
/// of `k * sigma(x)`, `k` a positive number, each either side of the
/// samples' mean, as their spread is k times a deviation of x, "spread";
/// of a bare `geometric_mean(x)`, all of them, "geometric_mean"; of
/// `geometric_sigma(x)` and of `geometric_sigma(x) ** k`, a chain of powers
/// too, `(geometric_sigma(x) ** 2) ** 3`, each a factor either side of the
/// samples' geometric mean by ratio, "geometric_spread";
/// of any other expression, none, "", as its figures are of no figure of a
/// sample (a 3 mV limit of `mean(x) - q("5 mV")` stands at 8 mV of x).
pub(crate) fn sample_axis(converted: &spec_format::Converted) -> &'static str {
    use quantity::evaluator::{Binary, Expr, Node};
    let [read] = converted.statistics.as_slice() else {
        return "";
    };
    let is_it = |e: &Expr<quantity_from_python::Location>| matches!(&e.node, Node::Name(path) if path.len() == 1 && path[0] == read.marker);
    let number = |e: &Expr<quantity_from_python::Location>| matches!(e.node, Node::Number(k) if k > 0.0 && k.is_finite());
    let name = read.statistic.name;
    match &converted.tree.node {
        _ if is_it(&converted.tree) => match name {
            "mean" => "mean",
            "sigma" => "spread",
            bounds::GEOMETRIC_MEAN => "geometric_mean",
            bounds::GEOMETRIC_SIGMA => "geometric_spread",
            _ => "",
        },
        Node::Call(function, args)
            if function == "abs"
                && name == "mean"
                && matches!(args.as_slice(), [one] if is_it(one)) =>
        {
            "abs"
        }
        Node::Binary(Binary::Multiply, a, b)
            if name == "sigma" && ((number(a) && is_it(b)) || (is_it(a) && number(b))) =>
        {
            "spread"
        }
        _ if name == bounds::GEOMETRIC_SIGMA
            && !powers(&converted.tree, &is_it).is_empty()
            && powers(&converted.tree, &is_it).iter().all(|k| number(k)) =>
        {
            "geometric_spread"
        }
        _ => "",
    }
}

/// The exponents of `expr` where it is a chain of powers of what `is_it`
/// says is a statistic's marker, `(marker ** 2) ** 3`, outermost first; none
/// of anything else.
pub(crate) fn powers<'e>(
    expr: &'e quantity::evaluator::Expr<quantity_from_python::Location>,
    is_it: &dyn Fn(&quantity::evaluator::Expr<quantity_from_python::Location>) -> bool,
) -> Vec<&'e quantity::evaluator::Expr<quantity_from_python::Location>> {
    use quantity::evaluator::{Binary, Node};
    let mut found = Vec::new();
    let mut at = expr;
    while let Node::Binary(Binary::Power, base, exponent) = &at.node {
        found.push(exponent.as_ref());
        if is_it(base) {
            return found;
        }
        at = base;
    }
    Vec::new()
}

/// The key and path part of the element of a collection, crossed at `crossing`,
/// that the line `label` of an expectation labelled `pattern` reads: the key
/// whose label, `pattern` with the key in its `{}`, is `label` exactly, never
/// by a part of it; refused where no key, or more than one, gives the label, or
/// the pattern names no key.
fn member_key<'c>(
    crossing: &'c Crossing,
    pattern: &str,
    label: &str,
) -> Result<(&'c str, &'c str), String> {
    if !pattern.contains("{}") {
        return Err(format!(
            "the label {pattern:?} names no key of the collection"
        ));
    }
    let found: Vec<(&str, &str)> = crossing
        .keys
        .iter()
        .filter(|(key, _)| pattern.replace("{}", key) == label)
        .map(|(key, part)| (key.as_str(), part.as_str()))
        .collect();
    match found.as_slice() {
        [one] => Ok(*one),
        [] => Err(format!(
            "no key of the collection gives the line's label {label:?}"
        )),
        _ => Err(format!(
            "several keys of the collection give the line's label {label:?}"
        )),
    }
}

/// The path of the element of a collection, crossed at `crossing` by
/// `path`, that the line `label` of an expectation labelled `pattern` reads:
/// the key whose label, `pattern` with the key in its `{}`, is `label`
/// exactly, never by a part of it; refused where no key, or more than
/// one, gives the label, or the pattern names no key.
#[cfg(test)]
pub(crate) fn member_path(
    crossing: &Crossing,
    path: &[String],
    pattern: &str,
    label: &str,
) -> Result<Vec<String>, String> {
    let (_, part) = member_key(crossing, pattern, label)?;
    Ok(crossing.element(path, part))
}

/// The path of the element of a collection, crossed at `crossing` by
/// `path`, that `key` names (`Measurement.every.key`): refused where no
/// element of the collection has that key.
pub(crate) fn key_path(
    crossing: &Crossing,
    path: &[String],
    key: &str,
) -> Result<Vec<String>, String> {
    let found: Vec<&String> = crossing
        .keys
        .iter()
        .filter(|(k, _)| k == key)
        .map(|(_, part)| part)
        .collect();
    match found.as_slice() {
        [part] => Ok(crossing.element(path, part)),
        [] => Err(format!("no element of the collection has the key {key:?}")),
        _ => Err(format!(
            "several elements of the collection have the key {key:?}"
        )),
    }
}

/// Whether values in `from` convert to `to` by a positive linear scaling
/// (`y = k * x`, `k > 0`), so sample values, their mean and their standard
/// deviation all scale identically (never through a logarithm or offset).
pub(crate) fn linear_scale(from: &str, to: &str) -> bool {
    if from.is_empty() || to.is_empty() || from == to {
        return false;
    }
    let (Ok(from_kind), Ok(to_kind)) = (quantity::kind(from), quantity::kind(to)) else {
        return false;
    };
    matches!(from_kind, "linear" | "slope")
        && from_kind == to_kind
        && quantity::same_dimension(from, to) == Ok(true)
}

/// Which element of a collection a statistic's line samples at one condition:
/// an `each(...)` member's by its pattern and line label, or a `worst(...)`
/// line's by a member's key at that condition (`Measurement.every.key` for the
/// judged member, or any key of `Measurement.every.members`).
#[derive(Clone, Copy)]
enum SampleMember<'a> {
    Each(&'a str, &'a str),
    Every { key: &'a str, judged: bool },
}

/// The geometric mean and geometric standard deviation of `values`, the
/// mean and the sample standard deviation of their logarithms: of linear
/// values their natural logarithms', each figure its exponential, the
/// deviation a factor; of values in dB or levels, `logarithmic`, their
/// values' own, the deviation in dB. `None` where a linear value isn't
/// positive, which has no logarithm, or either figure isn't finite.
fn geometric_moments(values: &[f64], logarithmic: bool) -> Option<(f64, f64)> {
    if logarithmic {
        return mean_sigma(values);
    }
    if !values.iter().all(|value| *value > 0.0) {
        return None;
    }
    let logs: Vec<f64> = values.iter().map(|value| value.ln()).collect();
    let (mean, sigma) = mean_sigma(&logs)?;
    let (mean, sigma) = (mean.exp(), sigma.exp());
    (mean.is_finite() && sigma.is_finite()).then_some((mean, sigma))
}

/// The sample mean and sample standard deviation of `values`, or `None` when
/// either is not finite.
fn mean_sigma(values: &[f64]) -> Option<(f64, f64)> {
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count.max(1.0);
    let sigma = if values.len() > 1 {
        (values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (count - 1.0)).sqrt()
    } else {
        0.0
    };
    (mean.is_finite() && sigma.is_finite()).then_some((mean, sigma))
}

/// Shown on the Samples tab when a cell merges several runner conditions that
/// the report records alike.
pub(crate) const MERGED_SAMPLES_NOTE: &str = "This cell holds several conditions that the report records alike, so their samples cannot be told apart; no samples are shown.";

/// Why one condition's samples could not be read: a pool/extraction error (shown
/// as an error) or a view-side inability to identify or evaluate the samples
/// (shown as a plain note, never as a fault of the spec).
#[derive(Clone)]
enum SampleError {
    Extraction(String),
    View(String),
}

/// Renames every bare `Node::Name([from])` in `expr` to `[to]`.
fn rename_marker(
    expr: &mut quantity::evaluator::Expr<quantity_from_python::Location>,
    from: &str,
    to: &str,
) {
    use quantity::evaluator::Node;
    let mut stack = vec![expr];
    while let Some(node) = stack.pop() {
        match &mut node.node {
            Node::Name(path) if path.len() == 1 && path[0] == from => {
                path[0] = to.to_string();
            }
            Node::Unary(_, inner) | Node::Convert(inner, _) => stack.push(inner),
            Node::Binary(_, a, b) => {
                stack.push(a);
                stack.push(b);
            }
            Node::Call(_, args) => stack.extend(args.iter_mut()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
}

/// Replaces every bare reference in `target.tree` to a derived entry in
/// `spec_test.derived[..limit]` that carries a statistic (`stat_derived[idx]`
/// is `Some`) with that entry's tree, appending its statistics under fresh
/// markers.
fn splice_derived_statistics(
    target: &mut spec_format::Converted,
    spec_test: &Test,
    stat_derived: &[Option<spec_format::Converted>],
    limit: usize,
    next_marker: &mut usize,
) {
    use quantity::evaluator::Node;
    let mut stack = vec![&mut target.tree];
    while let Some(node) = stack.pop() {
        let replacement = if let Node::Name(path) = &node.node {
            if let [root] = path.as_slice()
                && !spec_test.measures.iter().any(|m| m.name == *root)
                && let Some(idx) = spec_test.derived[..limit]
                    .iter()
                    .position(|d| d.name == *root)
                && let Some(child) = &stat_derived[idx]
            {
                let mut child_tree = child.tree.clone();
                for read in &child.statistics {
                    let fresh = format!("__spliced_statistic_{}__", *next_marker);
                    *next_marker += 1;
                    rename_marker(&mut child_tree, &read.marker, &fresh);
                    let mut moved = read.clone();
                    moved.marker = fresh;
                    target.statistics.push(moved);
                }
                Some(child_tree)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(child_tree) = replacement {
            *node = child_tree;
            continue;
        }
        match &mut node.node {
            Node::Unary(_, inner) | Node::Convert(inner, _) => stack.push(inner),
            Node::Binary(_, a, b) => {
                stack.push(a);
                stack.push(b);
            }
            Node::Call(_, args) => stack.extend(args.iter_mut()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
}

/// Splices any `spec_test.derived` entry that (directly or transitively)
/// holds a Monte Carlo statistic into `converted`, so expressions such as
/// `3 * spread`, `abs(mu)` or `abs(mu + gradient_offset)` (where
/// `spread := sigma(...)`, `mu := mean(...)`, and `gradient_offset` holds a
/// gradient sensitivity) expose only the Monte Carlo statistic and preserve
/// the inline expression's sample-axis shape.
fn inline_derived_statistics(spec_test: &Test, converted: &mut spec_format::Converted) {
    if spec_test.derived.is_empty() {
        return;
    }
    let has_monte_carlo = |c: &spec_format::Converted| {
        c.statistics
            .iter()
            .any(|read| read.statistic.population == spec_format::Population::MonteCarlo)
    };
    let mut stat_derived: Vec<Option<spec_format::Converted>> =
        Vec::with_capacity(spec_test.derived.len());
    let mut next_marker = 0usize;
    for (idx, entry) in spec_test.derived.iter().enumerate() {
        if entry.sum
            || entry.greatest
            || entry.least
            || entry.peak_to_peak
            || entry.greatest_to_least_ratio
        {
            stat_derived.push(None);
            continue;
        }
        let Some(expr) = entry.value.as_option() else {
            stat_derived.push(None);
            continue;
        };
        let Ok(mut entry_conv) = spec_format::tree(expr, true) else {
            stat_derived.push(None);
            continue;
        };
        splice_derived_statistics(
            &mut entry_conv,
            spec_test,
            &stat_derived,
            idx,
            &mut next_marker,
        );
        if has_monte_carlo(&entry_conv) {
            stat_derived.push(Some(entry_conv));
        } else {
            stat_derived.push(None);
        }
    }
    splice_derived_statistics(
        converted,
        spec_test,
        &stat_derived,
        spec_test.derived.len(),
        &mut next_marker,
    );
}

/// The indices of `measurements`, a line's at its conditions, worst first
/// by the report's own rule (expectations::order: by relative margin where
/// every one has one, else by margin; a figure that isn't a number first, a
/// failure before a pass at one figure, ties in their order), so that the
/// page's worst of any of its conditions is the one that the report would
/// pick.
pub(crate) fn worst_first<M: std::borrow::Borrow<Measurement>>(measurements: &[M]) -> Vec<usize> {
    let by_margin = expectations::order::by_margin(measurements);
    let worse = |a: usize, b: usize| {
        let pair = [measurements[b].borrow(), measurements[a].borrow()];
        expectations::order::least(&pair, by_margin) == Some(1)
    };
    let mut order: Vec<usize> = (0..measurements.len()).collect();
    order.sort_by(|&a, &b| {
        if worse(a, b) {
            std::cmp::Ordering::Less
        } else if worse(b, a) {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    order
}

/// The rank of each line of `results` among them, tightest first, as the
/// page's "Tightest first", its header and the summary's "Tightest" read
/// it: a line that a measurement failed at, by its error, of a line of
/// groups one that a group erred at though no group measured
/// (`erred_groups`); one that failed with no tightness; those with one, by
/// it, a failure's being below 0; those that pass with none; the
/// unchecked; each group in the spec's order. Each line's group too: 0 to 4
/// in that order.
pub fn tightest_first(results: &proto::Results) -> Vec<(usize, u8)> {
    let mut keyed: Vec<(u8, f64, usize)> = results
        .lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
            let cells = line_cells(line);
            let failed = cells.iter().any(|c| {
                !c.measured
                    && !c.error.is_empty()
                    && c.error != crate::fill::NO_MEASUREMENT
                    && c.error != crate::fill::NOT_RUN_AFTER_LAYOUT
            });
            let missing = cells
                .iter()
                .any(|c| !c.measured && c.error != crate::fill::NOT_RUN_AFTER_LAYOUT);
            let worst = worst_of(line).map(|(cell, _)| cell).filter(|c| c.measured);
            let (group, value) = if !line.checked && erred_groups(line).is_empty() {
                (4, 0.0)
            } else if failed || missing || !line.refused.is_empty() {
                (0, 0.0)
            } else if let Some(cell) = worst.filter(|c| c.ranked) {
                (2, cell.tightness)
            } else if !line.passed {
                (1, 0.0)
            } else {
                (3, 0.0)
            };
            (group, value, i)
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1)).then(a.2.cmp(&b.2)));
    let mut ranks = vec![(0, 0); keyed.len()];
    for (rank, (group, _, i)) in keyed.into_iter().enumerate() {
        ranks[i] = (rank, group);
    }
    ranks
}

/// The tightest line of `results`, which the page's header and the
/// summary name: the first by `tightest_first` of those whose worst cell
/// has a tightness, a failure's first.
pub fn tightest(results: &proto::Results) -> Option<&proto::Line> {
    let ranks = tightest_first(results);
    results
        .lines
        .iter()
        .zip(&ranks)
        .filter(|(line, (_, group))| *group == 2 && worst_of(line).is_some())
        .min_by_key(|(_, (rank, _))| *rank)
        .map(|(line, _)| line)
}

/// The cells of `line` that hold its measurements: its conditions', or of a
/// line of groups its groups'.
pub(crate) fn line_cells(line: &proto::Line) -> Vec<&proto::Cell> {
    if line.groups.is_empty() {
        line.cells.iter().collect()
    } else {
        line.groups
            .iter()
            .filter_map(|group| group.cell.as_option())
            .collect()
    }
}

/// The errors of `results` that `line` is of, its test's that no line
/// owns apart: never a group's error, which its own group's cell holds
/// (`erred_groups`), nor a label's that the run refused, which its own
/// line holds (`Line.refused`); each records a label (`Problem.label`).
pub(crate) fn line_errors<'r>(
    results: &'r proto::Results,
    line: &proto::Line,
) -> Vec<&'r proto::Problem> {
    results
        .errors
        .iter()
        .filter(|e| {
            (e.test == line.test || e.test.strip_prefix("test_") == Some(&line.test))
                && e.label.is_empty()
        })
        .collect()
}

/// Whether the measured cells of `line` (`line_cells`), a condition's or a
/// group's, state more than one limit, as a limit by condition, or by
/// group, does.
pub(crate) fn limits_differ(line: &proto::Line) -> bool {
    let mut limits: Vec<&str> = line_cells(line)
        .into_iter()
        .filter(|c| c.measured && !c.limit.is_empty())
        .map(|c| c.limit.as_str())
        .collect();
    limits.dedup();
    limits.len() > 1
}

/// Of a line of groups, each group that erred, its name and why, in the
/// groups' order: one that no measurement is of and whose expectation's
/// error the report records (`group_cells`), never one that a check left
/// out or didn't run; none of any other line. A line with one errs, whether
/// or not another group measured, as the page's row, the summary, the
/// fallback and the ranking each say it.
pub(crate) fn erred_groups(line: &proto::Line) -> Vec<(&str, &str)> {
    line.groups
        .iter()
        .filter_map(|group| {
            let cell = group.cell.as_option()?;
            (!cell.measured
                && !cell.error.is_empty()
                && cell.error != crate::fill::NO_MEASUREMENT
                && cell.error != crate::fill::NOT_RUN_AFTER_LAYOUT)
                .then_some((group.name.as_str(), cell.error.as_str()))
        })
        .collect()
}

/// The cell of `line`'s worst measurement, a condition's or, of a line of
/// groups, its worst group's with the group's name; none where it has none.
pub(crate) fn worst_of(line: &proto::Line) -> Option<(&proto::Cell, Option<&str>)> {
    if line.groups.is_empty() {
        let at = usize::try_from(line.worst).ok()?;
        return line.cells.get(at).map(|cell| (cell, None));
    }
    let at = usize::try_from(line.worst_group?).ok()?;
    let group = line.groups.get(at)?;
    Some((group.cell.as_option()?, Some(group.name.as_str())))
}

/// A dB margin's tightness as the page and the summary write it beside
/// relative margins: "≈ +6.7%".
pub fn decibel_percent(tightness: f64) -> String {
    format!("≈ {:+.1}%", tightness * 100.0)
}

fn cell_of(measurement: &Measurement, index: u32, unit: &str, ratio: MarginRatio) -> proto::Cell {
    let value = converted(measurement.value, &measurement.unit, unit);
    let limit = measurement
        .limit
        .as_option()
        .map(|limit| limit_text(limit, &measurement.unit, unit))
        .unwrap_or_default();
    let ranked = tightness(measurement, ratio);
    let margin_text = if measurement.no_relative_margin {
        let unit = quantity::difference_unit(&measurement.unit).unwrap_or_default();
        let shown = significant(measurement.margin);
        let signed = if measurement.margin >= 0.0 {
            format!("+{shown}")
        } else {
            shown
        };
        with_unit(signed, &unit)
    } else {
        format!("{:+.1}%", measurement.relative_margin * 100.0)
    };
    let (low, high) = match measurement.limit.as_option().and_then(|l| l.kind.as_ref()) {
        Some(limit::Kind::AtLeast(bound)) => {
            (Some(converted(*bound, &measurement.unit, unit)), None)
        }
        Some(limit::Kind::AtMost(bound)) => {
            (None, Some(converted(*bound, &measurement.unit, unit)))
        }
        Some(limit::Kind::Between(range)) => (
            Some(converted(range.low, &measurement.unit, unit)),
            Some(converted(range.high, &measurement.unit, unit)),
        ),
        None => (None, None),
    };
    let sampled = measurement
        .sampled
        .as_option()
        .map(|sampled| {
            let (estimate, shown) = in_unit(sampled.estimate, &measurement.unit, unit);
            // A geometric statistic's says so (`Sampled.geometric`).
            let of = if sampled.geometric {
                "a geometric estimate"
            } else {
                "an estimate"
            };
            format!(
                "the {:.0}% confidence bound of {of} of {} from {} samples",
                sampled.confidence * 100.0,
                with_unit(significant(estimate), shown),
                sampled.samples
            )
        })
        .unwrap_or_default();
    let estimate = measurement
        .sampled
        .as_option()
        .map(|sampled| converted(sampled.estimate, &measurement.unit, unit));
    let every = measurement
        .every
        .as_option()
        .map(|every| {
            format!(
                "the one nearest failing of {}, at [{}]",
                every.count, every.key
            )
        })
        .unwrap_or_default();
    let every_key = measurement.every.as_option().map(|every| every.key.clone());
    let reduced = measurement
        .collection_reduction
        .as_option()
        .map(reading::words::describe_collection_reduction)
        .unwrap_or_default();
    let every_members = measurement
        .every
        .as_option()
        .map(|every| {
            every
                .members
                .iter()
                .map(|member| proto::EveryMember {
                    key: member.key.clone(),
                    value: converted(member.value, &measurement.unit, unit),
                    estimate: member
                        .estimate
                        .map(|est| converted(est, &measurement.unit, unit)),
                    ..Default::default()
                })
                .collect()
        })
        .unwrap_or_default();
    proto::Cell {
        condition: index,
        measured: true,
        value,
        text: significant(value),
        limit,
        margin: measurement.margin,
        relative_margin: measurement.relative_margin,
        margin_text,
        passed: measurement.passed,
        tightness: ranked.map_or(0.0, |(t, _)| t),
        ranked: ranked.is_some(),
        from_decibels: ranked.is_some_and(|(_, db)| db),
        sampled,
        every,
        every_key,
        every_members,
        reduced,
        low,
        high,
        unit_margin: difference(measurement.margin, &measurement.unit, unit),
        estimate,
        samples: measurement.sampled.as_option().map_or(0, |s| s.samples),
        confidence: measurement
            .sampled
            .as_option()
            .map_or(0.0, |s| s.confidence),
        ..Default::default()
    }
}

/// A difference of values of `from`, as a margin is, in `to`: of a level
/// or a temperature, as it is; of a linear unit, scaled by its prefix.
pub(crate) fn difference(value: f64, from: &str, to: &str) -> f64 {
    if from == to {
        return value;
    }
    match (
        quantity::convert(value, from, to),
        quantity::convert(0.0, from, to),
    ) {
        (Ok(shown), Ok(zero)) => shown - zero,
        _ => value,
    }
}

/// The unit of a difference of values of `unit`: its own, "dB" of a level,
/// "K" of degC.
pub(crate) fn difference_unit(unit: &str) -> String {
    match unit {
        "" | "1" => unit.to_string(),
        unit => quantity::difference_unit(unit).unwrap_or_else(|_| unit.to_string()),
    }
}

impl Filler<'_> {
    /// The results of `check` on `view`'s tests, or why they can't be read.
    pub(crate) fn results(
        &self,
        view: &proto::BenchView,
        check: &Check,
    ) -> Result<proto::Results, Vec<String>> {
        let one = |why: String| vec![why];
        // The block under test whose layout's figures the spec reads: the
        // pool's after layout, else the view's own.
        let block = check
            .block_under_test
            .as_ref()
            .unwrap_or(&self.loaded.block);
        let merged = reading::merges::merge(&check.reports).map_err(|e| one(e.to_string()))?;
        let [report] = merged.as_slice() else {
            return Err(one(format!(
                "the reports are of {} checks, where a view shows one",
                merged.len()
            )));
        };
        let is_extracted = report.netlist.as_known() == Some(Netlist::EXTRACTED);
        let netlist = if is_extracted {
            "extracted"
        } else {
            "schematic"
        };
        let responses: protocol::Responses = build_decode::decode(&check.extracted)
            .map_err(|e| one(format!("the pool's extractions don't decode: {e}")))?;
        let expected = ExpectedResults::from_loaded(self.loaded);
        let mut outcomes: HashMap<&str, &Option<Outcome>> = HashMap::new();
        for response in &responses.responses {
            if outcomes
                .insert(response.id.as_str(), &response.outcome)
                .is_some()
            {
                return Err(one(format!("{} is extracted twice", response.id)));
            }
        }
        // Only build `Extracted` / `Evaluation` when at least one test uses
        // `derived`, so the view reuses the runner's exact derived evaluator
        // (including gradient sensitivities and collection reductions) with
        // zero overhead on specs without `derived`.
        let extracted_for_derived: Option<Extracted> =
            if self.loaded.spec.tests.iter().any(|t| !t.derived.is_empty()) {
                Some(Extracted::new(self.loaded.pool.clone(), &expected, &responses).map_err(one)?)
            } else {
                None
            };
        let derived_evaluation = extracted_for_derived.as_ref().map(|extracted| Evaluation {
            spec_file: self.file(Of::Spec),
            formulas: &self.loaded.spec_formulas,
            messages: &self.loaded.messages,
            block,
            extracted,
            typed: &spec_runner::evaluation::UNTYPED,
        });

        let mut lines = Vec::new();
        let mut returned = Vec::new();
        let mut samples = Vec::new();
        // The report's measurements that join none of their test's
        // conditions, which fail the view's action.
        let mut unjoined: Vec<String> = Vec::new();
        // The tests' conditions stated more than once.
        for (test, spec_test) in view.tests.iter().zip(&self.loaded.spec.tests) {
            let expanded = self.loaded.spec_formulas.expanded(
                &spec_test.conditions,
                &spec_test.added,
                &self.loaded.spec_file,
            );
            let resolved_conditions: Vec<spec_fixtures::conditions::Condition> = expanded
                .as_ref()
                .ok()
                .and_then(|expanded| spec_fixtures::conditions::resolve(expanded, self.pdk).ok())
                .unwrap_or_default();
            // Its expectations held at groups of its conditions, of a
            // reduction over them, with the groups that the report's cases
            // are of, planned as the runner plans them.
            let mut planned = expanded.as_ref().ok().and_then(|expanded| {
                spec_runner::report::cases(
                    spec_test,
                    &resolved_conditions,
                    expanded,
                    &self.loaded.spec_formulas,
                )
                .ok()
            });
            let conditions = test
                .conditions
                .as_option()
                .map(|c| c.conditions.as_slice())
                .unwrap_or_default();
            // On an extracted check whose `after_layout` narrows conditions on
            // this PDK, determine which runner condition indices actually ran
            // so omitted cells are marked `NOT_RUN_AFTER_LAYOUT` rather than
            // missing/failed.
            let active_runner_indices: Option<HashSet<u32>> = if is_extracted {
                spec_runner::plan::effective_test(
                    spec_test,
                    &self.loaded.spec_formulas,
                    &self.loaded.spec_file,
                    self.pdk,
                    true,
                )
                .ok()
                .filter(|eff| eff.subset_conditions.is_some())
                .map(|eff| {
                    eff.run_indices
                        .into_iter()
                        .filter_map(|idx| u32::try_from(idx).ok())
                        .collect()
                })
            } else {
                None
            };
            // Of a check after layout that runs a subset of the test's
            // conditions, the groups that it runs, each whole, as the plan
            // holds them; a group that it doesn't run has no place.
            if let (Some(active), Some(planned)) = (&active_runner_indices, planned.as_mut()) {
                for case in &mut planned.grouped {
                    case.groups.retain(|members| {
                        members
                            .iter()
                            .all(|&member| u32::try_from(member).is_ok_and(|m| active.contains(&m)))
                    });
                }
            }
            let is_omitted = |i: usize| -> bool {
                let Some(active) = active_runner_indices.as_ref() else {
                    return false;
                };
                let cond = &conditions[i];
                if cond.indices.is_empty() {
                    !active.contains(&runner_index(conditions, i))
                } else {
                    !cond.indices.iter().any(|idx| active.contains(idx))
                }
            };
            // The test's conditions, one of each identity, by it; and the
            // one that a recorded condition is.
            let index: HashMap<String, u32> = conditions
                .iter()
                .enumerate()
                .map(|(i, c)| (condition_identity(c), u32::try_from(i).unwrap_or(u32::MAX)))
                .collect();
            let at = |condition: &Recorded| -> Option<u32> {
                recorded_identity(condition).and_then(|key| index.get(&key).copied())
            };
            // The test's errors, by the conditions at which each stands; a
            // group's none, whose condition, as of a collapsed passive
            // corner at the typical one's, may read as one of the test's.
            let mut errors: HashMap<u32, String> = HashMap::new();
            for error in report
                .errors
                .iter()
                .filter(|e| same_test(&e.test, &test.name) && e.group_conditions.is_empty())
            {
                if let Some(i) = error.condition.as_option().and_then(at) {
                    errors.entry(i).or_insert_with(|| error.message.clone());
                }
            }
            // Each condition's refused calls, of the measures that aren't a
            // population's.
            let mut refused: HashMap<u32, String> = HashMap::new();
            for i in 0..conditions.len() {
                if is_omitted(i) {
                    continue;
                }
                let runner = runner_index(conditions, i);
                for measure in &test.measures {
                    let id = format!("{}/{runner}/{}/0", test.name, measure.name);
                    let Some(outcome) = outcomes.get(id.as_str()).copied() else {
                        continue;
                    };
                    if let Err(why) = self.decoded(&expected, &id, Some(outcome)) {
                        let message = if matches!(outcome, Some(Outcome::Error(_))) {
                            format!("{}: {why}", measure.name)
                        } else {
                            why
                        };
                        refused
                            .entry(u32::try_from(i).unwrap_or(u32::MAX))
                            .or_insert(message);
                    }
                }
            }
            // Whether the report holds an error of the test, at a condition
            // or none, or a call of it refused.
            let erred =
                !refused.is_empty() || report.errors.iter().any(|e| same_test(&e.test, &test.name));
            // The keys of each collection that an expectation of
            // `each(...)` reads across, whose keys no file declares, as the
            // pool's results have them.
            let collections: HashMap<usize, Vec<String>> = test
                .expectations
                .iter()
                .zip(&spec_test.expectations)
                .enumerate()
                .filter(|(_, (e, _))| e.members.is_empty() && e.label.contains("{}"))
                .filter_map(|(i, (_, e))| {
                    self.collection_keys(
                        test,
                        spec_test,
                        e,
                        &expected,
                        &outcomes,
                        block,
                        is_extracted,
                        active_runner_indices.as_ref(),
                    )
                    .map(|k| (i, k))
                })
                .collect();
            let keys = |i: usize| collections.get(&i).cloned();
            // The test's rows, each its label, as shown, and the expectations
            // that it is of, by their positions among the test's and of
            // `each(...)` their keys: of a group's measurements the ones that
            // their records name (`Group.expectation`, `Group.key`), as a
            // label is no expectation's identity; of a measurement at a
            // condition the one whose label, a member's or a pattern's with
            // the collection's keys, it is (`candidates`).
            let of_test = || {
                report
                    .expectations
                    .iter()
                    .filter(|s| same_test(&s.test, &test.name))
            };
            // The expectations held at groups, by their positions.
            let grouped_at: BTreeSet<usize> = planned
                .as_ref()
                .map(|p| p.grouped.iter().map(|case| case.index).collect())
                .unwrap_or_default();
            let owners_of = |label: &str| -> Owners {
                let mut found: Owners = Vec::new();
                for m in report.measurements.iter().filter(|m| {
                    same_test(&m.test, &test.name) && m.label == label && m.group.is_set()
                }) {
                    let Ok(at) = usize::try_from(m.group.expectation) else {
                        continue;
                    };
                    let key = (!m.group.key.is_empty()).then(|| m.group.key.clone());
                    if !found.contains(&(at, key.clone())) {
                        found.push((at, key));
                    }
                }
                // Of a measurement at a condition, its expectation as its
                // label gives it, of the expectations held at each condition
                // alone: one held at groups is a row's by its records alone,
                // never by its label's words.
                for owner in candidates(test, &keys, label).0 {
                    if !grouped_at.contains(&owner.0) && !found.iter().any(|(at, _)| *at == owner.0)
                    {
                        found.push(owner);
                    }
                }
                found.sort();
                found
            };
            // The labels that the report holds of the test, its summaries'
            // in their order, then those that it keeps the measurements of
            // but gives no summary, as of a label of different units, each
            // with its owners.
            let mut reported: Vec<(String, Owners)> = Vec::new();
            for summary in of_test() {
                if !reported.iter().any(|(l, _)| *l == summary.label) {
                    reported.push((summary.label.clone(), owners_of(&summary.label)));
                }
            }
            for measurement in report
                .measurements
                .iter()
                .filter(|m| same_test(&m.test, &test.name))
            {
                if !reported.iter().any(|(l, _)| *l == measurement.label) {
                    reported.push((measurement.label.clone(), owners_of(&measurement.label)));
                }
            }
            // Its found owner, as `owner` says it: of one expectation, it
            // and its key; else of none or several, why.
            let found_of = |label: &str, owners: &[(usize, Option<String>)]| -> Owner {
                match owners {
                    [(index, key)] => Owner::Of(*index, key.clone()),
                    _ => owner(test, &keys, label),
                }
            };
            // The test's group errors, by the expectation that each records.
            let erred_at: BTreeSet<usize> = report
                .errors
                .iter()
                .filter(|e| same_test(&e.test, &test.name) && !e.group_conditions.is_empty())
                .filter_map(|e| e.expectation.and_then(|at| usize::try_from(at).ok()))
                .collect();
            // Each row in the spec's order of its expectations: of each, the
            // rows that are of it alone, then, of one that no row is of, its
            // placeholder; then the rows of several expectations or of none,
            // as the report gives them, never guessed.
            let mut labels: Vec<Row> = Vec::new();
            let is_of = |owners: &[(usize, Option<String>)], i: usize| {
                owners.iter().any(|(at, _)| *at == i)
            };
            for (i, expectation) in spec_test.expectations.iter().enumerate() {
                for (label, owners) in &reported {
                    if matches!(owners.as_slice(), [(at, _)] if *at == i) {
                        labels.push((
                            label.clone(),
                            Some(expectation),
                            found_of(label, owners),
                            owners.clone(),
                            true,
                        ));
                    }
                }
                if reported.iter().any(|(_, owners)| is_of(owners, i)) {
                    continue;
                }
                // Of an expectation held at groups that erred, as its
                // errors record it: a row of each of its labels, its
                // members' or, of a pattern, the collection's keys where the
                // view has them, else its own, which its errors err.
                let shown = test.expectations.get(i);
                let grouped_error = erred_at.contains(&i);
                match (shown, grouped_error) {
                    (Some(shown), true) if !shown.members.is_empty() => {
                        for member in &shown.members {
                            let key = Some(member.key.clone());
                            labels.push((
                                member.label.clone(),
                                Some(expectation),
                                Owner::Of(i, key.clone()),
                                vec![(i, key)],
                                false,
                            ));
                        }
                    }
                    (Some(shown), true)
                        if shown.label.contains("{}")
                            && keys(i).is_some_and(|found| !found.is_empty()) =>
                    {
                        for key in keys(i).unwrap_or_default() {
                            let key = Some(key);
                            labels.push((
                                shown.label.replacen("{}", key.as_deref().unwrap_or(""), 1),
                                Some(expectation),
                                Owner::Of(i, key.clone()),
                                vec![(i, key)],
                                false,
                            ));
                        }
                    }
                    _ => labels.push((
                        expectation.label.clone(),
                        Some(expectation),
                        Owner::Of(i, None),
                        vec![(i, None)],
                        false,
                    )),
                }
            }
            for (label, owners) in &reported {
                if owners.len() != 1 {
                    labels.push((
                        label.clone(),
                        None,
                        found_of(label, owners),
                        owners.clone(),
                        true,
                    ));
                }
            }
            for (label, expectation, found, row_owners, reported_row) in &labels {
                let label: &str = label.as_str();
                let label = &label;
                // A group's measurements, of an expectation that reads a
                // reduction over conditions, told by their mark before any
                // joins a condition: each a place of its own (`groups`), of
                // the expectations that the row is of, by their records;
                // and of the report's row of the label alone, its
                // measurements at conditions and its summary, never another
                // row's of the same words.
                let (grouped, measurements): (Vec<&Measurement>, Vec<&Measurement>) = report
                    .measurements
                    .iter()
                    .filter(|m| same_test(&m.test, &test.name) && m.label == *label)
                    .filter(|m| {
                        if m.group.is_set() {
                            row_owners.iter().any(|(at, key)| {
                                usize::try_from(m.group.expectation).ok() == Some(*at)
                                    && key.as_ref().is_none_or(|key| *key == m.group.key)
                            })
                        } else {
                            *reported_row
                        }
                    })
                    .partition(|m| m.group.is_set());
                let summary = report
                    .expectations
                    .iter()
                    .filter(|_| *reported_row)
                    .find(|s| same_test(&s.test, &test.name) && s.label == *label);
                // A line of measurements and no summary: of different
                // quantities, each in its own unit, no worst, no rank.
                let mixed = summary.is_none() && !measurements.is_empty() && grouped.is_empty();
                // Of a line that the report holds nothing of, nor any error
                // of its test, as of a test that it left to the check after
                // layout or out, its expectation's own limit, where it is
                // one (`stated_limit`), and its unit; else none.
                let stated = if summary.is_none() && measurements.is_empty() && !erred {
                    match found {
                        Owner::Of(i, _) => test.expectations.get(*i).and_then(stated_limit),
                        Owner::Unowned(_) => None,
                    }
                } else {
                    None
                }
                .and_then(|(limit, from)| {
                    let unit = stated_unit(&limit, &from);
                    Some((Stated::of(&limit, &from, &unit)?, unit))
                });
                let unit = if mixed {
                    String::new()
                } else if let Some((_, unit)) = &stated {
                    unit.clone()
                } else if !grouped.is_empty() {
                    line_unit(&grouped)
                } else {
                    line_unit(&measurements)
                };
                // Of a line that converts its field to dB, the ratio that the
                // conversion names, whatever the field's unit; of a line that
                // judges a field, as it is or so converted, the unit that its
                // type states it in, which a figure in dB reads the ratio of.
                let field_unit = self
                    .judged_dimension(test, found, conditions, &expected, &outcomes)
                    .unwrap_or_default();
                let decibels = expectation_of(test, found)
                    .and_then(|e| crate::results_html::judged_decibels(&e));
                // Of a spread by ratio, the ratio that its members say, or
                // none, of which the page writes no percentage; of any other
                // line, its level's or its conversion's.
                let spread = expectation.and_then(|e| spread_ratio(spec_test, e, &grouped));
                // Of a geometric statistic of samples in dB or levels, the
                // ratio that its samples say, through derived values and
                // powers, as its line's unit, dB, doesn't.
                let geometric = expectation
                    .and_then(|e| geometric_argument(spec_test, e))
                    .and_then(|argument| samples_ratio(spec_test, &argument));
                let ratio = match (spread, geometric) {
                    (Some(said), _) => spread_margin(said),
                    (None, Some(said)) => spread_margin(Some(said)),
                    (None, None) => ratio_of(
                        &unit,
                        decibels
                            .or_else(|| expectation.and_then(|e| aliased_decibels(spec_test, e))),
                    ),
                };
                let mut cells: Vec<proto::Cell> = (0..conditions.len())
                    .map(|i| {
                        let idx = u32::try_from(i).unwrap_or(u32::MAX);
                        let error = if is_omitted(i) {
                            crate::fill::NOT_RUN_AFTER_LAYOUT.to_string()
                        } else {
                            errors
                                .get(&idx)
                                .or_else(|| refused.get(&idx))
                                .cloned()
                                .unwrap_or_else(|| crate::fill::NO_MEASUREMENT.to_string())
                        };
                        proto::Cell {
                            condition: idx,
                            error,
                            ..Default::default()
                        }
                    })
                    .collect();
                // The line's measurements by the condition that each is of,
                // in any order, from any shard; of one condition, each that
                // differs from the others once, as repeats of one condition
                // are equal in every field; equal as `same_record` has it,
                // so that members that differ in the sign of a zero stay two.
                let mut by_condition: Vec<Vec<&Measurement>> = vec![Vec::new(); conditions.len()];
                for measurement in &measurements {
                    match measurement.condition.as_option().and_then(at) {
                        Some(i) => {
                            let of = &mut by_condition[i as usize];
                            if !of.iter().any(|m| same_record(m, measurement)) {
                                of.push(measurement);
                            }
                        }
                        // A measurement of no condition of the test's: a page
                        // that left it out would be wrong, unseen.
                        None => unjoined.push(format!(
                            "test {}, line {label}: the report's measurement at {} is of none of the test's conditions",
                            test.name,
                            measurement
                                .condition
                                .as_option()
                                .and_then(recorded_identity)
                                .unwrap_or_else(|| "no condition".to_string())
                        )),
                    }
                }
                // Each condition's cell: of several evaluations, the one
                // that the report's own order ranks worst, and all of them
                // listed, that one first.
                let mut placed: Vec<(usize, &Measurement)> = Vec::new();
                for (i, of) in by_condition.iter().enumerate() {
                    let ranked = worst_first(of);
                    let Some(&first) = ranked.first() else {
                        continue;
                    };
                    let condition = u32::try_from(i).unwrap_or(u32::MAX);
                    let mut cell = if mixed {
                        own_cell(of[first], condition, ratio)
                    } else {
                        cell_of(of[first], condition, &unit, ratio)
                    };
                    // Of several, each; of a line of different quantities,
                    // its one too, with its own limit and verdict.
                    if of.len() > 1 || mixed {
                        cell.evaluations = ranked
                            .iter()
                            .map(|at| evaluation_text(of[*at], &unit))
                            .collect();
                    }
                    cells[i] = cell;
                    placed.push((i, of[first]));
                }
                // Each measured cell's place in the report's own order; of a
                // line of different quantities, none.
                let ordered: Vec<&Measurement> = placed.iter().map(|(_, m)| *m).collect();
                if !mixed {
                    for (rank, at) in worst_first(&ordered).into_iter().enumerate() {
                        cells[placed[at].0].rank = u32::try_from(rank + 1).unwrap_or(u32::MAX);
                    }
                }
                // The report's worst: the cell of its condition.
                // Of a condition alone: a group's worst, whose condition may
                // read as one of the test's, as of a collapsed passive
                // corner at the typical one's, is none of its cells.
                let worst = summary
                    .and_then(|s| s.worst.as_option())
                    .filter(|w| !w.group.is_set())
                    .and_then(|w| w.condition.as_option().and_then(at))
                    .map_or(-1, |i| i32::try_from(i).unwrap_or(-1));
                let limit = summary
                    .and_then(|s| s.worst.as_option())
                    .and_then(|w| w.limit.as_option().map(|l| limit_text(l, &w.unit, &unit)))
                    .or_else(|| stated.as_ref().map(|(stated, _)| stated.text.clone()))
                    .unwrap_or_default();
                let differences = difference_unit(&unit);
                let failing = measurements.iter().filter(|m| !m.passed).count();
                // Of a line of groups: each group's place, which no condition's
                // cell is; its worst, the report's; and what it reduces, in
                // words.
                // Of an expectation held at groups, every group that the
                // runner plans, a place of its own each, one that no
                // measurement is of with its test's error at its condition.
                // The expectations that the line is of, held at groups: each
                // that its records name (`Group.expectation`), and of the
                // spec each whose label, or member's, the line is, which a
                // line of no measurement has alone; a label is no
                // expectation's identity, as several may share one.
                let owners: BTreeSet<usize> = row_owners
                    .iter()
                    .map(|(at, _)| *at)
                    .filter(|at| {
                        grouped
                            .iter()
                            .any(|m| usize::try_from(m.group.expectation).ok() == Some(*at))
                            || planned
                                .as_ref()
                                .is_some_and(|p| p.grouped.iter().any(|case| case.index == *at))
                    })
                    .collect();
                let owned: Vec<(usize, Option<&spec_runner::report::GroupedCases>)> = owners
                    .iter()
                    .map(|&owner| {
                        (
                            owner,
                            planned
                                .as_ref()
                                .and_then(|p| p.grouped.iter().find(|case| case.index == owner)),
                        )
                    })
                    .collect();
                let (mut groups, worst_group, reduced) = if owned.is_empty() {
                    (Vec::new(), None, Vec::new())
                } else {
                    let placed = group_cells(
                        &grouped,
                        &unit,
                        ratio,
                        conditions,
                        &PlannedGroups {
                            owners: owned.clone(),
                            points: planned.as_ref().and_then(|p| p.points.as_ref()),
                            resolved: &resolved_conditions,
                            pdk: self.pdk,
                            errors: report
                                .errors
                                .iter()
                                .filter(|e| same_test(&e.test, &test.name))
                                .collect(),
                        },
                    );
                    // The report's worst's group, by its expectation and its
                    // conditions.
                    let worst_group = summary
                        .and_then(|s| s.worst.as_option())
                        .filter(|w| w.group.is_set())
                        .and_then(|w| {
                            placed.iter().position(|(owner, g)| {
                                i32::try_from(*owner).ok() == Some(w.group.expectation)
                                    && g.indices.iter().map(|i| *i as i32).eq(w
                                        .group
                                        .conditions
                                        .iter()
                                        .copied())
                            })
                        })
                        .map_or(-1, |i| i32::try_from(i).unwrap_or(-1));
                    // What each expectation reduces, in words, of its own
                    // groups' count, as a measured group's record says it;
                    // of several groupings, each.
                    let mut said: Vec<Vec<String>> = Vec::new();
                    for (owner, case) in &owned {
                        let count = placed.iter().filter(|(o, _)| o == owner).count();
                        let record = grouped
                            .iter()
                            .find(|m| usize::try_from(m.group.expectation).ok() == Some(*owner))
                            .map_or_else(
                                || measurement_rust_proto::ledare::Group {
                                    kept: case.map(|c| c.kept.clone()).unwrap_or_default(),
                                    ..Default::default()
                                },
                                |m| (*m.group).clone(),
                            );
                        let words = reading::words::describe_group(
                            &record,
                            i32::try_from(count).unwrap_or(i32::MAX),
                        );
                        if !said.contains(&words) {
                            said.push(words);
                        }
                    }
                    let reduced = match said.as_slice() {
                        [one] => one.clone(),
                        _ => std::iter::once("several groupings".to_string())
                            .chain(said.iter().map(|words| match words.as_slice() {
                                [head] => head.clone(),
                                [head, rest @ ..] => format!("{head}: {}", rest.join(", ")),
                                [] => String::new(),
                            }))
                            .collect(),
                    };
                    (
                        placed.into_iter().map(|(_, g)| g).collect::<Vec<_>>(),
                        Some(worst_group),
                        reduced,
                    )
                };
                // A label that the run refused for its measurements of two
                // kinds, as its error says by its label, its line alone.
                let refused = report
                    .errors
                    .iter()
                    .find(|e| {
                        *reported_row
                            && same_test(&e.test, &test.name)
                            && e.label == **label
                            && e.condition.is_unset()
                            && e.group_conditions.is_empty()
                    })
                    .map(|e| e.message.clone())
                    .unwrap_or_default();
                if !groups.is_empty() {
                    cells.clear();
                }
                // Of a spread by ratio whose members say no ratio, its
                // margin in dB alone: ranked as an amplitude's, as a margin
                // in dB that nothing names, and written with no percentage.
                if spread == Some(None) {
                    for cell in cells
                        .iter_mut()
                        .chain(groups.iter_mut().filter_map(|g| g.cell.as_option_mut()))
                    {
                        cell.from_decibels = false;
                    }
                }
                // Whether a measurement erred at a condition of it, or a
                // group of it erred, which its verdict says.
                let real = |cell: &proto::Cell| {
                    !cell.measured
                        && !cell.error.is_empty()
                        && cell.error != crate::fill::NO_MEASUREMENT
                        && cell.error != crate::fill::NOT_RUN_AFTER_LAYOUT
                };
                let erred_line = cells.iter().any(real)
                    || groups.iter().filter_map(|g| g.cell.as_option()).any(real);
                lines.push(proto::Line {
                    test: test.name.clone(),
                    label: (*label).to_string(),
                    limit,
                    passed: if mixed {
                        failing == 0
                    } else {
                        summary.is_some_and(|s| s.passed)
                    },
                    evaluations: if mixed {
                        i32::try_from(measurements.len()).unwrap_or(i32::MAX)
                    } else {
                        summary.map_or(0, |s| s.evaluations)
                    },
                    failures: if mixed {
                        i32::try_from(failing).unwrap_or(i32::MAX)
                    } else {
                        summary.map_or(0, |s| s.failures)
                    },
                    worst,
                    cells,
                    unit,
                    // Of a line of groups, its groups' measurements, which
                    // record their own.
                    by_margin: measurements
                        .iter()
                        .chain(&grouped)
                        .any(|m| m.no_relative_margin),
                    // Of a line that erred, at a condition or at a group, an
                    // evaluation that failed, as its verdict says, though no
                    // summary counts it.
                    checked: summary.is_some() || mixed || !refused.is_empty() || erred_line,
                    mixed: if mixed {
                        mixed_words(&measurements)
                    } else {
                        String::new()
                    },
                    difference_unit: differences,
                    expectation: match found {
                        Owner::Of(i, _) if *i < test.expectations.len() => {
                            expectation_key(test, *i)
                        }
                        _ => String::new(),
                    },
                    key: match found {
                        Owner::Of(_, key) => key.clone(),
                        Owner::Unowned(_) => None,
                    },
                    // Of a line of groups, of the expectations that its
                    // records name, none: it is of each of them exactly.
                    unowned: match found {
                        Owner::Unowned(_) if !owners.is_empty() => String::new(),
                        Owner::Unowned(why) => why.clone(),
                        Owner::Of(..) => String::new(),
                    },
                    stated_low: stated.as_ref().and_then(|(s, _)| s.low),
                    stated_high: stated.as_ref().and_then(|(s, _)| s.high),
                    groups,
                    worst_group,
                    reduced,
                    refused,
                    // The id of the expectations that it is of, which
                    // `assign_rows` begins and keeps of a label that several
                    // rows have: each's position and of `each(...)` its key,
                    // its length first, so that two sets read apart, of no
                    // `:`, which a selector's prefix ends at.
                    row: match row_owners.as_slice() {
                        [] => "?".to_owned(),
                        owners => owners
                            .iter()
                            .map(|(at, key)| match key {
                                Some(key) => format!("{at}.{}.{key}", key.len()),
                                None => at.to_string(),
                            })
                            .collect::<Vec<_>>()
                            .join(","),
                    },
                    field_unit,
                    ..Default::default()
                });
                let found = expectation.and_then(|e| {
                    let line_last = lines.last()?;
                    self.samples(
                        test,
                        spec_test,
                        e,
                        label,
                        line_last.key.as_deref(),
                        &line_last.cells,
                        &resolved_conditions,
                        block,
                        &expected,
                        &outcomes,
                        derived_evaluation.as_ref(),
                        is_extracted,
                        active_runner_indices.as_ref(),
                    )
                });
                if let Some(found) = found {
                    // Each sample's figure in the line's unit where the
                    // conversion is a positive linear scaling (never through a
                    // logarithm, which would falsify the mean and make sigma
                    // infinite).
                    let shown = lines
                        .last()
                        .map(|line: &proto::Line| line.unit.clone())
                        .unwrap_or_default();
                    samples.extend(found.into_iter().map(|mut found| {
                        if linear_scale(&found.unit, &shown) {
                            let to = |v: f64| converted(v, &found.unit, &shown);
                            found.values = found.values.iter().map(|v| to(*v)).collect();
                            for member in &mut found.members {
                                member.values = member.values.iter().map(|v| to(*v)).collect();
                            }
                            found.mean = to(found.mean);
                            found.sigma = to(found.sigma);
                            found.unit = shown.clone();
                        }
                        found
                    }));
                }
            }
            for i in 0..conditions.len() {
                if is_omitted(i) {
                    continue;
                }
                let runner = runner_index(conditions, i);
                for measure in test.measures.iter().filter(|m| m.population.is_empty()) {
                    let id = format!("{}/{runner}/{}/0", test.name, measure.name);
                    returned.push(self.returned(
                        &test.name,
                        u32::try_from(i).unwrap_or(u32::MAX),
                        &measure.name,
                        &expected,
                        &id,
                        outcomes.get(id.as_str()).copied(),
                    ));
                }
            }
        }
        let errors = report
            .errors
            .iter()
            .map(|error| proto::Problem {
                test: error.test.clone(),
                condition: error
                    .condition
                    .as_option()
                    .and_then(|c| reading::words::describe_condition(c).ok())
                    .unwrap_or_default(),
                message: error.message.clone(),
                label: error.label.clone(),
                ..Default::default()
            })
            .collect();
        let mut notes = Vec::new();
        if let Ok(Some(cap)) = reading::words::describe_supply_cap(report) {
            notes.push(cap);
        }
        notes.extend(reading::words::describe_chosen(
            report,
            &HashMap::new(),
            &HashSet::new(),
        ));
        notes.extend(reading::words::describe_stressed(
            report,
            &HashMap::new(),
            &HashSet::new(),
            true,
        ));
        notes.extend(report.resting.iter().cloned());
        notes.extend(reading::words::describe_left_to_layout(report));
        notes.extend(reading::words::describe_postlayout_subsets(report));
        if !unjoined.is_empty() {
            return Err(unjoined);
        }
        let mut call_figures = figures(&check.figures)?;
        // Keep a figure only where its call has a matching, successfully
        // decoded extraction, so missing or refused extractions never display
        // figures even when `--figures` and `--calls` are supplied
        // independently.
        call_figures.retain(|figure| {
            let id = format!("{}/{}/{}/0", figure.test, figure.condition, figure.measure);
            matches!(
                outcomes.get(id.as_str()).copied(),
                Some(outcome) if self.decoded(&expected, &id, Some(outcome)).is_ok()
            )
        });
        let child_forms = crate::child_forms::from_report(&report.child_forms);
        let child_forms_unwired = if child_forms.is_empty() {
            String::new()
        } else {
            crate::child_forms::unwired_note(&report.resting, &report.module, &view.block)
        };
        Ok(proto::Results {
            netlist: netlist.to_string(),
            module: report.module.clone(),
            lines,
            errors,
            notes,
            returned,
            samples,
            figures: on_page(call_figures, view),
            left_to_layout: report
                .left_to_layout
                .iter()
                .map(|left| left.test.clone())
                .collect(),
            child_forms,
            child_forms_unwired,
            ..Default::default()
        })
    }

    /// What the call `outcome` returned, field by field.
    fn returned(
        &self,
        test: &str,
        condition: u32,
        measure: &str,
        expected: &ExpectedResults,
        id: &str,
        outcome: Option<&Option<Outcome>>,
    ) -> proto::Returned {
        let mut found = proto::Returned {
            test: test.to_string(),
            condition,
            measure: measure.to_string(),
            ..Default::default()
        };
        match self.decoded(expected, id, outcome) {
            Ok(message) => {
                let mut fields = Vec::new();
                flatten(&self.loaded.pool, &message, measure, &mut fields);
                fields.truncate(MOST_FIELDS);
                found.fields = fields;
            }
            Err(why) => found.error = why,
        }
        found
    }

    /// The dimension of the field path that the line of `test` that `found` is
    /// of judges directly, `measure.path`, a constant indexed or keyed member
    /// (`measure.f[0]`, `measure.outputs["outa"].settling[1]`),
    /// `each(measure.path)` or `worst(measure.path)` (crossing at most one
    /// unindexed collection, with any slice stripped and optional constant
    /// indices `[n]` on repeated fields after it), or of one of them that it
    /// converts to dB, `amplitude_db(measure.path)`, as its type's result
    /// declares it, of the result that one of the test's calls gave; none of
    /// another expectation.
    fn judged_dimension(
        &self,
        test: &proto::Test,
        found: &Owner,
        conditions: &[proto::Condition],
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
    ) -> Option<String> {
        let expectation = expectation_of(test, found)?;
        let judged = crate::results_html::judged_field(&expectation)?;
        let (measure, field) = judged.pair();
        let declared = expected.get(&test.name, measure)?;
        let type_name = (0..conditions.len()).find_map(|i| {
            let runner = runner_index(conditions, i);
            let id = format!("{}/{runner}/{measure}/0", test.name);
            let outcome = outcomes.get(id.as_str()).copied()?;
            self.decoded(expected, &id, Some(outcome))
                .ok()
                .map(|_| declared.result.as_str())
        })?;
        let mut current = self.loaded.pool.message_by_name(type_name)?;
        let mut segments = field.split('.').peekable();
        let mut seen_collection = false;
        while let Some(segment) = segments.next() {
            let (name, indexed) = match segment.split_once('[') {
                Some((name, rest)) => {
                    let raw = rest.strip_suffix(']')?;
                    if raw.is_empty()
                        || !raw.bytes().all(|b| b.is_ascii_digit())
                        || (raw.len() > 1 && raw.starts_with('0'))
                    {
                        return None;
                    }
                    (name, true)
                }
                None => (segment, false),
            };
            let descriptor = current.field_by_name(name)?;
            let last = segments.peek().is_none();
            match spec_format::field_type(&self.loaded.pool, descriptor) {
                spec_format::FieldType::Quantity(dimension) if last && !indexed => {
                    return dimension;
                }
                spec_format::FieldType::QuantityList(dimension)
                    if last && (indexed == seen_collection) =>
                {
                    return dimension;
                }
                spec_format::FieldType::QuantityMap(dimension)
                    if last && !indexed && !seen_collection =>
                {
                    return dimension;
                }
                spec_format::FieldType::Message(name) if !last && !indexed => {
                    current = self.loaded.pool.message_by_name(&name)?;
                }
                spec_format::FieldType::MessageList(name)
                    if !last
                        && if spec_format::named_elements(&self.loaded.pool, descriptor).is_some() {
                            !indexed && !seen_collection
                        } else {
                            indexed == seen_collection
                        } =>
                {
                    seen_collection = true;
                    current = self.loaded.pool.message_by_name(&name)?;
                }
                spec_format::FieldType::MessageMap(name)
                    if !last && !indexed && !seen_collection =>
                {
                    seen_collection = true;
                    current = self.loaded.pool.message_by_name(&name)?;
                }
                _ => return None,
            }
        }
        None
    }

    fn decoded(
        &self,
        expected: &ExpectedResults,
        id: &str,
        outcome: Option<&Option<Outcome>>,
    ) -> Result<DynamicMessage, String> {
        match outcome {
            Some(outcome) => decode_result(&self.loaded.pool, expected, id, outcome.as_ref())
                .map_err(|why| first_line(&why)),
            None => Err("the pool extracted no result of it".to_string()),
        }
    }

    /// The keys of the collection that `expectation` reads across, as the
    /// runner's evaluation reads them (evaluation.rs, `crossing_figures`),
    /// every kind that it reads: its value with the spec's formulas in
    /// place; of a measure's result, its collection as the pool's results
    /// of the test's calls have it (`scope::crossing`), every call's in the
    /// order of their ids; of the layout's coupling, `layout().coupling[...]`,
    /// the aggressors into the net that `block`, the pool's block under
    /// test, carries (`Scope::layout_crossing`). None where it reads across
    /// none that they have.
    #[allow(clippy::too_many_arguments)]
    fn collection_keys(
        &self,
        test: &proto::Test,
        spec_test: &Test,
        expectation: &Expectation,
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
        block: &spec_fixtures::BlockUnderTest,
        is_extracted: bool,
        active_runner_indices: Option<&HashSet<u32>>,
    ) -> Option<Vec<String>> {
        let mut converted = spec_format::tree(expectation.value.as_option()?, true).ok()?;
        let formulas =
            spec_format::Values::new(&self.loaded.spec_formulas, self.file(crate::fill::Of::Spec));
        formulas.in_place(&mut converted.tree);
        for read in &mut converted.statistics {
            formulas.in_place(&mut read.argument);
        }
        let mut keys: Vec<String> = Vec::new();
        let mut crossed = false;
        let mut add = |found: spec_fixtures::scope::Crossing| {
            crossed = true;
            for (key, _) in found.keys {
                if !keys.contains(&key) {
                    keys.push(key);
                }
            }
        };
        for (path, _) in converted.names() {
            let Some((root, rest)) = path.split_first() else {
                continue;
            };
            if root == spec_format::LAYOUT {
                let condition = spec_fixtures::conditions::Condition::default();
                let none = BTreeMap::new();
                let scope = spec_fixtures::scope::Scope {
                    messages: &self.loaded.messages,
                    condition: &condition,
                    vdd: condition.vdd(self.pdk).unwrap_or(0.0),
                    local: &none,
                    formulas: &formulas,
                    block: Some(block),
                };
                if let Ok(Some(found)) = scope.layout_crossing(rest) {
                    add(found);
                }
                continue;
            }
            if !test.measures.iter().any(|m| &m.name == root) {
                continue;
            }
            // Each case's, its condition's calls of the measure, a
            // population's every sample's in the runner's order, read as the
            // runner reads them (evaluation.rs, `crossing_figures`): a call
            // whose result is missing or errored, or that doesn't decode,
            // refuses the case; one whose path reads no collection ends the
            // reading, what came before it kept; keys that differ from the
            // first's refuse the case. A refused case gives no keys.
            let Some(measure) = test.measures.iter().find(|m| &m.name == root) else {
                continue;
            };
            let spec_measure = spec_test.measures.iter().find(|m| &m.name == root);
            let conditions = test
                .conditions
                .as_option()
                .map(|c| c.conditions.as_slice())
                .unwrap_or_default();
            for condition in conditions {
                for &index in &condition.indices {
                    if let Some(active) = active_runner_indices
                        && !active.contains(&index)
                    {
                        continue;
                    }
                    let count = match measure.population.as_str() {
                        "monte_carlo" => spec_measure
                            .and_then(|m| {
                                spec_runner::plan::effective_samples(
                                    spec_test,
                                    m,
                                    is_extracted,
                                    &self.pdk.name,
                                )
                            })
                            .unwrap_or(measure.samples)
                            as usize,
                        "gradients" => match self.condition_of(test, index as usize) {
                            Ok(found) => spec_fixtures::conditions::gradients(&found).len(),
                            Err(_) => continue,
                        },
                        _ => 1,
                    };
                    let mut found: Option<spec_fixtures::scope::Crossing> = None;
                    let mut refused = false;
                    for sample in 0..count {
                        let id = format!("{}/{index}/{root}/{sample}", test.name);
                        let read = self
                            .decoded(expected, &id, outcomes.get(id.as_str()).copied())
                            .and_then(|message| crossing(&self.loaded.pool, &message, root, rest));
                        match (&found, read) {
                            (_, Err(_)) => {
                                refused = true;
                                break;
                            }
                            (_, Ok(None)) => break,
                            (None, Ok(Some(of))) => found = Some(of),
                            (Some(first), Ok(Some(of))) if first.keys != of.keys => {
                                refused = true;
                                break;
                            }
                            (Some(_), Ok(Some(_))) => {}
                        }
                    }
                    if !refused && let Some(found) = found {
                        add(found);
                    }
                }
            }
        }
        crossed.then_some(keys)
    }

    /// The samples' figures of a statistic's line, at each of its test's
    /// conditions: the statistic's argument read of each Monte Carlo
    /// sample's result, as the runner reads it there, with the spec's formulas
    /// resolved; of `each(...)` at its own member's key, and of `worst(...)` at
    /// the judged member's key at that condition (`Cell.every_key`), or empty
    /// where the report gives none. Where a cell merges several runner
    /// conditions (`Condition.indices` holds more than one), leaves samples
    /// empty with a plain note.
    #[allow(clippy::too_many_arguments)]
    fn samples(
        &self,
        test: &proto::Test,
        spec_test: &Test,
        expectation: &Expectation,
        label: &str,
        line_key: Option<&str>,
        cells: &[proto::Cell],
        resolved_conditions: &[spec_fixtures::conditions::Condition],
        block: &spec_fixtures::BlockUnderTest,
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
        evaluation: Option<&Evaluation<'_>>,
        is_extracted: bool,
        active_runner_indices: Option<&HashSet<u32>>,
    ) -> Option<Vec<proto::Samples>> {
        let mut value = expectation.value.as_option()?;
        let mut converted = spec_format::tree(value, true).ok()?;
        // Unwrap a chain of bare derived aliases so `statistic_text` names the
        // underlying statistic expression (e.g. `spread := 3 * sigma(...)`,
        // `alias := spread`).
        let mut seen_derived: BTreeSet<usize> = BTreeSet::new();
        while converted.statistics.is_empty() {
            let quantity::evaluator::Node::Name(path) = &converted.tree.node else {
                break;
            };
            let [root] = path.as_slice() else {
                break;
            };
            if spec_test.measures.iter().any(|m| m.name == *root) {
                break;
            }
            let Some(idx) = spec_test.derived.iter().position(|d| d.name == *root) else {
                break;
            };
            let entry = &spec_test.derived[idx];
            if !seen_derived.insert(idx)
                || entry.sum
                || entry.greatest
                || entry.least
                || entry.peak_to_peak
                || entry.greatest_to_least_ratio
            {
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
        // Splice derived entries carrying a Monte Carlo statistic into
        // compound expressions (e.g. `spread := sigma(offsets.offset)` read as
        // `3 * spread`, or `mu := mean(offsets.offset)` read as
        // `abs(mu + gradient_offset)`).
        inline_derived_statistics(spec_test, &mut converted);
        let visible_formula = |name: &str| {
            !spec_test.measures.iter().any(|m| m.name == name)
                && !spec_test.derived.iter().any(|d| d.name == name)
        };
        self.loaded
            .spec_formulas
            .in_place(&mut converted.tree, &visible_formula);
        for read in &mut converted.statistics {
            self.loaded
                .spec_formulas
                .in_place(&mut read.argument, &visible_formula);
        }
        let statistic = converted
            .statistics
            .iter()
            .find(|read| read.statistic.population == spec_format::Population::MonteCarlo)?;
        let static_axis = sample_axis(&converted);
        let population = spec_test.measures.iter().find(|m| {
            matches!(m.population, Some(measure::Population::MonteCarlo(_)))
                && spec_format::names(&statistic.argument)
                    .iter()
                    .any(|(path, _)| path.first() == Some(&m.name))
        })?;
        let Some(measure::Population::MonteCarlo(mc)) = &population.population else {
            return None;
        };
        let effective_mc_samples = spec_runner::plan::effective_samples(
            spec_test,
            population,
            is_extracted,
            &self.pdk.name,
        )
        .unwrap_or(mc.samples);
        let conditions = test.conditions.as_option()?;
        let statistic_text = crate::fill::written(value);
        // A geometric statistic's samples, of their logarithms: drawn by
        // their geometric moments, in dB or levels in their first's unit.
        let geometric = bounds::geometric(statistic.statistic.name);
        let none = BTreeMap::new();
        let mut found = Vec::new();
        for (i, cond) in conditions.conditions.iter().enumerate() {
            let cond_id = u32::try_from(i).unwrap_or(u32::MAX);
            let empty = |error: String, note: String| proto::Samples {
                test: test.name.clone(),
                label: label.to_string(),
                condition: cond_id,
                statistic: statistic_text.clone(),
                error,
                note,
                axis: static_axis.to_string(),
                geometric,
                ..Default::default()
            };
            if let Some(active) = active_runner_indices {
                let ran = if cond.indices.is_empty() {
                    active.contains(&runner_index(&conditions.conditions, i))
                } else {
                    cond.indices.iter().any(|idx| active.contains(idx))
                };
                if !ran {
                    found.push(empty(String::new(), "Not run after layout.".to_string()));
                    continue;
                }
            }
            if cond.indices.len() > 1 {
                found.push(empty(String::new(), MERGED_SAMPLES_NOTE.to_string()));
                continue;
            }
            let runner = runner_index(&conditions.conditions, i) as usize;
            let has_every_members =
                expectation.every && cells.get(i).is_some_and(|c| !c.every_members.is_empty());
            // A member's line of `each(...)` reads the element that its label
            // names; a line of `worst(...)` reads the judged member's key at
            // this condition, carrying through any extraction error first and
            // leaving samples empty where the report simply gives no key (still
            // reading any report members below so one member's failure never
            // throws away the rest).
            let mut no_key_error: Option<String> = None;
            let member = if expectation.label.contains("{}") {
                Some(SampleMember::Each(expectation.label.as_str(), label))
            } else if expectation.every {
                match cells.get(i).and_then(|c| c.every_key.as_deref()) {
                    Some(key) => Some(SampleMember::Every { key, judged: true }),
                    None => {
                        // As the runner refuses the condition: the first
                        // call of the test's measures, in their order, whose
                        // extraction failed or is missing (evaluation.rs,
                        // `Evaluation::test`). A population of gradients has
                        // as many calls as its condition has cases, which the
                        // view doesn't count: of it, the calls that the pool
                        // holds.
                        let error = spec_test.measures.iter().find_map(|measure| {
                            let prefix = format!("{}/{runner}/{}/", test.name, measure.name);
                            let calls: Vec<usize> = match &measure.population {
                                Some(measure::Population::MonteCarlo(of)) => {
                                    let count = spec_runner::plan::effective_samples(
                                        spec_test,
                                        measure,
                                        is_extracted,
                                        &self.pdk.name,
                                    )
                                    .unwrap_or(of.samples);
                                    (0..count as usize).collect()
                                }
                                None => vec![0],
                                Some(measure::Population::Gradients(_)) => {
                                    let mut held: Vec<usize> = outcomes
                                        .keys()
                                        .filter_map(|id| {
                                            id.strip_prefix(prefix.as_str())?.parse().ok()
                                        })
                                        .collect();
                                    held.sort_unstable();
                                    held
                                }
                            };
                            calls.into_iter().find_map(|sample| {
                                let id = format!("{prefix}{sample}");
                                let why = self
                                    .decoded(expected, &id, outcomes.get(id.as_str()).copied())
                                    .err()?;
                                Some(if measure.name == population.name {
                                    format!("sample {sample}: {why}")
                                } else {
                                    format!("{}: {why}", measure.name)
                                })
                            })
                        });
                        if !has_every_members {
                            found.push(empty(error.unwrap_or_default(), String::new()));
                            continue;
                        }
                        no_key_error = error;
                        None
                    }
                }
            } else {
                None
            };
            let Some(condition) = resolved_conditions.get(runner) else {
                found.push(empty(
                    String::new(),
                    "The view cannot resolve this condition, so no histogram is shown.".to_string(),
                ));
                continue;
            };
            let Ok(vdd) = condition.vdd(self.pdk) else {
                found.push(empty(
                    String::new(),
                    "The view cannot resolve this condition, so no histogram is shown.".to_string(),
                ));
                continue;
            };
            // Fresh `Values` per condition so cached formula evaluations never
            // leak from one condition to another.
            let spec_formulas =
                spec_format::Values::new(&self.loaded.spec_formulas, self.file(Of::Spec));
            let scope = Scope {
                messages: &self.loaded.messages,
                condition,
                vdd,
                local: &none,
                formulas: &spec_formulas,
                block: Some(block),
            };
            let key_hint = match member {
                Some(SampleMember::Every { key, .. }) => Some(key),
                Some(SampleMember::Each(..)) => line_key,
                None => None,
            };
            // Decode each sample message lazily once per condition so reading
            // every member of `worst(...)` does not re-decode the pool's results.
            let mut decoded_samples: Vec<Option<Result<DynamicMessage, String>>> =
                vec![None; effective_mc_samples as usize];
            // Cache evaluated non-estimate derived values lazily once per
            // condition across all samples and `sample_axis_at`, delegating
            // evaluation to the runner's `Evaluation::derived`.
            let mut derived_cache = DerivedCache::new(spec_test.derived.len());
            let mut read_raw = |target: Option<SampleMember<'_>>,
                                hint: Option<&str>|
             -> Result<Vec<Value>, SampleError> {
                let mut raw = Vec::with_capacity(effective_mc_samples as usize);
                let mut resolved_key = hint.map(str::to_string);
                for sample in 0..effective_mc_samples {
                    let slot = &mut decoded_samples[sample as usize];
                    if slot.is_none() {
                        let id = format!("{}/{runner}/{}/{sample}", test.name, population.name);
                        *slot =
                            Some(self.decoded(expected, &id, outcomes.get(id.as_str()).copied()));
                    }
                    let message = match slot.as_ref().expect("sample slot filled") {
                        Ok(message) => message,
                        Err(why) => {
                            return Err(SampleError::Extraction(format!("sample {sample}: {why}")));
                        }
                    };
                    let (val, key) = self.sample_figure(
                        &statistic.argument,
                        &population.name,
                        message,
                        &scope,
                        runner,
                        spec_test,
                        target,
                        resolved_key.as_deref(),
                        expected,
                        outcomes,
                        evaluation,
                        &mut derived_cache,
                    )?;
                    if resolved_key.is_none() {
                        resolved_key = key;
                    }
                    raw.push(val);
                }
                Ok(raw)
            };
            let judged_raw: Option<Result<Vec<Value>, SampleError>> =
                if expectation.every && member.is_none() {
                    None
                } else {
                    Some(read_raw(member, key_hint))
                };
            // When there are no report members to keep independent of the
            // judged member, stop immediately on any judged-member failure.
            if !has_every_members {
                match &judged_raw {
                    Some(Err(SampleError::Extraction(e))) => {
                        found.push(empty(e.clone(), String::new()));
                        continue;
                    }
                    Some(Err(SampleError::View(n))) => {
                        found.push(empty(String::new(), n.clone()));
                        continue;
                    }
                    _ => {}
                }
            }
            // Read every member's raw values before choosing the condition's
            // single normative unit so all readable members of a condition
            // agree on one unit (never picked from the first sample or first
            // member), and a failure reading the judged member never discards
            // the readable samples of the other members.
            enum MemberRaw {
                Judged(String),
                Other {
                    key: String,
                    values: Result<Vec<Value>, SampleError>,
                },
            }
            let mut raw_members: Vec<MemberRaw> = Vec::new();
            if has_every_members && let Some(cell) = cells.get(i) {
                let judged = cell.every_key.as_deref();
                for every_member in &cell.every_members {
                    if judged == Some(every_member.key.as_str()) {
                        raw_members.push(MemberRaw::Judged(every_member.key.clone()));
                        continue;
                    }
                    let res = read_raw(
                        Some(SampleMember::Every {
                            key: &every_member.key,
                            judged: false,
                        }),
                        Some(&every_member.key),
                    );
                    raw_members.push(MemberRaw::Other {
                        key: every_member.key.clone(),
                        values: res,
                    });
                }
            }
            // Take the samples' unit from the condition's whole population by
            // the runner's normative-unit rule (`expectations::statistics::normative`),
            // keeping a shared linear unit unchanged when every sample already
            // carries it. If a non-judged member carries an incompatible
            // dimension, fall back to the judged member's population (or the
            // first readable member when the judged member failed) so only the
            // incompatible member fails conversion.
            let judged_units: Vec<&str> = match &judged_raw {
                Some(Ok(raw)) => raw.iter().map(|v| v.unit.as_str()).collect(),
                _ => Vec::new(),
            };
            let mut all_units: Vec<&str> = judged_units.clone();
            for entry in &raw_members {
                if let MemberRaw::Other {
                    values: Ok(vals), ..
                } = entry
                {
                    all_units.extend(vals.iter().map(|v| v.unit.as_str()));
                }
            }
            let choose_unit = |units: &[&str]| -> Option<String> {
                if units.is_empty() {
                    return None;
                }
                // Samples in dB or levels of a geometric statistic, which
                // has no normative unit of them, in the first's, as the
                // statistic takes them (`statistics::geometric_mean`).
                if geometric && quantity::kind(units[0]) == Ok("level") {
                    return units
                        .iter()
                        .all(|unit| bounds::converts_within_kind(unit, units[0]) == Ok(true))
                        .then(|| units[0].to_string());
                }
                let normative =
                    expectations::statistics::normative(units, statistic.statistic.name).ok()?;
                Some(match units.first().copied() {
                    Some(first)
                        if units.iter().all(|u| *u == first)
                            && (first == normative || linear_scale(first, &normative)) =>
                    {
                        first.to_string()
                    }
                    _ => normative,
                })
            };
            let resolved_unit: Option<String> = choose_unit(&all_units)
                .or_else(|| choose_unit(&judged_units))
                .or_else(|| {
                    raw_members.iter().find_map(|entry| {
                        if let MemberRaw::Other {
                            values: Ok(vals), ..
                        } = entry
                        {
                            let member_units: Vec<&str> =
                                vals.iter().map(|v| v.unit.as_str()).collect();
                            choose_unit(&member_units)
                        } else {
                            None
                        }
                    })
                });
            if resolved_unit.is_none() && !has_every_members {
                found.push(empty(
                    String::new(),
                    "The samples do not establish one linear unit, so no histogram is shown."
                        .to_string(),
                ));
                continue;
            }
            let convert_raw = |vals: &[Value], unit: &str| -> Result<Vec<f64>, SampleError> {
                let mut out = Vec::with_capacity(vals.len());
                for val in vals {
                    let num_value = if val.unit == unit {
                        val.value
                    } else {
                        quantity::convert(val.value, &val.unit, unit).map_err(|_| {
                            SampleError::View(
                                "The samples do not convert to one unit, so no histogram is shown."
                                    .to_string(),
                            )
                        })?
                    };
                    if !num_value.is_finite() {
                        return Err(SampleError::View(
                            "A sample is not finite in the samples' unit, so no histogram is shown."
                                .to_string(),
                        ));
                    }
                    out.push(num_value);
                }
                Ok(out)
            };
            let logarithmic = resolved_unit
                .as_deref()
                .is_some_and(|unit| quantity::kind(unit) == Ok("level"));
            let moments = |values: &[f64]| {
                if geometric {
                    geometric_moments(values, logarithmic)
                } else {
                    mean_sigma(values)
                }
            };
            let unmoved = if geometric && !logarithmic {
                "A sample is not positive, or the samples' logarithms' mean or standard deviation is not finite, so no histogram is shown."
            } else {
                "The samples' mean or standard deviation is not finite, so no histogram is shown."
            };
            let (values, mean, sigma, judged_error, judged_note) = match &judged_raw {
                Some(Ok(raw)) => match resolved_unit.as_deref() {
                    Some(unit) => match convert_raw(raw, unit) {
                        Ok(values) => match moments(&values) {
                            Some((mean, sigma)) => {
                                (values, mean, sigma, String::new(), String::new())
                            }
                            None => (Vec::new(), 0.0, 0.0, String::new(), unmoved.to_string()),
                        },
                        Err(SampleError::Extraction(e)) => (Vec::new(), 0.0, 0.0, e, String::new()),
                        Err(SampleError::View(n)) => (Vec::new(), 0.0, 0.0, String::new(), n),
                    },
                    None => (
                        Vec::new(),
                        0.0,
                        0.0,
                        String::new(),
                        "The samples do not establish one linear unit, so no histogram is shown."
                            .to_string(),
                    ),
                },
                Some(Err(SampleError::Extraction(e))) => {
                    (Vec::new(), 0.0, 0.0, e.clone(), String::new())
                }
                Some(Err(SampleError::View(n))) => (Vec::new(), 0.0, 0.0, String::new(), n.clone()),
                None => (
                    Vec::new(),
                    0.0,
                    0.0,
                    no_key_error.unwrap_or_default(),
                    String::new(),
                ),
            };
            let mut members = Vec::with_capacity(raw_members.len());
            for entry in raw_members {
                match entry {
                    MemberRaw::Judged(key) => members.push(proto::MemberSamples {
                        key,
                        values: values.clone(),
                        note: judged_note.clone(),
                        error: judged_error.clone(),
                        ..Default::default()
                    }),
                    MemberRaw::Other {
                        key,
                        values: Ok(vals),
                    } => match resolved_unit.as_deref() {
                        Some(unit) => match convert_raw(&vals, unit) {
                            Ok(member_values) if moments(&member_values).is_some() => {
                                members.push(proto::MemberSamples {
                                    key,
                                    values: member_values,
                                    ..Default::default()
                                });
                            }
                            Ok(_) => members.push(proto::MemberSamples {
                                key,
                                note: unmoved.to_string(),
                                ..Default::default()
                            }),
                            Err(SampleError::View(note)) => members.push(proto::MemberSamples {
                                key,
                                note,
                                ..Default::default()
                            }),
                            Err(SampleError::Extraction(error)) => {
                                members.push(proto::MemberSamples {
                                    key,
                                    error,
                                    ..Default::default()
                                })
                            }
                        },
                        None => members.push(proto::MemberSamples {
                            key,
                            note: "The samples do not establish one linear unit, so no histogram is shown."
                                .to_string(),
                            ..Default::default()
                        }),
                    },
                    MemberRaw::Other {
                        key,
                        values: Err(SampleError::View(note)),
                    } => members.push(proto::MemberSamples {
                        key,
                        note,
                        ..Default::default()
                    }),
                    MemberRaw::Other {
                        key,
                        values: Err(SampleError::Extraction(error)),
                    } => members.push(proto::MemberSamples {
                        key,
                        error,
                        ..Default::default()
                    }),
                }
            }
            let axis = self.sample_axis_at(
                &converted,
                &scope,
                runner,
                spec_test,
                expected,
                outcomes,
                evaluation,
                &mut derived_cache,
            );
            found.push(proto::Samples {
                test: test.name.clone(),
                label: label.to_string(),
                condition: cond_id,
                statistic: statistic_text.clone(),
                values,
                mean,
                sigma,
                unit: resolved_unit.unwrap_or_default(),
                error: judged_error,
                note: judged_note,
                axis: axis.to_string(),
                members,
                geometric,
                ..Default::default()
            });
        }
        Some(found)
    }

    /// Which of the report's figures stand on the samples' axis at `scope`:
    /// `sample_axis` (with literal formulas already in place), plus
    /// `k * sigma(x)` and `geometric_sigma(x) ** k` where `k` is a
    /// non-literal formula or expression that evaluates to a positive finite
    /// number at `scope`.
    #[allow(clippy::too_many_arguments)]
    fn sample_axis_at(
        &self,
        converted: &spec_format::Converted,
        scope: &Scope<'_>,
        runner: usize,
        spec_test: &Test,
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
        evaluation: Option<&Evaluation<'_>>,
        derived_cache: &mut DerivedCache,
    ) -> &'static str {
        let static_axis = sample_axis(converted);
        if !static_axis.is_empty() {
            return static_axis;
        }
        use quantity::evaluator::{Binary, Expr, Node};
        let [read] = converted.statistics.as_slice() else {
            return "";
        };
        let is_it = |e: &Expr<quantity_from_python::Location>| matches!(&e.node, Node::Name(path) if path.len() == 1 && path[0] == read.marker);
        let (factors, axis) = match (read.statistic.name, &converted.tree.node) {
            ("sigma", Node::Binary(Binary::Multiply, a, b)) if is_it(b) => {
                (vec![a.as_ref()], "spread")
            }
            ("sigma", Node::Binary(Binary::Multiply, a, b)) if is_it(a) => {
                (vec![b.as_ref()], "spread")
            }
            (bounds::GEOMETRIC_SIGMA, _) => (powers(&converted.tree, &is_it), "geometric_spread"),
            _ => return "",
        };
        if factors.is_empty() {
            return "";
        }
        for factor in factors {
            match self.eval_number_at(
                factor,
                scope,
                runner,
                spec_test,
                expected,
                outcomes,
                evaluation,
                derived_cache,
            ) {
                Ok(k) if k > 0.0 && k.is_finite() => {}
                _ => return "",
            }
        }
        axis
    }

    /// Evaluates `expr`, a multiplier outside a statistic, as a pure number
    /// (`Operand::Number`) at `scope`, resolving spec formulas, derived values
    /// and non-population measures.
    #[allow(clippy::too_many_arguments)]
    fn eval_number_at(
        &self,
        expr: &quantity::evaluator::Expr<quantity_from_python::Location>,
        scope: &Scope<'_>,
        runner: usize,
        spec_test: &Test,
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
        evaluation: Option<&Evaluation<'_>>,
        derived_cache: &mut DerivedCache,
    ) -> Result<f64, String> {
        let mut values: BTreeMap<Vec<String>, Value> = BTreeMap::new();
        let mut numbers: BTreeSet<Vec<String>> = BTreeSet::new();
        for (path, _) in spec_format::names(expr) {
            let (value, is_number) = match path.split_first() {
                Some((root, rest))
                    if spec_test
                        .measures
                        .iter()
                        .any(|m| &m.name == root && m.population.is_none()) =>
                {
                    let id = format!("{}/{runner}/{root}/0", spec_test.name);
                    let message =
                        self.decoded(expected, &id, outcomes.get(id.as_str()).copied())?;
                    read(&self.loaded.pool, &message, root, rest)?
                }
                Some((root, _)) if spec_test.measures.iter().any(|m| &m.name == root) => {
                    return Err("reads a population measure".to_string());
                }
                Some((root, [])) if spec_test.derived.iter().any(|d| &d.name == root) => {
                    let idx = spec_test
                        .derived
                        .iter()
                        .position(|d| &d.name == root)
                        .expect("checked above");
                    let eval = evaluation.ok_or_else(|| "no runner evaluation".to_string())?;
                    match eval.derived(
                        spec_test,
                        runner,
                        scope.condition,
                        scope.vdd,
                        idx,
                        derived_cache,
                    )? {
                        Figure::Number(n) => (Value::new(n, "1"), true),
                        Figure::Quantity(v) => (v, false),
                        Figure::Estimate(_) => {
                            return Err("reads a Monte Carlo estimate".to_string());
                        }
                    }
                }
                _ => scope.named(path)?,
            };
            if is_number {
                numbers.insert(path.to_vec());
            }
            values.insert(path.to_vec(), value);
        }
        let units: BTreeMap<Vec<String>, String> = values
            .iter()
            .map(|(name, value)| (name.clone(), value.unit.clone()))
            .collect();
        let checked = check(expr, &units).map_err(|_| "type check failed".to_string())?;
        let found = evaluate(&checked, &values).map_err(|e| e.message)?;
        let analyzed = analysis(expr, &BTreeSet::new(), &numbers).map_err(|(_, why)| why)?;
        if analyzed.operand != Operand::Number {
            return Err("not a number".to_string());
        }
        Ok(found.value)
    }

    /// The value of `argument`, a statistic's, of one sample's result
    /// `message` of the measure `measure`, its other names (including spec
    /// formulas, derived values and keyed formulas at the element's key) read
    /// in `scope`.
    #[allow(clippy::too_many_arguments)]
    fn sample_figure(
        &self,
        argument: &quantity::evaluator::Expr<quantity_from_python::Location>,
        measure: &str,
        message: &DynamicMessage,
        scope: &Scope<'_>,
        runner: usize,
        spec_test: &Test,
        member: Option<SampleMember<'_>>,
        key_hint: Option<&str>,
        expected: &ExpectedResults,
        outcomes: &HashMap<&str, &Option<Outcome>>,
        evaluation: Option<&Evaluation<'_>>,
        derived_cache: &mut DerivedCache,
    ) -> Result<(Value, Option<String>), SampleError> {
        let cannot_eval = || {
            SampleError::View(
                "The view cannot evaluate each sample's figure for this expression, so no histogram is shown."
                    .to_string(),
            )
        };
        let mut resolved_key: Option<String> = match member {
            Some(SampleMember::Every { key, .. }) => Some(key.to_string()),
            _ => key_hint.map(str::to_string),
        };
        let mut values: BTreeMap<Vec<String>, Value> = BTreeMap::new();
        let all_names = spec_format::names(argument);
        let resolve_crossed = |crossed: Crossing,
                               rest: &[String],
                               resolved_key: &mut Option<String>|
         -> Result<Vec<String>, SampleError> {
            match member {
                Some(SampleMember::Each(pattern, label)) => {
                    let (key, part) = member_key(&crossed, pattern, label).map_err(|_| {
                        SampleError::View(format!(
                            "The view cannot find the member for {label} in this condition's extracted samples, so no histogram is shown."
                        ))
                    })?;
                    *resolved_key = Some(key.to_string());
                    Ok(crossed.element(rest, part))
                }
                Some(SampleMember::Every { key, judged }) => {
                    let element = key_path(&crossed, rest, key).map_err(|_| {
                        let which = if judged { "judged member" } else { "member" };
                        SampleError::View(format!(
                            "The view cannot find the {which} [{key}] in this condition's extracted samples, so no histogram is shown."
                        ))
                    })?;
                    *resolved_key = Some(key.to_string());
                    Ok(element)
                }
                None => Err(cannot_eval()),
            }
        };
        let pool = &self.loaded.pool;
        let read_measure = |msg: &DynamicMessage,
                            root: &str,
                            rest: &[String],
                            resolved_key: &mut Option<String>|
         -> Result<Value, SampleError> {
            let element = match crossing(pool, msg, root, rest).map_err(|_| cannot_eval())? {
                Some(crossed) => resolve_crossed(crossed, rest, resolved_key)?,
                None => rest.to_vec(),
            };
            Ok(read(pool, msg, root, &element)
                .map_err(|_| cannot_eval())?
                .0)
        };
        // First pass: resolve measure paths and layout coupling so a crossed
        // collection's key is known before any keyed formula read beside it.
        for &(path, _) in &all_names {
            let Some((root, rest)) = path.split_first() else {
                continue;
            };
            if root == measure {
                let value = read_measure(message, measure, rest, &mut resolved_key)?;
                values.insert(path.to_vec(), value);
            } else if spec_test
                .measures
                .iter()
                .any(|m| &m.name == root && m.population.is_none())
            {
                let id = format!("{}/{runner}/{root}/0", spec_test.name);
                let other = self
                    .decoded(expected, &id, outcomes.get(id.as_str()).copied())
                    .map_err(|why| SampleError::Extraction(format!("{root}: {why}")))?;
                let value = read_measure(&other, root, rest, &mut resolved_key)?;
                values.insert(path.to_vec(), value);
            } else if root == spec_format::LAYOUT {
                let value = match scope.layout_crossing(rest) {
                    Ok(Some(crossed)) => {
                        let mut full = vec![root.clone()];
                        full.extend(resolve_crossed(crossed, rest, &mut resolved_key)?);
                        scope.value(&full)
                    }
                    Ok(None) => scope.value(path),
                    Err(e) => Err(e),
                }
                .map_err(|_| {
                    SampleError::View(
                        "The view cannot evaluate each sample's figure because the expression reads layout data that this view does not carry, so no histogram is shown."
                            .to_string(),
                    )
                })?;
                values.insert(path.to_vec(), value);
            }
        }
        // Second pass: resolve derived values, spec formulas (including keyed
        // formulas at the collection key), parameters, requirements, condition
        // and PDK names.
        for &(path, _) in &all_names {
            if values.contains_key(path) {
                continue;
            }
            let value = match path.split_first() {
                Some((name, []))
                    if !spec_test.measures.iter().any(|m| &m.name == name)
                        && spec_test.derived.iter().any(|d| &d.name == name) =>
                {
                    let idx = spec_test
                        .derived
                        .iter()
                        .position(|d| &d.name == name)
                        .expect("checked above");
                    let Some(eval) = evaluation else {
                        return Err(cannot_eval());
                    };
                    match eval.derived(
                        spec_test,
                        runner,
                        scope.condition,
                        scope.vdd,
                        idx,
                        derived_cache,
                    ) {
                        Ok(Figure::Number(n)) => Value::new(n, "1"),
                        Ok(Figure::Quantity(v)) => v,
                        Ok(Figure::Estimate(_)) => return Err(cannot_eval()),
                        Err(why) => {
                            return Err(SampleError::View(format!(
                                "The view cannot evaluate derived value {name} ({why}), so no histogram is shown."
                            )));
                        }
                    }
                }
                Some((name, [])) if self.loaded.spec_formulas.keys(name).is_some() => {
                    let Some(key) = resolved_key.as_deref() else {
                        return Err(SampleError::View(format!(
                            "The view cannot evaluate the keyed formula {name} without a collection key, so no histogram is shown."
                        )));
                    };
                    let keyed = [name.clone(), spec_format::key_part(key)];
                    scope.value(&keyed).map_err(|_| {
                        SampleError::View(format!(
                            "The view cannot evaluate the keyed formula {name} at [{key}], so no histogram is shown."
                        ))
                    })?
                }
                Some((root, _)) if root == spec_format::PROCESS => {
                    scope.value(path).map_err(|_| {
                        SampleError::View(
                            "The view cannot evaluate each sample's figure because the expression reads process data that this view does not carry, so no histogram is shown."
                                .to_string(),
                        )
                    })?
                }
                _ => scope.value(path).map_err(|_| cannot_eval())?,
            };
            values.insert(path.to_vec(), value);
        }
        let units: BTreeMap<Vec<String>, String> = values
            .iter()
            .map(|(name, value)| (name.clone(), value.unit.clone()))
            .collect();
        let checked = check(argument, &units).map_err(|_| cannot_eval())?;
        let value = evaluate(&checked, &values).map_err(|_| cannot_eval())?;
        Ok((value, resolved_key))
    }

    /// The runner's condition of `test`'s condition `index`, in the
    /// runner's order (`runner_index`).
    fn condition_of(
        &self,
        test: &proto::Test,
        index: usize,
    ) -> Result<spec_fixtures::conditions::Condition, String> {
        let spec_test = self
            .loaded
            .spec
            .tests
            .iter()
            .find(|t| t.name == test.name)
            .ok_or("no such test")?;
        let expanded = self.loaded.spec_formulas.expanded(
            &spec_test.conditions,
            &spec_test.added,
            &self.loaded.spec_file,
        )?;
        let resolved = spec_fixtures::conditions::resolve(&expanded, self.pdk)?;
        resolved
            .get(index)
            .cloned()
            .ok_or_else(|| format!("no condition {index}"))
    }
}

/// Each call's figure of the types' answers to the show calls, `answered`,
/// by its test, condition and measure, of a call that isn't a sample's.
fn figures(answered: &[Vec<u8>]) -> Result<Vec<proto::CallFigure>, Vec<String>> {
    let mut found = Vec::new();
    for bytes in answered {
        let responses: protocol::Responses = build_decode::decode(bytes)
            .map_err(|e| vec![format!("the types' figures don't decode: {e}")])?;
        for response in responses.responses {
            let parts: Vec<&str> = response.id.split('/').collect();
            let [test, condition, measure, "0"] = parts.as_slice() else {
                continue;
            };
            let Ok(condition) = condition.parse::<u32>() else {
                continue;
            };
            let mut figure = proto::CallFigure {
                test: (*test).to_string(),
                condition,
                measure: (*measure).to_string(),
                ..Default::default()
            };
            match response.outcome {
                Some(Outcome::Figure(shown)) => figure.figure = buffa::MessageField::some(*shown),
                Some(Outcome::Error(why)) => figure.error = first_line(&why),
                _ => figure.error = "its type gave no figure".to_string(),
            }
            found.push(figure);
        }
    }
    found.sort_by(|a, b| {
        (&a.test, a.condition, &a.measure).cmp(&(&b.test, b.condition, &b.measure))
    });
    Ok(found)
}

/// `figures`, each of its call's condition in the runner's order, of the
/// page's condition that it is (`Condition.indices`), one of each; a call
/// of a condition that the test states more than once is one call.
fn on_page(figures: Vec<proto::CallFigure>, view: &proto::BenchView) -> Vec<proto::CallFigure> {
    let mut found: Vec<proto::CallFigure> = Vec::new();
    for mut figure in figures {
        let Some(at) = crate::summary::conditions_of(view, &figure.test)
            .iter()
            .position(|c| c.indices.contains(&figure.condition))
        else {
            continue;
        };
        figure.condition = u32::try_from(at).unwrap_or(u32::MAX);
        if !found.iter().any(|f| {
            (&f.test, f.condition, &f.measure) == (&figure.test, figure.condition, &figure.measure)
        }) {
            found.push(figure);
        }
    }
    found.sort_by(|a, b| {
        (&a.test, a.condition, &a.measure).cmp(&(&b.test, b.condition, &b.measure))
    });
    found
}

fn first_line(text: &str) -> String {
    let trimmed = text.trim();
    // A type's error ends with what it raised, after its traceback.
    let last = trimmed
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or(trimmed);
    last.trim().chars().take(300).collect()
}

const QUANTITY: &str = "ledare.Quantity";

/// A quantity's value and unit, where `message` is one.
fn quantity_of(message: &DynamicMessage) -> Option<(f64, String)> {
    if message.message_descriptor().full_name() != QUANTITY {
        return None;
    }
    let descriptor = message.message_descriptor();
    let value = descriptor
        .field_by_name("value")
        .and_then(|f| message.field_by_number(f.number()));
    let unit = descriptor
        .field_by_name("unit")
        .and_then(|f| message.field_by_number(f.number()));
    let value = match value {
        Some(Field::F64(v)) => *v,
        _ => 0.0,
    };
    let unit = match unit {
        Some(Field::String(u)) => u.clone(),
        _ => String::new(),
    };
    Some((value, unit))
}

fn figure_text(value: f64, unit: &str) -> String {
    let (shown, prefixed) = quantity::with_prefix(value, unit);
    with_unit(significant(shown), &prefixed)
}

/// A scalar's text, and its number where it is one.
fn scalar_text(pool: &DescriptorPool, kind: SingularKind, value: &Field) -> (String, Option<f64>) {
    match value {
        Field::Bool(b) => (if *b { "true" } else { "false" }.to_string(), None),
        Field::I32(v) => (v.to_string(), Some(f64::from(*v))),
        Field::I64(v) => (v.to_string(), Some(*v as f64)),
        Field::U32(v) => (v.to_string(), Some(f64::from(*v))),
        Field::U64(v) => (v.to_string(), Some(*v as f64)),
        Field::F32(v) => (significant(f64::from(*v)), Some(f64::from(*v))),
        Field::F64(v) => (significant(*v), Some(*v)),
        Field::String(s) => (s.chars().take(120).collect(), None),
        Field::Bytes(b) => (format!("{} bytes", b.len()), None),
        Field::EnumNumber(n) => {
            let name = match kind {
                SingularKind::Enum(index) => pool
                    .enumeration(index)
                    .value(*n)
                    .map(|v| v.name().to_string()),
                _ => None,
            };
            (name.unwrap_or_else(|| n.to_string()), None)
        }
        Field::Message(message) => match quantity_of(message) {
            Some((v, unit)) => (figure_text(v, &unit), Some(v)),
            None => (String::new(), None),
        },
        Field::List(_) | Field::Map(_) => (String::new(), None),
    }
}

/// The number and unit of an element of a repeated field, where it is a
/// number or a quantity.
fn numeric(value: &Field) -> Option<(f64, String)> {
    match value {
        Field::I32(v) => Some((f64::from(*v), String::new())),
        Field::I64(v) => Some((*v as f64, String::new())),
        Field::U32(v) => Some((f64::from(*v), String::new())),
        Field::U64(v) => Some((*v as f64, String::new())),
        Field::F32(v) => Some((f64::from(*v), String::new())),
        Field::F64(v) => Some((*v, String::new())),
        Field::Message(message) => quantity_of(message),
        _ => None,
    }
}

/// The names of a curve's abscissa, which another repeated field of its
/// message is drawn against where one is set.
const ABSCISSAE: &[&str] = &[
    "time",
    "times",
    "frequency",
    "frequencies",
    "input",
    "inputs",
    "x",
];

/// Every field that `message` sets, under `prefix`, as the view shows it:
/// a figure, a curve, or a table of a repeated message.
pub(crate) fn flatten(
    pool: &Arc<DescriptorPool>,
    message: &DynamicMessage,
    prefix: &str,
    out: &mut Vec<proto::Field>,
) {
    let descriptor = message.message_descriptor();
    // The message's repeated numbers, by name, a curve's points.
    let mut numbers: BTreeMap<String, (Vec<f64>, String)> = BTreeMap::new();
    for field in descriptor.fields() {
        if let (FieldKind::List(_), Some(Field::List(elements))) =
            (field.kind(), message.field_by_number(field.number()))
        {
            let values: Vec<(f64, String)> = elements.iter().filter_map(numeric).collect();
            if !values.is_empty() && values.len() == elements.len() {
                let unit = values[0].1.clone();
                numbers.insert(
                    field.name().to_string(),
                    (values.into_iter().map(|(v, _)| v).collect(), unit),
                );
            }
        }
    }
    let abscissa = ABSCISSAE.iter().find_map(|name| {
        numbers
            .get(*name)
            .map(|found| ((*name).to_string(), found.clone()))
    });
    for field in descriptor.fields() {
        let Some(set) = message.field_by_number(field.number()) else {
            continue;
        };
        let path = format!("{prefix}.{}", field.name());
        match (field.kind(), set) {
            (FieldKind::Singular(SingularKind::Message(_)), Field::Message(inner))
                if quantity_of(inner).is_none() =>
            {
                flatten(pool, inner, &path, out);
            }
            (FieldKind::Singular(kind), value) => {
                let (text, _) = scalar_text(pool, kind, value);
                out.push(proto::Field {
                    path,
                    text,
                    ..Default::default()
                });
            }
            (FieldKind::List(kind), Field::List(elements)) => {
                if let Some((values, unit)) = numbers.get(field.name()) {
                    if values.len() <= 6 {
                        let texts: Vec<String> = elements
                            .iter()
                            .map(|e| scalar_text(pool, kind, e).0)
                            .collect();
                        out.push(proto::Field {
                            path,
                            text: texts.join(", "),
                            ..Default::default()
                        });
                        continue;
                    }
                    if abscissa
                        .as_ref()
                        .is_some_and(|(name, _)| name == field.name())
                    {
                        continue;
                    }
                    let (x, xs, x_unit) = match &abscissa {
                        Some((name, (xs, unit))) if xs.len() == values.len() => {
                            (name.clone(), xs.clone(), unit.clone())
                        }
                        _ => (
                            String::new(),
                            (0..values.len()).map(|i| i as f64).collect(),
                            String::new(),
                        ),
                    };
                    let (xs, ys) = thinned(&xs, values);
                    out.push(proto::Field {
                        path,
                        text: format!("{} points", values.len()),
                        x,
                        xs,
                        ys,
                        x_unit,
                        y_unit: unit.clone(),
                        ..Default::default()
                    });
                    continue;
                }
                match kind {
                    SingularKind::Message(index) => {
                        let element = pool.message(index);
                        let columns: Vec<String> = element
                            .fields()
                            .iter()
                            .filter(|f| matches!(f.kind(), FieldKind::Singular(_)))
                            .map(|f| f.name().to_string())
                            .collect();
                        let rows = elements
                            .iter()
                            .take(MOST_ROWS)
                            .filter_map(|e| match e {
                                Field::Message(m) => Some(m),
                                _ => None,
                            })
                            .map(|m| proto::Row {
                                cells: element
                                    .fields()
                                    .iter()
                                    .filter(|f| matches!(f.kind(), FieldKind::Singular(_)))
                                    .map(|f| match (f.kind(), m.field_by_number(f.number())) {
                                        (FieldKind::Singular(kind), Some(v)) => {
                                            scalar_text(pool, kind, v).0
                                        }
                                        _ => String::new(),
                                    })
                                    .collect(),
                                ..Default::default()
                            })
                            .collect();
                        out.push(proto::Field {
                            path,
                            text: format!("{} elements", elements.len()),
                            columns,
                            rows,
                            ..Default::default()
                        });
                    }
                    _ => {
                        let texts: Vec<String> = elements
                            .iter()
                            .take(12)
                            .map(|e| scalar_text(pool, kind, e).0)
                            .collect();
                        out.push(proto::Field {
                            path,
                            text: texts.join(", "),
                            ..Default::default()
                        });
                    }
                }
            }
            (FieldKind::Map { value, .. }, Field::Map(map)) => {
                let mut entries: Vec<(String, &Field)> = map
                    .iter()
                    .map(|(key, v)| {
                        let key = match key {
                            MapKey::String(k) => k.clone(),
                            MapKey::Bool(b) => b.to_string(),
                            MapKey::I32(n) => n.to_string(),
                            MapKey::I64(n) => n.to_string(),
                            MapKey::U32(n) => n.to_string(),
                            MapKey::U64(n) => n.to_string(),
                        };
                        (key, v)
                    })
                    .collect();
                entries.sort_by(|a, b| a.0.cmp(&b.0));
                for (key, v) in entries {
                    let keyed = format!("{path}[{}]", spec_format::quote(&key));
                    match v {
                        Field::Message(inner) if quantity_of(inner).is_none() => {
                            flatten(pool, inner, &keyed, out);
                        }
                        v => out.push(proto::Field {
                            path: keyed,
                            text: scalar_text(pool, value, v).0,
                            ..Default::default()
                        }),
                    }
                }
            }
            _ => {}
        }
    }
}

/// At most `MOST_POINTS` of a curve's points, evenly through it, its ends
/// kept.
fn thinned(xs: &[f64], ys: &[f64]) -> (Vec<f64>, Vec<f64>) {
    let n = xs.len().min(ys.len());
    if n <= MOST_POINTS {
        return (xs[..n].to_vec(), ys[..n].to_vec());
    }
    let mut kept_x = Vec::with_capacity(MOST_POINTS);
    let mut kept_y = Vec::with_capacity(MOST_POINTS);
    for k in 0..MOST_POINTS {
        let i = k * (n - 1) / (MOST_POINTS - 1);
        kept_x.push(xs[i]);
        kept_y.push(ys[i]);
    }
    (kept_x, kept_y)
}

#[cfg(test)]
#[path = "results_tests.rs"]
mod tests;
