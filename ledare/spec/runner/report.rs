// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's report (`ledare.SpecReport`), of one shard: what only
//! Python makes of the block, which `dut` wrote
//! (`BlockUnderTest.report`); the cap on the
//! supplies that its tests state (`record_supply_cap`); the mismatches of
//! Ledare's choosing that its samples rest on (`record_chosen`); what its
//! sessions simulated and read back of Ledare's estimates of a finger's
//! stress, as each stage's index and its sessions' records give it
//! (`record_netlisted_stress`, `record_read_back`); each test's
//! measurements and errors at each of its conditions, then at each group of
//! them of each expectation that reads a reduction over conditions, the
//! tests in their names' order; and its summaries, the expectation core's (`summarize`). A
//! check of several shards writes a report of each, its cases dealt to them
//! round-robin (`Shard`), which the readers merge in their shards' order
//! (ledare/spec/reading.py).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use buffa::MessageField;
use buffa_descriptor::DescriptorPool;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::Preparation;
use result_rust_proto::ledare::sim::Record;
use simulator_facts_rust_proto::ledare::SimulatorFacts;
use spec_format::axes::{self, TestAxes};
use spec_format::model::{Bench, Expectation, Spec, Test};
use spec_format::{Formulas, MeasurementType, TypedLimits};
use spec_report_rust_proto::ledare::{
    CappedTest, ChosenMismatch, LeftToLayout, PostlayoutSubset, SampleSubset, SpecReport, TestError,
};

use crate::BlockUnderTest;
use crate::conditions::{SUPPLY_CLASS, above_cap, supply_cap, value_in};
use crate::evaluation::{Evaluation, Grouping, LimitUnit, LimitUnits, group_condition};
use crate::figures::Extracted;
use crate::groups::Points;
use crate::limit_units::limit_units_at_conditions;
use crate::plan::{
    Check as PlanCheck, EffectiveTest, Tests, checked, effective_test, is_extracted, pdk_matches,
};
use crate::results::Unread;
use crate::scope::Messages;
use crate::stages::{Simulated, Stages};

/// How many of a check's problems of its read-backs its report keeps, the
/// rest counted.
const READ_BACK_PROBLEMS: usize = 10;

/// What a check's report is made of.
pub struct Check<'a> {
    pub spec: &'a Spec,
    /// The spec's file, as an error names it.
    pub spec_file: &'a str,
    pub messages: &'a Messages,
    pub block: &'a BlockUnderTest,
    /// The pool's last plan, every invocation complete.
    pub plan: &'a Preparation,
    pub extracted: &'a Extracted,
    pub unsimulated: &'a [String],
    /// Whether it leaves the tests that need the drawn layout to the check
    /// after layout, as its plan did (`plan::Check::defers_layout`).
    pub defers_layout: bool,
    pub shard: Shard,
    /// What decides the unit that each label is recorded in (`Typing`);
    /// none of a spec that no checker typed, whose measurements record no
    /// typed unit and convert nothing.
    pub typing: Option<Typing<'a>>,
}

/// What decides the unit that each of a check's labels is recorded in
/// (decisions/specs.md, "A label is recorded in one unit, ..."): the unit
/// that the checker types each limit in, and the bench, its types and their
/// descriptors, by which each limit's unit is read at every condition of
/// its test before anything simulates (`limit_units_at_conditions`), so
/// that every shard decides as a whole run does.
pub struct Typing<'a> {
    pub bench: &'a Bench,
    pub bench_file: &'a str,
    pub pool: Arc<DescriptorPool>,
    pub types: &'a [MeasurementType],
    pub typed: &'a TypedLimits,
}

/// Which of a check's shards a report is: the `index`th of `count`, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shard {
    pub index: u32,
    pub count: u32,
}

impl Shard {
    /// A check of one shard, which runs every case.
    pub const WHOLE: Shard = Shard { index: 0, count: 1 };

