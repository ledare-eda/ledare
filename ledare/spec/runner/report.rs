// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's report (`ledare.SpecReport`), of one shard: what only
//! Python makes of the block, which `dut` wrote
//! (`BlockUnderTest.report`); the cap on the
//! supplies that its tests state (`record_supply_cap`); the mismatches of
//! Ledare's choosing that its samples rest on (`record_chosen`); what its
//! sessions simulated and read back of Ledare's estimates of a finger's
//! stress (`record_netlisted_stress`, `record_read_back`); each test's
//! measurements and errors at each of its conditions, the tests in their
//! names' order; and its summaries, the expectation core's (`summarize`). A
//! check of several shards writes a report of each, its cases dealt to them
//! round-robin (`Shard`), which the readers merge in their shards' order
//! (ledare/spec/reading.py).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use buffa::MessageField;
use pdk_rust_proto::ledare::Pdk;
use preparation_rust_proto::ledare::spec::Preparation;
use simulation_rust_proto::ledare::Simulation;
use simulation_rust_proto::ledare::mismatch_cell::Form;
use spec_format::Formulas;
use spec_format::model::{Spec, Test};
use spec_report_rust_proto::ledare::{
    CappedTest, ChosenMismatch, LeftToLayout, SpecReport, TestError,
};

use crate::BlockUnderTest;
use crate::conditions::{SUPPLY_CLASS, above_cap, resolve, supply_cap, value_in};
use crate::evaluation::Evaluation;
use crate::figures::Extracted;
use crate::plan::{Tests, checked};
use crate::readback::{self, Checked, Coefficients};
use crate::results::{Results, Unread};
use crate::scope::Messages;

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

    /// Of `names`, every case's of a check, each once, those of this shard:
    /// dealt round-robin in the names' order, so that each is in one
    /// shard.
    fn dealt<'n>(self, names: &[&'n str]) -> Result<BTreeSet<&'n str>, String> {
        if self.count < 1 || self.index >= self.count {
            return Err(format!("no shard {} of {}", self.index, self.count));
        }
        let mut sorted = names.to_vec();
        sorted.sort_unstable();
        Ok(sorted
            .into_iter()
            .enumerate()
            .filter(|(position, _)| *position % self.count as usize == self.index as usize)
            .map(|(_, name)| name)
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

/// `check`'s report, its sessions' read-backs read from `results` and held
/// to `cells`; or why it can't be written, which fails the report action:
/// a target that leaves the spec no test, a result that can't be read, or
/// a report that can't be summarized.
pub fn report(
    check: &Check,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
) -> Result<SpecReport, String> {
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
    let mut conditions = Vec::new();
    for test in &tests {
        let expanded = formulas.expanded(&test.conditions, &test.added, check.spec_file)?;
        conditions.push(resolve(&expanded, pdk)?);
    }
    let mut names: Vec<String> = block.cases.iter().map(|case| case.name.clone()).collect();
    for (test, resolved) in tests.iter().zip(&conditions) {
        names.extend((0..resolved.len()).map(|index| case_name(class, &test.name, index)));
    }
    let named: Vec<&str> = names.iter().map(String::as_str).collect();
    let dealt = check.shard.dealt(&named)?;
    // The errors that the block's cases recorded, of those of this shard.
    let kept: BTreeSet<&str> = block
        .cases
        .iter()
        .filter(|case| dealt.contains(case.name.as_str()))
        .map(|case| case.test.as_str())
        .collect();
    report
        .errors
        .retain(|error| kept.contains(error.test.as_str()));
    record_supply_cap(&mut report, pdk, &tests, &formulas, check.spec_file)?;
    record_chosen(
        &mut report,
        pdk,
        &block.simulation,
        check.plan,
        &block.mismatches,
    )?;
    record_netlisted_stress(&mut report, check.plan);
    record_read_back(&mut report, check.plan, results, cells)?;
    let evaluation = Evaluation {
        spec_file: check.spec_file,
        formulas: &formulas,
        messages: check.messages,
        block,
        extracted: check.extracted,
    };
    for (test, resolved) in tests.into_iter().zip(&conditions) {
        for (index, condition) in resolved.iter().enumerate() {
            if !dealt.contains(case_name(class, &test.name, index).as_str()) {
                continue;
            }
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
    }
    reports::summaries::summarize(&mut report).map_err(|error| error.to_string())?;
    Ok(report)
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
        let stated = above_cap(
            &formulas.expanded(&test.conditions, &test.added, file)?,
            &cap,
        );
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

/// Records in `report` the mismatches of Ledare's choosing that the Monte
/// Carlo tests of `plan` rest on, as its sessions say what their netlists
/// have: each of `mismatches`, the estimates
/// that the check loaded, sorted by name, as `dut` wrote their records,
/// that a sample dealt, or that the block declines or overrides though no
/// sample has a unit of it; then each cell whose mismatch the copy of the
/// models adds, by cell, as `simulation`, the PDK's simulator's
/// configuration, lists it; each with the tests whose samples have one, as
/// a report names them, `test_<name>`, where the plan's ids name the spec's
/// tests.
pub(crate) fn record_chosen(
    report: &mut SpecReport,
    pdk: &Pdk,
    simulation: &Simulation,
    plan: &Preparation,
    mismatches: &[ChosenMismatch],
) -> Result<(), String> {
    let mut by_estimate: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    let mut by_added: BTreeMap<&str, BTreeSet<String>> = BTreeMap::new();
    for invocation in &plan.invocations {
        let test = format!(
            "test_{}",
            invocation.id.split('/').next().unwrap_or_default()
        );
        for session in &invocation.sessions {
            for name in &session.estimates {
                by_estimate.entry(name).or_default().insert(test.clone());
            }
            for cell in &session.added {
                by_added.entry(cell).or_default().insert(test.clone());
            }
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
    let mut added = BTreeMap::new();
    for cell in &simulation.mismatch_cells {
        if let Some(Form::Added(found)) = &cell.form {
            added.insert(cell.cell.as_str(), found);
        }
    }
    for (cell, tests) in &by_added {
        let found = added.get(cell).ok_or_else(|| {
            format!(
                "{}'s simulator's configuration adds no mismatch of {cell}",
                pdk.name
            )
        })?;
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
/// sessions of `plan` simulated of it, at every stage: how many distinct
/// sessions simulate an extracted MOSFET instance, how many such instances
/// they have, how many of them carry a scale, and the scales that they
/// carry.
fn record_netlisted_stress(report: &mut SpecReport, plan: &Preparation) {
    let mut seen = BTreeSet::new();
    let (mut sessions, mut instances, mut scaled) = (0u32, 0u32, 0u32);
    let mut scales: Vec<f64> = Vec::new();
    for invocation in &plan.invocations {
        for session in &invocation.stressed {
            if !seen.insert((session.digest.as_str(), session.mismatch_models)) {
                continue;
            }
            sessions += 1;
            for module in &session.modules {
                instances += module.instances;
                scaled += module.scaled;
                scales.extend(&module.scales);
            }
        }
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

/// Records in each of `report`'s estimates of a finger's stress what
/// ngspice simulated of it, as each distinct session of every stage of
/// `plan` that has an extracted MOSFET instance read it back, held to
/// `cells` at the scale that its netlist carries: how many sessions read
/// it back, how many BSIM4
/// instances they read and how many took a stress, the scales that their
/// delvto shows, and the first of their problems, each naming its session,
/// the rest counted. A result that can't be read fails it, and the report
/// action.
fn record_read_back(
    report: &mut SpecReport,
    plan: &Preparation,
    results: &mut Results,
    cells: &BTreeMap<String, Coefficients>,
) -> Result<(), String> {
    if report.stressed.is_empty() {
        return Ok(());
    }
    let mut seen = BTreeSet::new();
    let mut sessions = 0u32;
    let mut found = Checked::default();
    for invocation in &plan.invocations {
        for session in &invocation.stressed {
            if session.read_back.is_empty()
                || !seen.insert((session.digest.as_str(), session.mismatch_models))
            {
                continue;
            }
            sessions += 1;
            let words = |unread: Unread| match unread {
                Unread::Data(why) | Unread::Io(why) => why,
            };
            let result = results
                .result(&session.digest, session.mismatch_models)
                .map_err(words)?;
            let names = result.names().map_err(words)?;
            let scales: Vec<f64> = session
                .modules
                .iter()
                .flat_map(|module| module.scales.iter().copied())
                .collect();
            let mut checked = readback::checked(
                &result.texts(),
                &session.read_back,
                &readback::seeds(names.iter()),
                session.mismatch_models,
                &scales,
                cells,
                Some(session.mosfets),
                Some(session.fingers),
            )?;
            for problem in &mut checked.problems {
                *problem = format!("session {}: {problem}", session.digest);
            }
            found.add(checked);
        }
    }
    let mut kept: Vec<String> = found
        .problems
        .iter()
        .take(READ_BACK_PROBLEMS)
        .cloned()
        .collect();
    if found.problems.len() > READ_BACK_PROBLEMS {
        kept.push(format!(
            "and {} more",
            found.problems.len() - READ_BACK_PROBLEMS
        ));
    }
    let mut scales = found.scales.clone();
    scales.sort_by(f64::total_cmp);
    let count = |n: usize| u32::try_from(n).unwrap_or(u32::MAX);
    for chosen in &mut report.stressed {
        chosen.read_back_sessions = sessions;
        chosen.read_back_instances = count(found.instances);
        chosen.read_back_fingers = count(found.fingers);
        chosen.read_back_scales = scales.clone();
        chosen.read_back_problems = kept.clone();
    }
    Ok(())
}