    /// Of `names`, every case's of a check, in the check's order, those of
    /// this shard, by their positions in `names`: dealt round-robin in the
    /// names' order, so that each case is in one shard, two cases of one
    /// name, as two expectations' groups of one label give, in the check's
    /// order, each dealt apart.
    fn dealt(self, names: &[&str]) -> Result<BTreeSet<usize>, String> {
        if self.count < 1 || self.index >= self.count {
            return Err(format!("no shard {} of {}", self.index, self.count));
        }
        let mut sorted: Vec<usize> = (0..names.len()).collect();
        sorted.sort_by_key(|&case| names[case]);
        Ok(sorted
            .into_iter()
            .enumerate()
            .filter(|(position, _)| *position % self.count as usize == self.index as usize)
            .map(|(_, case)| case)
            .collect())
    }
}

/// The name that deals a test's case at its condition `index` to a shard,
/// `<class>.test_<name>[<index>]`,
/// `<class>` the spec's class, its file's name (ledare/spec/data_spec.py):
/// without its condition's words, which follow its index there, so that
/// names of one test differ, and so sort, by their indices alone.
fn case_name(class: &str, test: &str, index: usize) -> String {
    format!("{class}.test_{test}[{index:04}]")
}

/// The name that deals a test's case of its expectation `label` at its
/// group `index` to a shard, `<class>.test_<name>.<label>[<index>]`: by its
/// test, its label and the group, as a condition's is by its index.
fn group_case_name(class: &str, test: &str, label: &str, index: usize) -> String {
    format!("{class}.test_{test}.{label}[{index:04}]")
}

/// A test's cases: of each condition, where an expectation reads no
/// reduction over conditions, and of each group of each that does; and its
/// conditions' points. The verification view reads them, the groups that
/// the report's cases are of.
pub struct Cases<'t> {
    pub at_conditions: bool,
    pub grouped: Vec<GroupedCases<'t>>,
    pub points: Option<Points>,
}

/// An expectation that reads a reduction over conditions: its index among
/// its test's, the axes that it keeps, its value's and its bounds', those
/// that its reductions collapse, each in the test's axes' order, and each
/// of its groups' test's conditions, by their indices, in their order.
pub struct GroupedCases<'t> {
    pub expectation: &'t Expectation,
    pub index: usize,
    pub kept: Vec<String>,
    pub collapsed: Vec<String>,
    pub groups: Vec<Vec<usize>>,
}

/// `test`'s cases, of its resolved `conditions`, of `expanded`, the
/// spec's `formulas`.
pub fn cases<'t>(
    test: &'t Test,
    conditions: &[crate::conditions::Condition],
    expanded: &spec_format::Expanded,
    formulas: &Formulas,
) -> Result<Cases<'t>, String> {
    let grouped: Vec<(usize, &Expectation)> = test
        .expectations
        .iter()
        .enumerate()
        .filter(|(_, found)| axes::reads_over_conditions(test, found))
        .collect();
    let at_conditions = grouped.len() < test.expectations.len();
    if grouped.is_empty() {
        return Ok(Cases {
            at_conditions,
            grouped: Vec::new(),
            points: None,
        });
    }
    let test_axes = TestAxes::of(expanded);
    let reaches = axes::derived(&test_axes, formulas, test);
    let scope = axes::Scope {
        axes: &test_axes,
        formulas,
        test,
        derived: &reaches,
    };
    let ordered = |of: &std::collections::BTreeSet<String>| -> Vec<String> {
        let mut found: Vec<String> = test_axes
            .axes
            .iter()
            .filter(|axis| of.contains(*axis))
            .cloned()
            .collect();
        found.extend(
            of.iter()
                .filter(|axis| !found.contains(axis))
                .cloned()
                .collect::<Vec<_>>(),
        );
        found
    };
    let reached: Vec<(Vec<String>, Vec<String>)> = grouped
        .iter()
        .map(|(_, found)| {
            let reach = scope.expectation(found);
            (ordered(&reach.varies), ordered(&reach.collapsed))
        })
        .collect();
    let points = Points::of(test_axes, conditions)?;
    let grouped = grouped
        .into_iter()
        .zip(reached)
        .map(|((index, expectation), (kept, collapsed))| {
            let groups = points
                .groups(&[], &kept)
                .into_iter()
                .map(|group| {
                    group
                        .members
                        .into_iter()
                        .flat_map(|m| m.conditions)
                        .collect()
                })
                .collect();
            GroupedCases {
                expectation,
                index,
                kept,
                collapsed,
                groups,
            }
        })
        .collect();
    Ok(Cases {
        at_conditions,
        grouped,
        points: Some(points),
    })
}

/// `check`'s report, what its plan simulated found through `stages`, each
/// stage's index, and its sessions' records of their read-backs read from
/// their results; or why it can't be written, which fails the report
/// action: a target that leaves the spec no test, a result that can't be
/// read, or a report that can't be summarized.
pub fn report(check: &Check, stages: &Stages) -> Result<SpecReport, String> {
    let block = check.block;
    let pdk = block
        .pdk
        .as_option()
        .ok_or("the block under test names no PDK")?;
    let mut report = block
        .report
        .as_option()
        .cloned()
        .ok_or("the block under test has no records of its report")?;
    let Tests {
        run: mut tests,
        left_to_layout,
    } = checked(check.spec, check.unsimulated, check.defers_layout)?;
    // Each shard's report names every test left to the check after layout,
    // which a merge of its shards takes from the first.
    report.left_to_layout = left_to_layout
        .into_iter()
        .map(|(test, why)| LeftToLayout {
            test: format!("test_{}", test.name),
            labels: test.expectations.iter().map(|e| e.label.clone()).collect(),
            why,
            ..Default::default()
        })
        .collect();
    tests.sort_by(|a, b| a.name.cmp(&b.name));
    // Each case of the check, the block's code's, which ran first, and each
    // test's at each of its conditions; of which this shard's.
    let class = Path::new(check.spec_file)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .ok_or_else(|| format!("{} names no spec's class", check.spec_file))?;
    // The spec's formulas, each formula of conditions expanded once.
    let formulas = Formulas::of(&check.spec.formulas, check.spec_file)?;
    let extracted = is_extracted(block);
    let mut planned: Vec<(&Test, EffectiveTest)> = Vec::with_capacity(tests.len());
    let mut test_cases = Vec::new();
    for test in &tests {
        let effective = effective_test(test, &formulas, check.spec_file, pdk, extracted)?;
        let expanded = formulas.expanded(&test.conditions, &test.added, check.spec_file)?;
        let mut found = cases(test, &effective.full_conditions, &expanded, &formulas)?;
        // Of a check that runs a subset of the test's conditions, the groups
        // that it runs, each whole, as the plan holds them.
        for case in &mut found.grouped {
            case.groups.retain(|members| {
                members
                    .iter()
                    .all(|member| effective.run_indices.contains(member))
            });
        }
        test_cases.push(found);
        planned.push((*test, effective));
    }
    let mut names: Vec<String> = block.cases.iter().map(|case| case.name.clone()).collect();
    for ((test, effective), found) in planned.iter().zip(&test_cases) {
        if found.at_conditions {
            names.extend(
                effective
                    .run_indices
                    .iter()
                    .map(|&index| case_name(class, &test.name, index)),
            );
        }
        for case in &found.grouped {
            names.extend(
                (0..case.groups.len()).map(|index| {
                    group_case_name(class, &test.name, &case.expectation.label, index)
                }),
            );
        }
    }
    let named: Vec<&str> = names.iter().map(String::as_str).collect();
    let dealt = check.shard.dealt(&named)?;
    // The errors that the block's cases recorded, of those of this shard.
    let kept: BTreeSet<&str> = block
        .cases
        .iter()
        .enumerate()
        .filter(|(position, _)| dealt.contains(position))
        .map(|(_, case)| case.test.as_str())
        .collect();
    // Each case's position in `names`, in the order that the loop below
    // takes them.
    let mut position = block.cases.len();
    report
        .errors
        .retain(|error| kept.contains(error.test.as_str()));
    record_supply_cap(
        &mut report,
        pdk,
        &tests,
        &formulas,
        check.spec_file,
        extracted,
    )?;
    let simulated = simulated(check.plan, stages)?;
    record_postlayout_subsets(&mut report, &planned, extracted);
    record_chosen(
        &mut report,
        pdk,
        &block.facts,
        &finally_simulated(check.plan, stages)?,
        &block.mismatches,
    )?;
    record_netlisted_stress(&mut report, &simulated);
    record_read_back(&mut report, &simulated, stages)?;
    let units = match &check.typing {
        Some(typing) => limit_units(check, typing, &planned),
        None => LimitUnits::new(),
    };
    let evaluation = Evaluation {
        spec_file: check.spec_file,
        formulas: &formulas,
        messages: check.messages,
        block,
        extracted: check.extracted,
        units: &units,
    };
    for ((test, effective), found) in planned.into_iter().zip(&test_cases) {
        let resolved = &effective.full_conditions;
        for index in effective.run_indices.iter().copied() {
            if !found.at_conditions {
                continue;
            }
            position += 1;
            if !dealt.contains(&(position - 1)) {
                continue;
            }
            let condition = &effective.full_conditions[index];
            let vdd = condition.vdd(pdk)?;
            let recorded = evaluation.test(test, index, condition, vdd);
            report.measurements.extend(recorded.measurements);
            if let Some(message) = recorded.error {
                report.errors.push(TestError {
                    test: format!("test_{}", test.name),
                    condition: MessageField::some(condition.recorded(vdd)),
                    message,
                    ..Default::default()
                });
            }
        }
        // Its groups' cases after its conditions', of each expectation that
        // reads a reduction over conditions, in its order.
        let Some(points) = &found.points else {
            continue;
        };
        let vdds = resolved
            .iter()
            .map(|condition| condition.vdd(pdk))
            .collect::<Result<Vec<f64>, String>>()?;
        let grouping = Grouping {
            conditions: resolved,
            vdds: &vdds,
            points,
        };
        for case in &found.grouped {
            // Its position among the test's expectations, which its groups'
            // records name it by.
            let (expectation, kept, index) = (case.expectation, &case.kept, case.index);
            for members in &case.groups {
                position += 1;
                if !dealt.contains(&(position - 1)) {
                    continue;
                }
                let recorded = evaluation.group(test, index, expectation, kept, members, &grouping);
                report.measurements.extend(recorded.measurements);
                if let Some(message) = recorded.error {
                    let first = members[0];
                    report.errors.push(TestError {
                        test: format!("test_{}", test.name),
                        condition: MessageField::some(group_condition(
                            &resolved[first],
                            vdds[first],
                            &points.axes,
                            kept,
                        )),
                        message,
                        label: expectation.label.clone(),
                        group_conditions: members
                            .iter()
                            .map(|&member| i32::try_from(member).unwrap_or(i32::MAX))
                            .collect(),
                        expectation: Some(i32::try_from(index).unwrap_or(i32::MAX)),
                        ..Default::default()
                    });
                }
            }
        }
    }
    reports::summaries::summarize(&mut report).map_err(|error| error.to_string())?;
    Ok(report)
}

/// Each expectation's `LimitUnit` of `planned`, the tests that `check` runs
/// with the conditions that it runs them at, all of them, whatever its
/// shard: the unit that the checker types its limit in, and, where its
/// label's limits, in every expectation that states it, take units at
/// those conditions that differ but convert into it within their kind, that
/// unit, into which each converts (decisions/specs.md, "A label is recorded
/// in one unit, ..."). A label whose limits take one unit is recorded in it,
/// and one whose units planning can't read before the run, or that differ
/// in kind, is recorded as each limit gives it, where its measurements are
/// assembled refused if they are in two units (`summaries::unit_problems`).
fn limit_units(check: &Check, typing: &Typing, planned: &[(&Test, EffectiveTest)]) -> LimitUnits {
    let plan_check = PlanCheck {
        bench: typing.bench,
        spec: check.spec,
        bench_file: typing.bench_file,
        spec_file: check.spec_file,
        pool: typing.pool.clone(),
        types: typing.types,
        block: check.block,
        messages: check.messages,
        stages: 0,
        unsimulated: check.unsimulated,
        defers_layout: check.defers_layout,
    };
    let tests: Vec<(&Test, Vec<crate::conditions::Condition>)> = planned
        .iter()
        .map(|(test, effective)| {
            let conditions = effective
                .run_indices
                .iter()
                .map(|&index| effective.full_conditions[index].clone())
                .collect();
            (*test, conditions)
        })
        .collect();
    let at_conditions = limit_units_at_conditions(&plan_check, &tests);
    let mut units = LimitUnits::new();
    for (test, _) in &tests {
        // The expectations that state each label, as written, of `each(...)`
        // its label with `{}`, by their positions.
        let mut labels: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
        for (position, found) in test.expectations.iter().enumerate() {
            labels.entry(&found.label).or_default().push(position);
        }
        for positions in labels.values() {
            let key = |position: usize| (test.name.clone(), position);
            let typed: BTreeSet<&String> = positions
                .iter()
                .filter_map(|&position| typing.typed.get(&key(position)))
                .collect();
            // The units that its limits take, where planning reads each.
            let mut taken: Option<BTreeSet<&String>> = Some(BTreeSet::new());
            for &position in positions {
                match (taken.as_mut(), at_conditions.get(&key(position))) {
                    (Some(all), Some(Some(found))) => all.extend(found),
                    _ => taken = None,
                }
            }
            let into = match (typed.iter().collect::<Vec<_>>().as_slice(), taken) {
                ([one], Some(taken))
                    if taken.len() > 1
                        && taken.iter().all(|unit| {
                            expectations::recording::converts_within_kind(unit, one)
                                .unwrap_or(false)
                        }) =>
                {
                    Some((**one).clone())
                }
                _ => None,
            };
            for &position in positions {
                if let Some(found) = typing.typed.get(&key(position)) {
                    units.insert(
                        key(position),
                        LimitUnit {
                            typed: found.clone(),
                            into: into.clone(),
                        },
                    );
                }
            }
        }
    }
    units
}

/// Records in `report` the cap on the supplies that a test states on `pdk`,
/// and which of `tests`, those that the check runs, in their names' order,
/// state a supply above it, their conditions read through `formulas`, of
/// the spec `file`; nothing where the PDK's descriptor gives no figure for
/// it.
fn record_supply_cap(
    report: &mut SpecReport,
    pdk: &Pdk,
    tests: &[&Test],
    formulas: &Formulas,
    file: &str,
    extracted: bool,
) -> Result<(), String> {
    let Some(cap) = supply_cap(pdk)? else {
        return Ok(());
    };
    let recorded = report.supply_cap.get_or_insert_default();
    recorded.device_class = SUPPLY_CLASS.to_string();
    recorded.nominal = cap.nominal;
    recorded.highest = cap.highest;
    recorded.scale = cap.scale();
    recorded.kind = cap.kind;
    recorded.source = cap.source.clone();
    for test in tests {
        let expanded = if extracted
            && let Some(after) = test.after_layout.as_option()
            && pdk_matches(&after.pdks, &pdk.name)
            && !after.conditions.is_empty()
        {
            formulas.expanded(&after.conditions, &after.added, file)?
        } else {
            formulas.expanded(&test.conditions, &test.added, file)?
        };
        let stated = above_cap(&expanded, &cap);
        if !stated.is_empty() {
            recorded.capped.push(CappedTest {
                test: format!("test_{}", test.name),
                stated,
                ..Default::default()
            });
        }
    }
    Ok(())
}

/// Records in `report` every test whose post-layout check ran a stated subset
/// of its pre-layout conditions or fewer Monte Carlo samples, in test name
/// order.
fn record_postlayout_subsets(
    report: &mut SpecReport,
    planned: &[(&Test, EffectiveTest)],
    extracted: bool,
) {
    report.postlayout_subsets.clear();
    if !extracted {
        return;
    }
    for (test, effective) in planned {
        if effective.subset_conditions.is_none() && effective.sample_subsets.is_empty() {
            continue;
        }
        let (full_conditions, subset_conditions) =
            effective.subset_conditions.unwrap_or_else(|| {
                let n =
                    u32::try_from(effective.full_conditions.len()).expect("conditions fit in u32");
                (n, n)
            });
        let samples = effective
            .sample_subsets
            .iter()
            .map(|(measure, full, subset)| SampleSubset {
                measure: measure.clone(),
                full_samples: *full,
                subset_samples: *subset,
                ..Default::default()
            })
            .collect();
        report.postlayout_subsets.push(PostlayoutSubset {
            test: format!("test_{}", test.name),
            full_conditions,
            subset_conditions,
            samples,
            why: effective.subset_why.clone(),
            ..Default::default()
        });
    }
}

/// The resistor or capacitor class of `pdk` whose cell is `cell`.
fn device_class(pdk: &Pdk, cell: &str) -> Result<String, String> {
    let wanted = cell.to_lowercase();
    pdk.resistor_classes
        .iter()
        .map(|found| (&found.name, &found.cell))
        .chain(
            pdk.capacitor_classes
                .iter()
                .map(|found| (&found.name, &found.cell)),
        )
        .find(|(_, found)| found.to_lowercase() == wanted)
        .map(|(name, _)| name.clone())
        .ok_or_else(|| format!("{} has no resistor or capacitor class of {cell}", pdk.name))
}

/// Each simulation of every stage of `plan`, as `stages`, each stage's
/// index, places it, of each invocation's history, the invocations in the
/// plan's order, each with its test as a report names it, `test_<name>`,
/// where the plan's ids name the spec's tests; or why the stages don't
/// place one: the evidence of what the sessions simulated, every stage's
/// (`record_netlisted_stress`, `record_read_back`).
pub(crate) fn simulated<'s>(
    plan: &Preparation,
    stages: &'s Stages,
) -> Result<Vec<(String, Simulated<'s>)>, String> {
    placed(plan, stages, false)
}

/// Each simulation of the last stage of each invocation of `plan`, whose
/// results its measurement reads, as [`simulated`] gives them: what a
/// report attributes to its tests (`record_chosen`), never an earlier
/// round's, which an adaptive measurement advanced past.
pub(crate) fn finally_simulated<'s>(
    plan: &Preparation,
    stages: &'s Stages,
) -> Result<Vec<(String, Simulated<'s>)>, String> {
    placed(plan, stages, true)
}

fn placed<'s>(
    plan: &Preparation,
    stages: &'s Stages,
    last: bool,
) -> Result<Vec<(String, Simulated<'s>)>, String> {
    let mut found = Vec::new();
    for invocation in &plan.invocations {
        let test = format!(
            "test_{}",
            invocation.id.split('/').next().unwrap_or_default()
        );
        let history = if last {
            invocation
                .history
                .last()
                .map(std::slice::from_ref)
                .unwrap_or_default()
        } else {
            &invocation.history[..]
        };
        for stage in history {
            for simulation in stages
                .each(stage.stage, &stage.simulations)
                .map_err(|why| why.to_string())?
            {
                found.push((test.clone(), simulation));
            }
        }
    }
    Ok(found)
}

/// Records in `report` the mismatches of Ledare's choosing that the Monte
/// Carlo tests of `simulated`, each simulation of the last stage of each of
/// a plan's invocations with its test ([`finally_simulated`]), rest on, as its compile program's lowering found what their netlists
/// have: each of `mismatches`, the estimates
/// that the check loaded, sorted by name, as `dut` wrote their records,
/// that a sample dealt, or that the block declines or overrides though no
/// sample has a unit of it; then each cell whose mismatch the simulator's
/// models add, by cell, as `facts`, what Ledare's planning reads of the
/// PDK's simulator, lists it; each with the tests whose samples have one, as
/// a report names them, `test_<name>`, where the plan's ids name the spec's
/// tests.
pub(crate) fn record_chosen(
    report: &mut SpecReport,
    pdk: &Pdk,
    facts: &SimulatorFacts,
    simulated: &[(String, Simulated)],
    mismatches: &[ChosenMismatch],
) -> Result<(), String> {
    let mut by_estimate: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut by_added: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for (test, simulation) in simulated {
        for name in &simulation.located.estimates {
            by_estimate.entry(name).or_default().insert(test.clone());
        }
        for cell in &simulation.located.added {
            by_added.entry(cell).or_default().insert(test.clone());
        }
    }
    let tests_of = |found: Option<&BTreeSet<String>>| -> Vec<String> {
        found.into_iter().flatten().cloned().collect()
    };
    report.chosen.clear();
    for estimate in mismatches {
        let tests = tests_of(by_estimate.get(estimate.estimate.as_str()));
        // An override is above 0 (`estimates.taken`), so that one of 0 is
        // none.
        if tests.is_empty() && !estimate.declined && estimate.own_percent_um == 0.0 {
            continue;
        }
        let mut chosen = estimate.clone();
        chosen.device_class = device_class(pdk, &estimate.cell)?;
        chosen.tests = tests;
        report.chosen.push(chosen);
    }
    let added: BTreeMap<&str, _> = (facts.added.iter())
        .map(|found| (found.cell.as_str(), found))
        .collect();
    for (cell, tests) in &by_added {
        let found = added
            .get(cell)
            .ok_or_else(|| format!("{}'s simulator adds no mismatch of {cell}", pdk.name))?;
        let coefficient = found.coefficient.as_option().ok_or_else(|| {
            format!(
                "{}'s added mismatch of {cell} states no coefficient",
                pdk.name
            )
        })?;
        report.chosen.push(ChosenMismatch {
            device_class: device_class(pdk, cell)?,
            cell: cell.to_string(),
            coefficient_percent_um: value_in(
                coefficient,
                "%*um",
                &format!("the added mismatch of {cell}"),
            )?,
            tests: tests_of(Some(tests)),
            ..Default::default()
        });
    }
    Ok(())
}

/// Records in each of `report`'s estimates of a finger's stress what the
/// sessions of `simulated` simulated of it, at every stage, as their compile
/// program wrote their netlists (`Member.netlisted`): how many distinct
/// members simulate an extracted MOSFET instance, how many such instances
/// they have, how many of them carry a scale, and the scales that they
/// carry.
fn record_netlisted_stress(report: &mut SpecReport, simulated: &[(String, Simulated)]) {
    let mut seen = BTreeSet::new();
    let (mut sessions, mut instances, mut scaled) = (0u32, 0u32, 0u32);
    let mut scales: Vec<f64> = Vec::new();
    for (_, simulation) in simulated {
        let member = simulation.member;
        let Some(netlisted) = member.netlisted.as_option() else {
            continue;
        };
        if !seen.insert((member.key.as_str(), member.set.as_str())) {
            continue;
        }
        sessions += 1;
        instances += count_of(netlisted, "instances");
        scaled += count_of(netlisted, "scaled");
        scales.extend(values_of(netlisted, "scale"));
    }
    scales.sort_by(f64::total_cmp);
    scales.dedup();
    for chosen in &mut report.stressed {
        chosen.sessions = sessions;
        chosen.instances = instances;
        chosen.scaled = scaled;
        chosen.scales = scales.clone();
    }
}

/// The count `name` of `record`, 0 where it has none, held to a u32.
fn count_of(record: &Record, name: &str) -> u32 {
    let found = record
        .counts
        .iter()
        .filter(|count| count.name == name)
        .map(|count| count.count)
        .sum::<u64>();
    u32::try_from(found).unwrap_or(u32::MAX)
}

/// The values `name` of `record`, none where it has none.
fn values_of<'r>(record: &'r Record, name: &'r str) -> impl Iterator<Item = f64> + 'r {
    record
        .values
        .iter()
        .filter(move |values| values.name == name)
        .flat_map(|values| values.values.iter().filter_map(|value| value.value))
}

/// Records in each of `report`'s estimates of a finger's stress what the
/// simulator simulated of it, as each distinct member of every stage of
/// `simulated` that reads back its stress found it, the records of its
/// session's result (`Member.whole`, `Member.records`): how many members
/// read it back, how many BSIM4 instances they read and how many took a
/// stress, the scales that their delvto shows, and the first of their
/// problems, each naming its member's session as its key names it, the rest
/// counted. A result that can't be read fails it, and the report action.
fn record_read_back(
    report: &mut SpecReport,
    simulated: &[(String, Simulated)],
    stages: &Stages,
) -> Result<(), String> {
    if report.stressed.is_empty() {
        return Ok(());
    }
    let words = |unread: Unread| match unread {
        Unread::Data(why) | Unread::Io(why) => why,
    };
    let mut seen = BTreeSet::new();
    let mut sessions = 0u32;
    let (mut instances, mut fingers) = (0u32, 0u32);
    let mut scales: Vec<f64> = Vec::new();
    let mut problems: Vec<String> = Vec::new();
    for (_, simulation) in simulated {
        let member = simulation.member;
        let Some(whole) = member.whole.as_option() else {
            continue;
        };
        if !seen.insert((member.key.as_str(), member.set.as_str())) {
            continue;
        }
        sessions += 1;
        let session = stages.session(member, false).map_err(words)?;
        for covered in std::iter::once(whole).chain(&member.records) {
            let record = session.record(&covered.record).ok_or_else(|| {
                format!(
                    "the result of {} has no record {}",
                    member.key,
                    ledare_literals::quoted(&covered.record)
                )
            })?;
            if !record.unread.is_empty() {
                return Err(record.unread.clone());
            }
            instances = instances.saturating_add(count_of(record, "instances"));
            fingers = fingers.saturating_add(count_of(record, "fingers"));
            for scale in values_of(record, "scale") {
                if !scales
                    .iter()
                    .any(|found| found.to_bits() == scale.to_bits())
                {
                    scales.push(scale);
                }
            }
            problems.extend(
                record
                    .problems
                    .iter()
                    .map(|problem| format!("session {}: {problem}", member.key)),
            );
        }
    }
    let mut kept: Vec<String> = problems.iter().take(READ_BACK_PROBLEMS).cloned().collect();
    if problems.len() > READ_BACK_PROBLEMS {
        kept.push(format!("and {} more", problems.len() - READ_BACK_PROBLEMS));
    }
    scales.sort_by(f64::total_cmp);
    for chosen in &mut report.stressed {
        chosen.read_back_sessions = sessions;
        chosen.read_back_instances = instances;
        chosen.read_back_fingers = fingers;
        chosen.read_back_scales = scales.clone();
        chosen.read_back_problems = kept.clone();
    }
    Ok(())
}
