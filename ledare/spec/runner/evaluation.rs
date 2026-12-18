// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec's tests evaluated at their conditions, as a Python spec's test
//! methods stated their expectations (spec.py's `expect`), natively, through
//! the expectation core (decisions/specs.md, "The expectation core is the
//! crate `expectations`, ..."): each value and limit an expression of the
//! format, typed again in the units of its names' values and evaluated by
//! the quantity crate, as a bench's are (`scope`); a measure's figures read
//! from its calls' extractions, by their ids (`figures`); a population's
//! statistics, Monte Carlo samples' standard deviation and mean with their
//! confidence bounds, and the gradients' cases' sensitivities, from its
//! figures, as spec.py's `sigma`, `mean` and `gradient_sensitivity` computed
//! them, each of what its argument reads of each sample or case, a figure
//! or an expression of figures, as a Python spec's comprehension read its
//! samples; and each expectation recorded as the measurement of its value
//! nearest failing its limit, with its test, its condition and what its
//! limit holds, as spec.py's `_recorded` recorded it.
//!
//! A test at a condition records its measurements in its expectations'
//! order. A call of it that has no extraction fails the condition before any
//! expectation; otherwise every condition-level expectation is evaluated on
//! its own: one that can't be evaluated or recorded, as of a figure that its
//! type left unset, records an error naming its label and position while the
//! later expectations still evaluate.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};

use bounds::arithmetic::{self, Operand, Step};
use buffa::{EnumValue, Enumeration, MessageField};
use expectations::estimates::{Estimate, Refusal};
use expectations::gradients::{COUNT, sensitivity};
use expectations::recording::{Band, Expectation as Stated};
use expectations::several::{
    self, Bound, Checked, Each, Every, Expectations, Fault, Offered, PerKey, Stated as Several,
};
use expectations::statistics::{
    builtin_sum, geometric_mean, geometric_sigma, mean, samples, sigma,
};
use expectations::values::Given;
use holds_rust_proto::ledare::Holds;
use measurement_rust_proto::ledare::{
    CollectionReduction, Condition as RecordedCondition, ConditionMember, ConditionReduction,
    Group, Measurement, NamedQuantity, ReductionKind,
};
use quantity::evaluator::{
    Expr, Node, Value, check, evaluate, evaluate_allowing_nonfinite, is_level_of_zero,
};
use quantity_from_python::Location;
use quantity_rust_proto::ledare::Quantity;
use spec_format::axes::{self, TestAxes};
use spec_format::estimates::number;
use spec_format::model::{
    AxisNames, Derived, Expectation, Expression, Place, Test, Tolerance, expectation, measure,
};
use spec_format::ratios::{GREATEST_TO_LEAST_RATIO, RatioOf, spread_refusal};
use spec_format::{Converted, Formulas, LAYOUT, Read, Statistic, TypedLimits, Values};

use crate::BlockUnderTest;
use crate::conditions::{Condition, gradients};
use crate::figures::Extracted;
use crate::groups::Points;
use crate::plan::{effective_samples, is_extracted};
use crate::scope::{Crossing, Messages, Scope, placed, value_in};

/// A value of an expression: a number, as a Python spec read a float, a
/// quantity, or a statistic of a Monte Carlo population (`Estimate`);
/// spec_format's `estimates` says which an operand is. An expectation holds
/// a number as a quantity in `1`.
#[derive(Clone, Debug, PartialEq)]
pub enum Figure {
    Number(f64),
    Quantity(Value),
    Estimate(Estimate),
}

impl Figure {
    /// It as a quantity, a number in `1`; none of an estimate.
    fn quantity(&self) -> Option<Quantity> {
        match self {
            Figure::Number(number) => Some(quantity(&Value::new(*number, "1"))),
            Figure::Quantity(value) => Some(quantity(value)),
            Figure::Estimate(_) => None,
        }
    }
}

/// One error that a test recorded: its message, and, where a specific
/// expectation failed to evaluate or record, its label as the spec writes it
/// and its position among the test's expectations (`TestError.label`,
/// `TestError.expectation`). Condition-wide errors (a refused extraction or
/// "made no expectations") leave `label` empty and `expectation` unset.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedError {
    pub message: String,
    pub label: String,
    pub expectation: Option<usize>,
}

/// What a test at a condition, or a group of them, recorded: its
/// measurements, and each error where it failed.
#[derive(Debug, Default, PartialEq)]
pub struct Recorded {
    pub measurements: Vec<Measurement>,
    pub errors: Vec<RecordedError>,
}

/// What a spec's tests read beside their measures' extractions: the spec's
/// file, as an error names it, its formulas, the block's messages and what
/// its Python wrote of it; and the unit that the checker types each
/// expectation's limit in, which its measurements record
/// (`Measurement.typed_unit`; decisions/specs.md, "A label is recorded in
/// one unit, ..."), none of a spec that no checker typed (`UNTYPED`).
pub struct Evaluation<'a> {
    pub spec_file: &'a str,
    pub formulas: &'a Formulas,
    pub messages: &'a Messages,
    pub block: &'a BlockUnderTest,
    pub extracted: &'a Extracted,
    pub typed: &'a TypedLimits,
}

/// The typed units of a spec that no checker typed.
pub static UNTYPED: TypedLimits = BTreeMap::new();

/// A quantity of `value`, as a measurement's figure crosses to the
/// expectation core.
fn quantity(value: &Value) -> Quantity {
    Quantity {
        value: Some(value.value),
        unit: Some(value.unit.clone()),
        ..Default::default()
    }
}

/// The calls of `test`'s measure `found` at its condition `index`,
/// `condition`: its one call, or one a sample or case of its population, by
/// their ids, as the plan made them (`plan::Planner::measure`).
fn ids(
    test: &Test,
    index: usize,
    condition: &Condition,
    found: &spec_format::model::Measure,
    block: &BlockUnderTest,
) -> Vec<String> {
    let extracted = is_extracted(block);
    let pdk_name = block
        .pdk
        .as_option()
        .map(|p| p.name.as_str())
        .unwrap_or_default();
    let count = match &found.population {
        Some(measure::Population::MonteCarlo(population)) => {
            effective_samples(test, found, extracted, pdk_name).unwrap_or(population.samples)
                as usize
        }
        Some(measure::Population::Gradients(_)) => gradients(condition).len(),
        None => 1,
    };
    (0..count)
        .map(|sample| format!("{}/{index}/{}/{sample}", test.name, found.name))
        .collect()
}

/// Per-condition cache of lazily evaluated `Test.derived` entries, reused
/// across repeated reads of the same condition (such as across Monte Carlo
/// samples when the verification view computes sample figures).
pub struct DerivedCache(Vec<Option<Result<Figure, String>>>);

impl DerivedCache {
    /// An empty cache for a test with `len` derived entries.
    pub fn new(len: usize) -> Self {
        Self(vec![None; len])
    }
}

impl Evaluation<'_> {
    /// `test` at its condition `index`, `condition`, whose supply is `vdd`:
    /// its measurements, each with the test, `test_<name>`, as a Python
    /// spec's method is named, and the condition as a report records it,
    /// and its errors, one per expectation that failed (or a single
    /// condition-wide error where a call failed extraction or the test
    /// recorded neither measurements nor errors).
    pub fn test(&self, test: &Test, index: usize, condition: &Condition, vdd: f64) -> Recorded {
        self.test_inner(test, index, condition, vdd).0
    }

    /// Evaluates `test.derived[derived_index]` at condition `index`
    /// (`condition`, `vdd`) lazily with the runner's own semantics (including
    /// gradient sensitivities, collection reductions, formulas, and
    /// non-population measures), caching it and every earlier derived entry it
    /// reads in `cache` for reuse across reads at the same condition.
    pub fn derived(
        &self,
        test: &Test,
        index: usize,
        condition: &Condition,
        vdd: f64,
        derived_index: usize,
        cache: &mut DerivedCache,
    ) -> Result<Figure, String> {
        if let Some(cached) = cache.0.get(derived_index).and_then(|slot| slot.as_ref()) {
            return cached.clone();
        }
        let none = BTreeMap::new();
        let formulas = Values::new(self.formulas, self.spec_file);
        let scope = Scope {
            messages: self.messages,
            condition,
            vdd,
            local: &none,
            formulas: &formulas,
            block: Some(self.block),
        };
        let at = Reading {
            evaluation: self,
            test,
            index,
            condition,
            scope: &scope,
            derived: RefCell::new(std::mem::take(&mut cache.0)),
            derived_evaluations: RefCell::new(vec![0; test.derived.len()]),
            collections: RefCell::new(vec![None; test.derived.len()]),
            derived_reads: RefCell::new(vec![Vec::new(); test.derived.len()]),
            grouped: None,
            sample: None,
        };
        let result = at.derived_get(derived_index);
        cache.0 = at.derived.into_inner();
        result
    }

    /// `test`'s expectation `stated`, which reads a reduction over
    /// conditions, at the group of its conditions `conditions`, by their
    /// indices, alike in the axes that the expectation keeps, `kept`, of
    /// `grouping`, the test's: its measurements, each with the test and the
    /// group's condition, of `kept` alone, and the group's record
    /// (`Measurement.group`); and its error, where it failed. What it reads
    /// beside its reductions it reads at the group's first condition; a
    /// reduction over conditions reads its members' at the first condition
    /// of each, and an earlier reduction at the group of it that the member
    /// is of.
    pub fn group(
        &self,
        test: &Test,
        index: usize,
        stated: &Expectation,
        kept: &[String],
        conditions: &[usize],
        grouping: &Grouping,
    ) -> Recorded {
        let case = GroupCase::new(grouping);
        let first = conditions[0];
        let condition = &grouping.conditions[first];
        let vdd = grouping.vdds[first];
        let found = self.reading(test, first, condition, vdd, Some(&case), None, |at| {
            at.expectation(stated)
        });
        let (measurements, stopped) = match found {
            Ok(measurements) => (measurements, None),
            Err(Stopped { recorded, why }) => (recorded, Some(why)),
        };
        let records = case.records.into_inner();
        // What the expectation reads beside its keys' own values, its
        // bounds among them, and what each key's value of each({...}) reads.
        let beside = case
            .reads
            .into_inner()
            .into_iter()
            .next()
            .unwrap_or_default();
        let keyed = case.keyed.into_inner();
        let group = Group {
            kept: kept.to_vec(),
            conditions: conditions.iter().map(|&index| index_of(index)).collect(),
            expectation: index_of(index),
            ..Default::default()
        };
        let recorded_condition = group_condition(condition, vdd, &grouping.points.axes, kept);
        let mut recorded = Recorded::default();
        for mut measurement in measurements {
            measurement.test = format!("test_{}", test.name);
            measurement.condition = MessageField::some(recorded_condition.clone());
            let mut of = group.clone();
            // Of each(...), its member's key, which its label has in its
            // `{}`, once: of a dict that it writes, or of the collection's
            // keys that only the run knows.
            if stated.each
                && let Some((before, after)) = stated.label.split_once("{}")
                && let Some(key) = measurement
                    .label
                    .strip_prefix(before)
                    .and_then(|rest| rest.strip_suffix(after))
            {
                of.key = key.to_owned();
            }
            // Its records: of a key of each({...}), those that its value and
            // the bounds read; of any other, every one that it reads.
            of.reductions = match keyed.iter().find(|(key, _)| *key == of.key) {
                Some((_, read)) => read_by(&records, beside.iter().chain(read)),
                None => records.clone(),
            };
            measurement.group = MessageField::some(of);
            recorded.measurements.push(measurement);
        }
        if let Some(why) = stopped {
            recorded.errors.push(RecordedError {
                message: why,
                label: stated.label.clone(),
                expectation: Some(index),
            });
        }
        recorded
    }

    /// The figures of each Monte Carlo sample or gradient case, in their
    /// order, that `read`, a statistic that an expression of `test` reads,
    /// is computed from at `at`, as the run computes it there
    /// (`Reading::statistic`, which takes them of the same function): of
    /// its argument at each sample's call, and of a derived value of each
    /// sample, its reduction over the group's conditions of that sample, the
    /// samples paired by their numbers; a literal formula read as its
    /// literal, as the run reads a statistic in an expression. Or why there
    /// are none, as this reading says it, at the statistic's place: a
    /// sample that the pool extracted no result of, a member of a group
    /// that gives no value or no finite one at a sample. Those are this
    /// reading's words, not a record's: a case of the run may stop before
    /// it reads the statistic, as `test` does at a call that failed, and
    /// record other words. A reader that shows a statistic's samples takes them
    /// here, so that it shows those that the run computed it from
    /// (decisions/specs.md, "The verification view draws a statistic's
    /// samples that the run computed it from, ...").
    pub fn samples(
        &self,
        test: &Test,
        at: SampledAt<'_>,
        read: &Read,
    ) -> Result<Vec<Quantity>, String> {
        match at {
            SampledAt::Condition {
                index,
                condition,
                vdd,
            } => self.reading(test, index, condition, vdd, None, None, |reading| {
                reading.sampled(read)
            }),
            SampledAt::Group {
                conditions,
                grouping,
            } => {
                let Some(&first) = conditions.first() else {
                    return Err(format!(
                        "{}: a group of no conditions has no samples",
                        self.spec_file
                    ));
                };
                let case = GroupCase::new(grouping);
                self.reading(
                    test,
                    first,
                    &grouping.conditions[first],
                    grouping.vdds[first],
                    Some(&case),
                    None,
                    |reading| reading.sampled(read),
                )
            }
        }
    }

    /// What `read` gives of `test` at its condition `index`, `condition`,
    /// whose supply is `vdd`, of the group case `grouped`, if any, and of
    /// its populations' Monte Carlo sample `sample`, if any.
    #[allow(clippy::too_many_arguments)]
    fn reading<'r, R>(
        &'r self,
        test: &'r Test,
        index: usize,
        condition: &'r Condition,
        vdd: f64,
        grouped: Option<&'r GroupCase<'r>>,
        sample: Option<usize>,
        read: impl FnOnce(&Reading) -> R,
    ) -> R {
        let none = BTreeMap::new();
        let formulas = Values::new(self.formulas, self.spec_file);
        let scope = Scope {
            messages: self.messages,
            condition,
            vdd,
            local: &none,
            formulas: &formulas,
            block: Some(self.block),
        };
        let at = Reading {
            evaluation: self,
            test,
            index,
            condition,
            scope: &scope,
            derived: RefCell::new(vec![None; test.derived.len()]),
            derived_evaluations: RefCell::new(vec![0; test.derived.len()]),
            collections: RefCell::new(vec![None; test.derived.len()]),
            derived_reads: RefCell::new(vec![Vec::new(); test.derived.len()]),
            grouped,
            sample,
        };
        read(&at)
    }

    #[cfg(test)]
    pub(crate) fn test_counting_derived(
        &self,
        test: &Test,
        index: usize,
        condition: &Condition,
        vdd: f64,
    ) -> (Recorded, Vec<usize>) {
        self.test_inner(test, index, condition, vdd)
    }

    fn test_inner(
        &self,
        test: &Test,
        index: usize,
        condition: &Condition,
        vdd: f64,
    ) -> (Recorded, Vec<usize>) {
        let mut recorded = Recorded::default();
        let empty_counts = vec![0; test.derived.len()];
        for found in &test.measures {
            for id in ids(test, index, condition, found, self.block) {
                if let Some(why) = self.extracted.refusal(&id) {
                    recorded.errors.push(RecordedError {
                        message: format!("{id}: {why}"),
                        label: String::new(),
                        expectation: None,
                    });
                    return (recorded, empty_counts);
                }
            }
        }
        let none = BTreeMap::new();
        // The spec's formulas at the condition, each evaluated once, when
        // an expectation first reads it.
        let formulas = Values::new(self.formulas, self.spec_file);
        let scope = Scope {
            messages: self.messages,
            condition,
            vdd,
            local: &none,
            formulas: &formulas,
            block: Some(self.block),
        };
        let at = Reading {
            evaluation: self,
            test,
            index,
            condition,
            scope: &scope,
            derived: RefCell::new(vec![None; test.derived.len()]),
            derived_evaluations: RefCell::new(vec![0; test.derived.len()]),
            collections: RefCell::new(vec![None; test.derived.len()]),
            derived_reads: RefCell::new(vec![Vec::new(); test.derived.len()]),
            grouped: None,
            sample: None,
        };
        for (position, stated) in test.expectations.iter().enumerate() {
            // An expectation that reads a reduction over conditions is held
            // at its groups, in cases of their own (`group`).
            if axes::reads_over_conditions(test, stated) {
                continue;
            }
            let (measurements, stopped) = match at.expectation(stated) {
                Ok(measurements) => (measurements, None),
                Err(Stopped { recorded, why }) => (recorded, Some(why)),
            };
            for mut measurement in measurements {
                measurement.test = format!("test_{}", test.name);
                measurement.condition = MessageField::some(condition.recorded(vdd));
                recorded.measurements.push(measurement);
            }
            if let Some(why) = stopped {
                recorded.errors.push(RecordedError {
                    message: why,
                    label: stated.label.clone(),
                    expectation: Some(position),
                });
            }
        }
        if recorded.measurements.is_empty() && recorded.errors.is_empty() {
            recorded.errors.push(RecordedError {
                message: "made no expectations".to_string(),
                label: String::new(),
                expectation: None,
            });
        }
        (recorded, at.derived_evaluations.into_inner())
    }
}

/// Why an expectation stopped, and the measurements that it recorded
/// before, which its report keeps: as a Python test's recording kept what
/// `expect` recorded before it raised, as of `each`'s keys before the one
/// whose record raised (spec.py, `_all_recorded`).
struct Stopped {
    recorded: Vec<Measurement>,
    why: String,
}

impl From<String> for Stopped {
    /// Of an expectation that stopped before it recorded anything.
    fn from(why: String) -> Self {
        Stopped {
            recorded: Vec::new(),
            why,
        }
    }
}

/// What an expectation or derived value of `test` reads at its condition
/// `index`.
struct Reading<'a> {
    evaluation: &'a Evaluation<'a>,
    test: &'a Test,
    index: usize,
    condition: &'a Condition,
    scope: &'a Scope<'a>,
    /// Each derived value of `test`, evaluated at most once when first read
    /// at this condition, indexed by its position in `test.derived`.
    derived: RefCell<Vec<Option<Result<Figure, String>>>>,
    /// Number of times each derived entry was evaluated at this condition.
    derived_evaluations: RefCell<Vec<usize>>,
    /// Of each derived value that reduces a collection, the member or
    /// members that set it at this condition, once evaluated, which a member
    /// of a reduction over conditions that reads it alone records.
    collections: RefCell<Vec<Option<CollectionReduction>>>,
    /// Of each derived value of `test` once evaluated at this condition,
    /// the records of the group case's reductions over conditions that it
    /// read, itself or through the derived values that it read, which each
    /// read of it reads again, as a cached value reads nothing.
    derived_reads: RefCell<Vec<Vec<usize>>>,
    /// Of a group case, its reductions over conditions as they are read;
    /// none at a condition's case.
    grouped: Option<&'a GroupCase<'a>>,
    /// Of a statistic's reading of a derived value of each sample, the
    /// sample whose figures its populations' reads give, paired by its
    /// number across the conditions (proposals/done/spec_reductions.md, step
    /// 6); none elsewhere, where a population is read through a statistic.
    sample: Option<usize>,
}

/// What a test's group cases read beside a condition's: its resolved
/// conditions, each's supply, in V, and their points of its axes
/// (`groups::Points`).
pub struct Grouping<'a> {
    pub conditions: &'a [Condition],
    pub vdds: &'a [f64],
    pub points: &'a Points,
}

/// Where a statistic's samples are read (`Evaluation::samples`): at one of
/// its test's conditions, its index, the condition and its supply, in V,
/// as the condition's case reads them; or at the group of its test's
/// conditions `conditions`, by their indices, of `grouping`, as the group's
/// case reads them, at its first condition (`Evaluation::group`).
pub enum SampledAt<'a> {
    Condition {
        index: usize,
        condition: &'a Condition,
        vdd: f64,
    },
    Group {
        conditions: &'a [usize],
        grouping: &'a Grouping<'a>,
    },
}

/// A group case's reductions over conditions, as its expectation reads
/// them: each group of each once, of each sample once of a reduction of
/// each sample, by the reduction, its derived value's index or none of the
/// expectation's own value, and the group's first condition; their records
/// in the order that they are first read, each before those that its
/// members read, one a group of a reduction of each sample, by the
/// reduction and the group (`sampled`); and the records that each
/// evaluation under way reads, the innermost last.
struct GroupCase<'a> {
    grouping: &'a Grouping<'a>,
    records: RefCell<Vec<ConditionReduction>>,
    found: RefCell<BTreeMap<ReductionAt, Reduced>>,
    sampled: RefCell<BTreeMap<(Option<usize>, usize), usize>>,
    reads: RefCell<Vec<Vec<usize>>>,
    /// Of each({...}), the records that each key's value reads itself, by
    /// its key, in its order.
    keyed: RefCell<Vec<(String, Vec<usize>)>>,
}

/// A reduction over conditions at one of its groups: its derived value's
/// index, none of an expectation's own value, its group's first condition,
/// and of a reduction of each sample the sample.
type ReductionAt = (Option<usize>, usize, Option<usize>);

/// A reduction's figure and its record's position, or why it has none.
type Reduced = Result<(Figure, usize), String>;

impl<'a> GroupCase<'a> {
    /// A case of `grouping`'s, which has read nothing yet.
    fn new(grouping: &'a Grouping<'a>) -> Self {
        GroupCase {
            grouping,
            records: RefCell::new(Vec::new()),
            found: RefCell::new(BTreeMap::new()),
            sampled: RefCell::new(BTreeMap::new()),
            reads: RefCell::new(vec![Vec::new()]),
            keyed: RefCell::new(Vec::new()),
        }
    }

    /// That the evaluation under way reads the record at `record`, once.
    fn read(&self, record: usize) {
        if let Some(top) = self.reads.borrow_mut().last_mut()
            && !top.contains(&record)
        {
            top.push(record);
        }
    }
}

impl Reading<'_> {
    fn file(&self) -> &str {
        self.evaluation.spec_file
    }

    /// `message` at `place` in the spec's file.
    fn at_place(&self, place: &Place, message: &str) -> String {
        match spec_format::At::of(place) {
            Some(at) => format!("{}:{}:{}: {message}", self.file(), at.line, at.column),
            None => format!("{}: {message}", self.file()),
        }
    }

    /// `message` at `expectation`'s place in the spec's file.
    fn at(&self, expectation: &Expectation, message: &str) -> String {
        self.at_place(&expectation.place, message)
    }

    /// The derived value at `index`, evaluating it and any uncached earlier
    /// derived values it reads, each once in written order without recursing
    /// across derived values.
    fn derived_get(&self, index: usize) -> Result<Figure, String> {
        if let Some(cached) = self.derived.borrow()[index].clone() {
            self.read_again(index);
            return cached;
        }
        let mut needed = BTreeSet::new();
        let mut stack = vec![index];
        while let Some(next) = stack.pop() {
            if self.derived.borrow()[next].is_some() || !needed.insert(next) {
                continue;
            }
            // A reduction over conditions reads its argument at its
            // members' conditions, not at this one.
            if self.test.derived[next].over.is_set() {
                continue;
            }
            if let Some(expr) = self.test.derived[next].value.as_option()
                && let Ok(converted) = spec_format::tree(expr, true)
            {
                for (path, _) in converted.names() {
                    if let [root] = path
                        && !self.test.measures.iter().any(|m| m.name == *root)
                        && let Some(dep) = self.test.derived[..next]
                            .iter()
                            .position(|d| d.name == *root)
                        // A value of each sample is read of each sample,
                        // by its statistic (`statistic`).
                        && (self.sample.is_some()
                            || each_sample(self.test, &self.test.derived[dep]).is_none())
                    {
                        stack.push(dep);
                    }
                }
            }
        }
        for next in needed {
            self.derived_evaluations.borrow_mut()[next] += 1;
            // The records that it reads, kept for each read of it.
            if let Some(case) = self.grouped {
                case.reads.borrow_mut().push(Vec::new());
            }
            let value = self.eval_derived(next);
            if let Some(case) = self.grouped {
                self.derived_reads.borrow_mut()[next] =
                    case.reads.borrow_mut().pop().unwrap_or_default();
            }
            self.derived.borrow_mut()[next] = Some(value);
        }
        self.read_again(index);
        self.derived.borrow()[index]
            .clone()
            .expect("derived value was just evaluated")
    }

    /// That the evaluation under way reads the records that the derived
    /// value of `index` read when it was evaluated, as each consumer of it
    /// does, a key's value of each({...}) and a bound alike.
    fn read_again(&self, index: usize) {
        if let Some(case) = self.grouped {
            for &record in &self.derived_reads.borrow()[index] {
                case.read(record);
            }
        }
    }

    /// Evaluates `self.test.derived[index]`, assuming every earlier derived
    /// value it reads is already cached in `self.derived`.
    fn eval_derived(&self, index: usize) -> Result<Figure, String> {
        let entry = &self.test.derived[index];
        let Some(expr) = entry.value.as_option() else {
            return Err(self.at_place(
                &entry.place,
                &format!("derived value {} has no value", entry.name),
            ));
        };
        let reductions = usize::from(entry.sum)
            + usize::from(entry.greatest)
            + usize::from(entry.least)
            + usize::from(entry.peak_to_peak)
            + usize::from(entry.greatest_to_least_ratio);
        if reductions > 1 {
            return Err(self.at_place(
                &entry.place,
                &format!(
                    "derived value {} takes at most one collection reduction",
                    entry.name
                ),
            ));
        }
        if let Some(over) = entry.over.as_option()
            && let Some((kind, word)) = derived_collection_reduction(entry)
        {
            self.over_conditions(
                &entry.place,
                expr,
                kind,
                word,
                over,
                entry.per.as_option(),
                Some(index),
            )
        } else if entry.sum {
            self.sum_of(&entry.place, expr, index)
        } else if let Some((kind, word)) = derived_collection_reduction(entry) {
            // Its members that set it, which a member of a reduction over
            // conditions that reads it alone records.
            self.reduce_of(&entry.place, expr, kind, word, index)
                .map(|(figure, record)| {
                    self.collections.borrow_mut()[index] = Some(record);
                    figure
                })
        } else {
            self.figure_with(expr, index)
        }
    }

    /// Replaces every non-shadowed literal spec formula in `converted` with
    /// its literal node.
    fn inline_literals(&self, converted: &mut Converted) {
        self.literals_in_place(&mut converted.tree);
        for read in &mut converted.statistics {
            self.literals_in_place(&mut read.argument);
        }
    }

    /// Replaces every non-shadowed literal spec formula in `tree` with its
    /// literal node.
    fn literals_in_place(&self, tree: &mut Expr<Location>) {
        let visible = |name: &str| {
            !self.test.measures.iter().any(|m| m.name == name)
                && !self.test.derived.iter().any(|d| d.name == name)
        };
        self.evaluation.formulas.in_place(tree, &visible);
    }

    /// The figures of each sample that `read`, as an expression of the
    /// test states it, is computed from, its literal formulas read as their
    /// literals, as `figure_with` reads a statistic (`Evaluation::samples`).
    fn sampled(&self, read: &Read) -> Result<Vec<Quantity>, String> {
        let mut read = read.clone();
        self.literals_in_place(&mut read.argument);
        self.sample_figures(&read, self.test.derived.len())
    }

    /// The measurements that `stated` records: its value held to its
    /// limit, each evaluated, the value first, as a Python test states its
    /// value before its limit, one measurement, or one of each key's figure
    /// of a map that its value reads, `each(...)`; or why it can't be, with
    /// what it recorded before.
    fn expectation(&self, stated: &Expectation) -> Result<Vec<Measurement>, Stopped> {
        if matches!(stated.limit, Some(expectation::Limit::IsTrue(_))) {
            return self.condition(stated);
        }
        if stated.each {
            return self.each(stated);
        }
        let at = |why: String| self.at(stated, &why);
        let (expectation, collection_reduction) = if stated.every {
            // Every figure across the collection, one expectation of the
            // one nearest failing, as spec.py's `every` held them.
            let (keys, values) = self.crossed(stated)?;
            let holds = self.holds(stated)?;
            let every = Every::new(Some(keys), 0, values).map_err(|fault| at(fault.to_string()))?;
            let expectation = several::expectation(&stated.label, Several::Every(every), holds)
                .map_err(|fault| at(fault.to_string()))?;
            (expectation, None)
        } else {
            // One figure, the sum of several (`sum(...)`), or a collection
            // reduction (`greatest(...)`, `least(...)`, `peak_to_peak(...)`,
            // `greatest_to_least_ratio(...)`).
            let (figure, record) = if let Some(over) = stated.over.as_option()
                && let Some((kind, word)) = collection_reduction(stated)
            {
                // Its record is the group's (`Measurement.group`).
                let figure = self.over_conditions(
                    &stated.place,
                    &stated.value,
                    kind,
                    word,
                    over,
                    stated.per.as_option(),
                    None,
                )?;
                (figure, None)
            } else if stated.sum {
                (self.sum(stated)?, None)
            } else if let Some((kind, word)) = collection_reduction(stated) {
                let (figure, record) = self.reduce(stated, kind, word)?;
                (figure, Some(record))
            } else {
                (self.figure(&stated.value)?, None)
            };
            let given = given(figure);
            let holds = self.holds(stated)?;
            let expectation =
                Stated::new(&stated.label, false, vec![(String::new(), given)], holds)
                    .map_err(|refusal| at(refusal.to_string()))?;
            (expectation, record)
        };
        let made = match &stated.limit {
            Some(expectation::Limit::IsTrue(_)) => {
                return Err(
                    at("is_true holds conditions, which `condition` records".to_string()).into(),
                );
            }
            Some(expectation::Limit::AtLeast(limit)) => expectation.at_least(&self.limit(limit)?),
            Some(expectation::Limit::AtMost(limit)) => expectation.at_most(&self.limit(limit)?),
            Some(expectation::Limit::Between(range)) => {
                expectation.between(&self.limit(&range.low)?, &self.limit(&range.high)?)
            }
            Some(expectation::Limit::Within(tolerance)) => {
                let (band, by) = band_of(stated, tolerance).map_err(&at)?;
                expectation.within(&self.limit(&tolerance.target)?, band, &self.limit(by)?)
            }
            None => return Err(at(format!("{} states no limit", stated.label)).into()),
        }
        .map_err(|refusal| at(refusal.to_string()))?;
        made.record()
            .map(|mut measurement| {
                if let Some(record) = collection_reduction {
                    measurement.collection_reduction = MessageField::some(record);
                }
                if let Some(typed) = self.typed_unit(stated) {
                    measurement.typed_unit = typed.clone();
                }
                vec![measurement]
            })
            .map_err(|error| at(error.to_string()).into())
    }

    /// The unit that the checker types `stated`'s limit in, one of this
    /// test's expectations; none where no checker typed the spec.
    fn typed_unit(&self, stated: &Expectation) -> Option<&String> {
        let position = self
            .test
            .expectations
            .iter()
            .position(|found| std::ptr::eq(found, stated))?;
        self.evaluation
            .typed
            .get(&(self.test.name.clone(), position))
    }

    /// The measurement that `stated`, `is_true(...)`, records: the condition
    /// that its value, a path of a measure's result to a bool, reads, or of
    /// `worst(...)` every element's of the collection that it reads across,
    /// keyed by its positions or its keys, held true as spec.py's
    /// `expect_true` held them (`several::functional`), 1 or 0 at least 1,
    /// naming the first that is false.
    fn condition(&self, stated: &Expectation) -> Result<Vec<Measurement>, Stopped> {
        let at = |why: String| self.at(stated, &why);
        if stated.sum || collection_reduction(stated).is_some() {
            return Err(at(format!(
                "is_true holds every condition true, worst(...), not {}(...)",
                several_word(stated)
            ))
            .into());
        }
        let converted = self.converted(&stated.value)?;
        let Node::Name(path) = &converted.tree.node else {
            return Err(
                at("is_true reads a path of a measure's result to a bool".to_string()).into(),
            );
        };
        let [root, rest @ ..] = path.as_slice() else {
            return Err(at("is_true reads a path of a measure's result".to_string()).into());
        };
        let id = format!("{}/{}/{root}/0", self.test.name, self.index);
        let extracted = &self.evaluation.extracted;
        let checked = if stated.every {
            let Some(crossing) = extracted.crossing(&id, root, rest).map_err(&at)? else {
                return Err(at(
                    "worst(...) reads across no collection of a measure's result".to_string(),
                )
                .into());
            };
            let mut keys = Vec::with_capacity(crossing.keys.len());
            let mut values = Vec::with_capacity(crossing.keys.len());
            for (key, part) in &crossing.keys {
                let element = crossing.element(rest, part);
                keys.push(key.clone());
                values.push(Offered::Condition(
                    extracted.condition(&id, root, &element).map_err(&at)?,
                ));
            }
            Checked::Every(
                Every::new(Some(keys), 0, values).map_err(|fault| at(fault.to_string()))?,
            )
        } else {
            Checked::One(extracted.condition(&id, root, rest).map_err(&at)?)
        };
        let made =
            several::functional(&stated.label, checked).map_err(|fault| at(fault.to_string()))?;
        made.record()
            .map(|measurement| vec![measurement])
            .map_err(|error| at(error.to_string()).into())
    }

    /// What `holds` names of `stated`'s, a guideline of the PDK's by its
    /// name in `ledare.Holds`, which the checker held it to.
    fn holds(&self, stated: &Expectation) -> Result<EnumValue<Holds>, String> {
        match stated.holds.as_option() {
            None => Ok(EnumValue::from(Holds::HOLDS_UNSPECIFIED)),
            Some(holds) => Holds::from_proto_name(&holds.name)
                .map(EnumValue::from)
                .ok_or_else(|| {
                    self.at(
                        stated,
                        &format!(
                            "{} is no guideline that a limit holds",
                            spec_format::quote(&holds.name)
                        ),
                    )
                }),
        }
    }

    /// The measurements that `stated`, whose value is several figures,
    /// `each(...)`, records: each key's figure held to the limit as a
    /// measurement of its own, labelled by its key in the label's `{}`, in
    /// the keys' order, as spec.py's `each` recorded a mapping
    /// (`several::Expectations`): of a dict written in the file, its
    /// entries' order, as a Python dict keeps the order that a spec builds
    /// it in; of a map of a measure's figures, its keys sorted, as a Python
    /// spec sorted it (`entries`); and where a key's record raises, those
    /// before it, beside why (`Stopped`).
    fn each(&self, stated: &Expectation) -> Result<Vec<Measurement>, Stopped> {
        let at = |why: String| self.at(stated, &why);
        let (keys, values) = if stated.entries.is_empty() {
            let (keys, values) = self.crossed(stated)?;
            (keys, values.into_iter().map(Several::One).collect())
        } else {
            let mut keys = Vec::new();
            let mut values = Vec::new();
            for entry in &stated.entries {
                // Of a group case, the records that this key's value reads.
                if let Some(case) = self.grouped {
                    case.reads.borrow_mut().push(Vec::new());
                }
                let figure = self.figure(&entry.value);
                if let Some(case) = self.grouped {
                    let read = case.reads.borrow_mut().pop().unwrap_or_default();
                    case.keyed.borrow_mut().push((entry.name.clone(), read));
                }
                let given = given(figure?);
                keys.push(entry.name.clone());
                values.push(Several::One(Offered::Given(given)));
            }
            (keys, values)
        };
        let fault = |fault: Fault| at(fault.to_string());
        let each = Each::new(Some(keys), 0, values).map_err(fault)?;
        let expectations =
            Expectations::new(&each, &stated.label, self.holds(stated)?).map_err(fault)?;
        // A bound the same for every key, or each key's own, `each(...)`,
        // of a path across a collection with the value's keys, which the
        // expectation core holds to them.
        let bound = |expression: &Expression| -> Result<PerKey<Bound>, String> {
            if !expression.each {
                return Ok(PerKey::Same(Bound::Quantity(self.limit(expression)?)));
            }
            let (keys, figures) = self.crossing_figures(stated, expression)?;
            let own = keys
                .into_iter()
                .zip(figures)
                .map(|(key, figure)| {
                    let quantity = figure.quantity().ok_or_else(|| {
                        at(format!(
                            "{key}: a limit is a quantity, not a statistic of samples"
                        ))
                    })?;
                    Ok((key, Bound::Quantity(quantity)))
                })
                .collect::<Result<Vec<_>, String>>()?;
            Ok(PerKey::Own(own))
        };
        let made = match &stated.limit {
            Some(expectation::Limit::IsTrue(_)) => {
                return Err(at(
                    "is_true holds every condition true, worst(...), not each(...)'s".to_string(),
                )
                .into());
            }
            Some(expectation::Limit::AtLeast(limit)) => expectations.at_least(&bound(limit)?),
            Some(expectation::Limit::AtMost(limit)) => expectations.at_most(&bound(limit)?),
            Some(expectation::Limit::Between(range)) => {
                expectations.between(&bound(&range.low)?, &bound(&range.high)?)
            }
            Some(expectation::Limit::Within(tolerance)) => {
                let (band, by) = band_of(stated, tolerance).map_err(&at)?;
                expectations.within(&bound(&tolerance.target)?, band, &bound(by)?)
            }
            None => return Err(at(format!("{} states no limit", stated.label)).into()),
        }
        .map_err(fault)?;
        // Each key's measurement recorded in turn, those before a record
        // that raises kept, as spec.py's `_all_recorded` appended each before
        // it recorded the next.
        let mut recorded = Vec::new();
        for made in &made {
            match made.record() {
                Ok(mut measurement) => {
                    if let Some(typed) = self.typed_unit(stated) {
                        measurement.typed_unit = typed.clone();
                    }
                    recorded.push(measurement);
                }
                Err(error) => {
                    return Err(Stopped {
                        recorded,
                        why: at(error.to_string()),
                    });
                }
            }
        }
        Ok(recorded)
    }

    /// The keys and the figures of an expectation's value of several,
    /// `each(...)` or `worst(...)` of an expression with one path of a
    /// measure's result across a collection (`scope::Crossing`), which the
    /// checker held it to: each element's key, in the collection's order,
    /// and the expression's figure with the path read at that element, in
    /// its statistics too, of each sample's or case's, whose keys are
    /// alike, as a Python spec's comprehension over the keys computed each.
    fn crossed(&self, stated: &Expectation) -> Result<(Vec<String>, Vec<Offered>), String> {
        let (keys, figures) = self.crossing_figures(stated, &stated.value)?;
        Ok((
            keys,
            figures
                .into_iter()
                .map(|figure| Offered::Given(given(figure)))
                .collect(),
        ))
    }

    /// The keys and the figures of `expression`, `stated`'s value or a
    /// bound of its limit of each key's own, with one path of a measure's
    /// result across a collection, as `crossed` gives a value's: each
    /// element's key, in the collection's order, and the expression's
    /// figure with the path read at that element, and each dict by key that
    /// it reads at the element's key (`weights`).
    fn crossing_figures(
        &self,
        stated: &Expectation,
        expression: &Expression,
    ) -> Result<(Vec<String>, Vec<Figure>), String> {
        self.crossing_figures_with(
            &stated.place,
            several_word(stated),
            expression,
            false,
            self.test.derived.len(),
        )
    }

    fn crossing_figures_with(
        &self,
        place: &Place,
        word: &str,
        expression: &Expression,
        allow_nonfinite: bool,
        derived_limit: usize,
    ) -> Result<(Vec<String>, Vec<Figure>), String> {
        let at = |why: String| self.at_place(place, &why);
        let mut converted = self.converted(expression)?;
        self.inline_literals(&mut converted);
        let mut found: Option<(Vec<String>, Crossing)> = None;
        for (path, _) in converted.names() {
            let [root, rest @ ..] = path else {
                continue;
            };
            // A sensitive net's coupling by aggressor, of the block's
            // layout, `layout().coupling["ibias"]`.
            if root == LAYOUT {
                if let Some(crossing) = self.scope.layout_crossing(rest).map_err(&at)? {
                    found = Some(self.one_crossing(place, word, found, path, crossing)?);
                }
                continue;
            }
            let Some(measure) = self.test.measures.iter().find(|found| &found.name == root) else {
                continue;
            };
            let ids = match measure.population {
                None => vec![format!("{}/{}/{root}/0", self.test.name, self.index)],
                Some(_) => ids(
                    self.test,
                    self.index,
                    self.condition,
                    measure,
                    self.evaluation.block,
                ),
            };
            let mut crossing: Option<Crossing> = None;
            for id in &ids {
                let of = self
                    .evaluation
                    .extracted
                    .crossing(id, root, rest)
                    .map_err(&at)?;
                match (&crossing, of) {
                    (_, None) => break,
                    (None, Some(of)) => crossing = Some(of),
                    (Some(first), Some(of)) if first.keys != of.keys => {
                        let named = |crossing: &Crossing| {
                            let keys: Vec<&str> =
                                crossing.keys.iter().map(|(key, _)| key.as_str()).collect();
                            keys.join(", ")
                        };
                        return Err(at(format!(
                            "{}: {root}'s samples or cases read across it differ in their keys, {} in the first and {} in {id}",
                            spec_format::shown(path),
                            named(first),
                            named(&of)
                        )));
                    }
                    (Some(_), Some(_)) => {}
                }
            }
            if let Some(crossing) = crossing {
                found = Some(self.one_crossing(place, word, found, path, crossing)?);
            }
        }
        let Some((path, crossing)) = found else {
            return Err(at(
                "the value reads across no collection of a measure's result or of the layout's coupling"
                    .to_string(),
            ));
        };
        let weights = self.weights(place, &converted, &path, &crossing)?;
        let mut keys = Vec::with_capacity(crossing.keys.len());
        let mut values = Vec::with_capacity(crossing.keys.len());
        for (key, part) in &crossing.keys {
            // The crossing's index is of the path after its root, the
            // measure's name.
            let mut element = vec![path[0].clone()];
            element.extend(crossing.element(&path[1..], part));
            let mut one = converted.clone();
            read_at(&mut one.tree, &path, &element);
            for read in &mut one.statistics {
                read_at(&mut read.argument, &path, &element);
            }
            // Each dict by key read at the element's key, its own.
            for name in &weights {
                let whole = [name.clone()];
                let at_key = [name.clone(), spec_format::key_part(key)];
                read_at(&mut one.tree, &whole, &at_key);
                for read in &mut one.statistics {
                    read_at(&mut read.argument, &whole, &at_key);
                }
            }
            keys.push(key.clone());
            values.push(self.figure_of_with(one, allow_nonfinite, derived_limit)?);
        }
        Ok((keys, values))
    }

    /// The dicts by key, formulas of the spec's file, that `converted`, an
    /// expression across the collection of `path` read at `crossing`, reads
    /// by their bare names, sorted, each read at each element's key, its
    /// own: each with exactly the collection's keys, so that a key that
    /// either lacks is refused, both sets named, as a limit of each key's
    /// own is (`PerKey::Own`), and no aggressor that a layout adds, nor a
    /// weight that it loses, passes unweighed.
    fn weights(
        &self,
        place: &Place,
        converted: &Converted,
        path: &[String],
        crossing: &Crossing,
    ) -> Result<Vec<String>, String> {
        let mut weights: Vec<String> = converted
            .names()
            .into_iter()
            .filter_map(|(read, _)| match read {
                [name]
                    if !self.test.measures.iter().any(|m| m.name == *name)
                        && !self.test.derived.iter().any(|d| d.name == *name)
                        && self.scope.formulas.keys(name).is_some() =>
                {
                    Some(name.clone())
                }
                _ => None,
            })
            .collect();
        weights.sort();
        weights.dedup();
        let shown = |keys: &[&str]| {
            let quoted: Vec<String> = keys.iter().map(|key| spec_format::quote(key)).collect();
            format!("[{}]", quoted.join(", "))
        };
        let mut wanted: Vec<&str> = crossing.keys.iter().map(|(key, _)| key.as_str()).collect();
        wanted.sort_unstable();
        for name in &weights {
            let own = self.scope.formulas.keys(name).unwrap_or_default();
            let mut named: Vec<&str> = own.iter().map(String::as_str).collect();
            named.sort_unstable();
            if named != wanted {
                return Err(self.at_place(
                    place,
                    &format!(
                        "{name} weighs each key of {} by its own, and its keys {} aren't the collection's {}",
                        spec_format::shown(path),
                        shown(&named),
                        shown(&wanted)
                    ),
                ));
            }
        }
        Ok(weights)
    }

    /// The crossing of an expression at `place`, `path`'s, `crossing`, where
    /// it read `found` before: one path across one collection, which the
    /// checker held it to.
    fn one_crossing(
        &self,
        place: &Place,
        word: &str,
        found: Option<(Vec<String>, Crossing)>,
        path: &[String],
        crossing: Crossing,
    ) -> Result<(Vec<String>, Crossing), String> {
        match found {
            Some((other, _)) if other.as_slice() != path => Err(self.at_place(
                place,
                &format!(
                    "{word}(...) reads across one collection, and this reads across {} and {}",
                    spec_format::shown(&other),
                    spec_format::shown(path)
                ),
            )),
            _ => Ok((path.to_vec(), crossing)),
        }
    }

    /// The figure of `stated`'s value of the sum of several figures,
    /// `sum(...)`.
    fn sum(&self, stated: &Expectation) -> Result<Figure, String> {
        self.sum_of(&stated.place, &stated.value, self.test.derived.len())
    }

    /// The sum of the figures across a collection in `expression`, at `place`:
    /// each in the first's unit, a number where they are, added in their order
    /// as a Python spec's `sum` added a comprehension's floats (`builtin_sum`);
    /// none of no figures, nor of a statistic of Monte Carlo samples, which the
    /// checker refused.
    fn sum_of(
        &self,
        place: &Place,
        expression: &Expression,
        derived_limit: usize,
    ) -> Result<Figure, String> {
        let at = |why: String| self.at_place(place, &why);
        let (keys, figures) =
            self.crossing_figures_with(place, "sum", expression, false, derived_limit)?;
        let Some(first) = figures.first() else {
            return Err(at(format!(
                "sum(...) adds the figures of {}, which has none",
                expression.text
            )));
        };
        let unit = match first {
            Figure::Number(_) => None,
            Figure::Quantity(value) => Some(value.unit.clone()),
            Figure::Estimate(_) => {
                return Err(at(
                    "sum(...) adds quantities, not statistics of Monte Carlo samples".to_string(),
                ));
            }
        };
        // Values in dB, levels and compound units with a logarithmic part,
        // which no sum takes, in the checker's words.
        if let Some(unit) = &unit {
            bounds::reduction_unit("sum", unit).map_err(|why| at(why.to_string()))?;
        }
        let mut values = Vec::with_capacity(figures.len());
        for (key, figure) in keys.iter().zip(&figures) {
            values.push(match (figure, &unit) {
                (Figure::Number(number), None) => *number,
                (Figure::Quantity(value), Some(unit)) => {
                    // Each member's kind, not the first's alone, as a level
                    // after a linear figure would convert unasked.
                    bounds::reduction_unit("sum", &value.unit).map_err(|why| at(why.to_string()))?;
                    value_in(value, unit, &format!("sum(...)'s figure of {key}")).map_err(&at)?
                }
                _ => {
                    return Err(at(format!(
                        "sum(...) adds figures of one kind, and its figure of {key} is a number or a quantity where the first's isn't"
                    )));
                }
            });
        }
        let total = builtin_sum(&values);
        Ok(match unit {
            None => Figure::Number(total),
            Some(unit) => Figure::Quantity(Value::new(total, &unit)),
        })
    }

    /// The figure and member record of `stated`'s collection reduction
    /// (`greatest(...)`, `least(...)`, `peak_to_peak(...)` or
    /// `greatest_to_least_ratio(...)`).
    fn reduce(
        &self,
        stated: &Expectation,
        kind: ReductionKind,
        word: &str,
    ) -> Result<(Figure, CollectionReduction), String> {
        self.reduce_of(
            &stated.place,
            &stated.value,
            kind,
            word,
            self.test.derived.len(),
        )
    }

    /// The figure and member record of a collection reduction (`greatest(...)`,
    /// `least(...)`, `peak_to_peak(...)` or `greatest_to_least_ratio(...)`)
    /// over `expression`, at `place`: its
    /// expression's figure at each element of the collection that it reads
    /// across, each in the first's unit, a number where they are, reduced in
    /// the collection's members' order (map keys sorted by Unicode code points,
    /// list or slice elements in list order keyed by their position in the
    /// whole list from 0, repeated named messages in list order keyed by
    /// `name`).
    ///
    /// On a tie, the first member in that order is named. If any member is NaN,
    /// the reduced value is NaN, `nan` names the first NaN member and
    /// `greatest` and `least` are unset. For `peak_to_peak`, the result's unit
    /// is `quantity::difference_unit` of the first member's unit (`dB` for a
    /// level, `K` for `degC`); when all members are the same infinity
    /// (`inf - inf`), the value is NaN with both `greatest` and `least` set to
    /// the first member and `nan` unset. `greatest_to_least_ratio` takes
    /// members of one kind, linear ones positive and finite and those in dB
    /// or levels finite (`ratio_members`), each refused naming it, so that
    /// none is NaN; its value is in `RatioOf::unit` of the first's unit.
    fn reduce_of(
        &self,
        place: &Place,
        expression: &Expression,
        kind: ReductionKind,
        word: &str,
        derived_limit: usize,
    ) -> Result<(Figure, CollectionReduction), String> {
        let at = |why: String| self.at_place(place, &why);
        let (keys, figures) =
            self.crossing_figures_with(place, word, expression, true, derived_limit)?;
        let Some(first) = figures.first() else {
            return Err(at(format!(
                "{word}(...) reduces the figures of {}, which has none",
                expression.text
            )));
        };
        let unit = match first {
            Figure::Number(_) => None,
            Figure::Quantity(value) => Some(value.unit.clone()),
            Figure::Estimate(_) => {
                return Err(at(format!(
                    "{word}(...) reduces quantities, not statistics of Monte Carlo samples"
                )));
            }
        };
        // Values in dB, levels and compound units with a logarithmic part,
        // which no peak-to-peak takes, in the checker's words.
        if let Some(unit) = &unit {
            bounds::reduction_unit(word, unit).map_err(|why| at(why.to_string()))?;
        }
        let mut values = Vec::with_capacity(figures.len());
        let ratio = if kind == ReductionKind::GREATEST_TO_LEAST_RATIO {
            let named: Vec<String> = keys
                .iter()
                .map(|key| format!("{word}(...)'s figure of {key}"))
                .collect();
            let (of, members) = ratio_members(&figures, &named, unit.as_deref()).map_err(&at)?;
            values = members;
            Some(of)
        } else {
            None
        };
        for (key, figure) in keys.iter().zip(&figures).filter(|_| ratio.is_none()) {
            values.push(match (figure, &unit) {
                (Figure::Number(number), None) => *number,
                (Figure::Quantity(value), Some(unit)) => {
                    // Each member's kind, not the first's alone.
                    bounds::reduction_unit(word, &value.unit).map_err(|why| at(why.to_string()))?;
                    value_in(value, unit, &format!("{word}(...)'s figure of {key}")).map_err(&at)?
                }
                _ => {
                    return Err(at(format!(
                        "{word}(...) reduces figures of one kind, and its figure of {key} is a number or a quantity where the first's isn't"
                    )));
                }
            });
        }
        let count = i32::try_from(keys.len()).map_err(|_| {
            at(format!(
                "{word}(...) has {} members, past int32",
                keys.len()
            ))
        })?;
        let mut record = CollectionReduction {
            kind: EnumValue::from(kind),
            count,
            ..Default::default()
        };
        let reduced = if let Some(nan_index) = values.iter().position(|v| v.is_nan()) {
            record.nan = Some(keys[nan_index].clone());
            f64::NAN
        } else {
            let mut greatest_idx = 0;
            let mut least_idx = 0;
            for (i, &v) in values.iter().enumerate().skip(1) {
                if v > values[greatest_idx] {
                    greatest_idx = i;
                }
                if v < values[least_idx] {
                    least_idx = i;
                }
            }
            match kind {
                ReductionKind::GREATEST => {
                    record.greatest = Some(keys[greatest_idx].clone());
                    values[greatest_idx]
                }
                ReductionKind::LEAST => {
                    record.least = Some(keys[least_idx].clone());
                    values[least_idx]
                }
                ReductionKind::PEAK_TO_PEAK => {
                    record.greatest = Some(keys[greatest_idx].clone());
                    record.least = Some(keys[least_idx].clone());
                    values[greatest_idx] - values[least_idx]
                }
                ReductionKind::GREATEST_TO_LEAST_RATIO => {
                    record.greatest = Some(keys[greatest_idx].clone());
                    record.least = Some(keys[least_idx].clone());
                    let of = ratio.expect("a spread by ratio's members are checked");
                    let (greatest, least) = (values[greatest_idx], values[least_idx]);
                    let spread = of.spread(greatest, least);
                    let shown = |value: f64| joined(value, unit.as_deref());
                    if let Some(why) = spread_refusal(spread, &shown(greatest), &shown(least)) {
                        return Err(at(why));
                    }
                    spread
                }
                ReductionKind::REDUCTION_KIND_UNSPECIFIED => {
                    unreachable!("collection_reduction always returns a known ReductionKind")
                }
            }
        };
        let figure = match unit {
            None => Figure::Number(reduced),
            Some(unit) => {
                let unit = match (kind, ratio) {
                    (ReductionKind::PEAK_TO_PEAK, _) => {
                        quantity::difference_unit(&unit).map_err(|e| at(e.to_string()))?
                    }
                    (_, Some(of)) => of.unit(&unit).map_err(&at)?,
                    _ => unit,
                };
                Figure::Quantity(Value::new(reduced, &unit))
            }
        };
        Ok((figure, record))
    }

    /// The figure of a reduction over the test's conditions, `word` of kind
    /// `kind`, at `place`, of `argument`, collapsing `over` and keeping
    /// `per`, at the group of this reading's condition, the derived value of
    /// index `derived` or the expectation's own value: each member's figure,
    /// the argument at the member's first condition, each in the first's
    /// unit, a number where they are, reduced in the members' order, as a
    /// collection's are (`reduce_of`), its record in the group case's. Each
    /// group of each reduction is evaluated once a case. A member that gives
    /// no figure fails the reduction, naming its point and why.
    #[allow(clippy::too_many_arguments)]
    fn over_conditions(
        &self,
        place: &Place,
        argument: &Expression,
        kind: ReductionKind,
        word: &str,
        over: &AxisNames,
        per: Option<&AxisNames>,
        derived: Option<usize>,
    ) -> Result<Figure, String> {
        let at = |why: String| self.at_place(place, &why);
        let Some(case) = self.grouped else {
            return Err(at(format!(
                "{word}(...) over the test's conditions is read at a group of them, and this reads it at one condition"
            )));
        };
        let formulas = self.evaluation.formulas;
        let over = axes::names(over, formulas);
        let per = per
            .map(|per| axes::names(per, formulas))
            .unwrap_or_default();
        let grouping = case.grouping;
        let Some(group) = grouping
            .points
            .groups(&over, &per)
            .into_iter()
            .find(|group| {
                group
                    .members
                    .iter()
                    .any(|member| member.conditions.contains(&self.index))
            })
        else {
            return Err(at(format!(
                "{word}(...) over the test's conditions: condition {} is in none of its groups",
                self.index
            )));
        };
        // Of a derived value of each sample, its value at this reading's
        // sample, its members' figures of that sample (`statistic`).
        let of_each = derived.and_then(|index| each_sample(self.test, &self.test.derived[index]));
        if of_each.is_some() && self.sample.is_none() {
            return Err(at(format!(
                "{word}(...) over the test's conditions is of each Monte Carlo sample, which a statistic reads, and this reads it as one value"
            )));
        }
        let sample = of_each.and(self.sample);
        let first = group.members[0].conditions[0];
        let key = (derived, first, sample);
        if let Some(found) = case.found.borrow().get(&key) {
            return found.clone().map(|(figure, record)| {
                case.read(record);
                figure
            });
        }
        let representative = first;
        let (condition, vdd) = (
            &grouping.conditions[representative],
            grouping.vdds[representative],
        );
        let mut reduction = ConditionReduction {
            kind: EnumValue::from(kind),
            derived: derived
                .map(|index| self.test.derived[index].name.clone())
                .unwrap_or_default(),
            over: over.clone(),
            per: per.clone(),
            group: MessageField::some(point_condition(condition, vdd, &per, &grouping.points.axes)),
            value: f64::NAN,
            ..Default::default()
        };
        // Its record's place, before those that its members read: of a
        // reduction of each sample, one of the group, whatever its sample,
        // which keeps none of a sample's values.
        let record = match of_each {
            Some(_) => {
                let shape = (derived, first);
                let known = case.sampled.borrow().get(&shape).copied();
                known.unwrap_or_else(|| {
                    let mut records = case.records.borrow_mut();
                    records.push(ConditionReduction {
                        value: 0.0,
                        each_sample: true,
                        ..reduction.clone()
                    });
                    case.sampled.borrow_mut().insert(shape, records.len() - 1);
                    records.len() - 1
                })
            }
            None => {
                let mut records = case.records.borrow_mut();
                records.push(ConditionReduction::default());
                records.len() - 1
            }
        };
        case.read(record);
        let mut figures = Vec::with_capacity(group.members.len());
        let mut failed = None;
        for member in &group.members {
            let first = member.conditions[0];
            let (condition, vdd) = (&grouping.conditions[first], grouping.vdds[first]);
            case.reads.borrow_mut().push(Vec::new());
            let found = self.evaluation.reading(
                self.test,
                first,
                condition,
                vdd,
                Some(case),
                sample,
                |reading| reading.member(argument),
            );
            let reads = case.reads.borrow_mut().pop().unwrap_or_default();
            reduction.members.push(ConditionMember {
                point: MessageField::some(point_condition(
                    condition,
                    vdd,
                    &over,
                    &grouping.points.axes,
                )),
                conditions: member
                    .conditions
                    .iter()
                    .map(|&index| index_of(index))
                    .collect(),
                reads: reads.into_iter().map(index_of).collect(),
                ..Default::default()
            });
            match found {
                Ok((figure, collection)) => {
                    if let Some(collection) = collection {
                        reduction
                            .members
                            .last_mut()
                            .expect("just pushed")
                            .collection = MessageField::some(collection);
                    }
                    figures.push(figure);
                }
                Err(why) => {
                    failed = Some(format!(
                        "{word}(...) over {} at {}: its member at {} gives no value{}: {why}",
                        over.join(", "),
                        crate::groups::words(&self.group_point(&group, &per)),
                        crate::groups::words(&grouping.points.on(first, &over)),
                        match sample {
                            Some(sample) => format!(" of sample {sample}"),
                            None => String::new(),
                        }
                    ));
                    break;
                }
            }
        }
        // Of each sample, a member that is no number or no finite one, which
        // would set or hide the group's value, fails the group before its
        // greatest and least are taken, naming the member's value, its point
        // and the sample, as no record keeps them; but -inf of a value in dB
        // or a level, the level of 0, which greatest and least only order, as
        // a sample of a gain of none at one point is.
        let ordering = matches!(kind, ReductionKind::GREATEST | ReductionKind::LEAST);
        if failed.is_none()
            && let Some(sample) = sample
            && let Some((member, value)) =
                group
                    .members
                    .iter()
                    .zip(&figures)
                    .find_map(|(member, figure)| {
                        let value = match figure {
                            Figure::Number(value) => *value,
                            Figure::Quantity(value) if ordering && is_level_of_zero(value) => {
                                return None;
                            }
                            Figure::Quantity(value) => value.value,
                            Figure::Estimate(_) => return None,
                        };
                        (!value.is_finite()).then_some((member, value))
                    })
        {
            failed = Some(format!(
                "{word}(...) over {} at {}: its member at {} is {} of sample {sample}, which a statistic of the samples doesn't take",
                over.join(", "),
                crate::groups::words(&self.group_point(&group, &per)),
                crate::groups::words(&grouping.points.on(member.conditions[0], &over)),
                if value.is_nan() {
                    "no number".to_string()
                } else {
                    format!("{value}")
                }
            ));
        }
        // Of a spread by ratio, each member by its point, of a sample too,
        // as a refusal of one names it; no other reduction reads them.
        let named: Vec<String> = if kind == ReductionKind::GREATEST_TO_LEAST_RATIO {
            group
                .members
                .iter()
                .map(|member| {
                    let point =
                        crate::groups::words(&grouping.points.on(member.conditions[0], &over));
                    match sample {
                        Some(sample) => {
                            format!("{word}(...)'s member at {point} of sample {sample}")
                        }
                        None => format!("{word}(...)'s member at {point}"),
                    }
                })
                .collect()
        } else {
            Vec::new()
        };
        let result = match failed {
            Some(why) => Err(at(why)),
            None => reduced_over(&mut reduction, &figures, &named, kind, word).map_err(at),
        };
        // A sample's values are kept nowhere.
        if of_each.is_none() {
            case.records.borrow_mut()[record] = reduction;
        }
        let found = result.map(|figure| (figure, record));
        case.found.borrow_mut().insert(key, found.clone());
        found.map(|(figure, _)| figure)
    }

    /// `group`'s point of the axes `per` that it keeps.
    fn group_point(&self, group: &crate::groups::Group, per: &[String]) -> crate::groups::Point {
        let Some(case) = self.grouped else {
            return Vec::new();
        };
        case.grouping.points.on(group.members[0].conditions[0], per)
    }

    /// A member's figure of a reduction over conditions, `argument` at this
    /// reading's condition, a value that is no number kept, and of a
    /// derived value of a collection's reduction read alone the member or
    /// members that set it.
    fn member(
        &self,
        argument: &Expression,
    ) -> Result<(Figure, Option<CollectionReduction>), String> {
        let mut converted = self.converted(argument)?;
        self.inline_literals(&mut converted);
        let alone = match &converted.tree.node {
            Node::Name(path) if path.len() == 1 && converted.statistics.is_empty() => self
                .test
                .derived
                .iter()
                .position(|entry| entry.name == path[0]),
            _ => None,
        };
        let figure = self.figure_of_with(converted, true, self.test.derived.len())?;
        let collection = alone.and_then(|index| self.collections.borrow()[index].clone());
        Ok((figure, collection))
    }

    /// A limit's bound, `expression`, a quantity.
    fn limit(&self, expression: &Expression) -> Result<Quantity, String> {
        self.figure(expression)?.quantity().ok_or_else(|| {
            format!(
                "{}: a limit is a quantity, not a statistic of samples",
                self.file()
            )
        })
    }

    /// The value of `expression`, an expression of a spec's test: each name's
    /// value read, each statistic computed, and the expression evaluated by
    /// the quantity crate, but where it holds a statistic of Monte Carlo
    /// samples, whose arithmetic is the estimate's (`Arithmetic`).
    fn figure(&self, expression: &Expression) -> Result<Figure, String> {
        self.figure_with(expression, self.test.derived.len())
    }

    fn figure_with(&self, expression: &Expression, derived_limit: usize) -> Result<Figure, String> {
        let mut converted = self.converted(expression)?;
        // A literal formula reads as its literal, as the checker typed it,
        // in the statistics' arguments too, which are evaluated apart.
        self.inline_literals(&mut converted);
        self.figure_of_with(converted, false, derived_limit)
    }

    /// `expression` converted as an expression of a spec's test, matching
    /// `Checker::checked` in `Scope::Test` (statistics and paths with keys,
    /// positions or slices); or why not, each error at its place in the file.
    fn converted(&self, expression: &Expression) -> Result<Converted, String> {
        let file = self.file();
        spec_format::tree(expression, true).map_err(|errors| {
            errors
                .into_iter()
                .map(|(at, message)| match at {
                    Some(at) => format!("{file}:{}:{}: {message}", at.line, at.column),
                    None => format!("{file}: {message}"),
                })
                .collect::<Vec<_>>()
                .join("\n")
        })
    }

    fn figure_of_with(
        &self,
        converted: Converted,
        allow_nonfinite: bool,
        derived_limit: usize,
    ) -> Result<Figure, String> {
        let file = self.file();
        let mut arithmetic = Arithmetic {
            file,
            values: BTreeMap::new(),
            numbers: BTreeSet::new(),
            estimates: BTreeMap::new(),
            allow_nonfinite,
        };
        for read in &converted.statistics {
            match self.statistic(read, derived_limit)? {
                Figure::Estimate(estimate) => {
                    arithmetic
                        .estimates
                        .insert(vec![read.marker.clone()], estimate);
                }
                Figure::Quantity(value) => {
                    arithmetic.values.insert(vec![read.marker.clone()], value);
                }
                Figure::Number(_) => unreachable!("a statistic is no number"),
            }
        }
        for (path, location) in spec_format::names(&converted.tree) {
            match self.name(path, location, derived_limit)? {
                Figure::Estimate(estimate) => {
                    arithmetic.estimates.insert(path.to_vec(), estimate);
                }
                Figure::Quantity(value) => {
                    arithmetic.values.insert(path.to_vec(), value);
                }
                Figure::Number(number) => {
                    arithmetic.numbers.insert(path.to_vec());
                    arithmetic
                        .values
                        .insert(path.to_vec(), Value::new(number, "1"));
                }
            }
        }
        arithmetic.of(&converted.tree)
    }

    /// The figure of the name `path` at `location`: a figure of a measure's
    /// result, a derived value bound before `derived_limit`, or what the
    /// scope gives (a formula, the block's layout's area, a gradient that
    /// every spec assumes, or what a bench's expressions read, `Scope::named`).
    fn name(
        &self,
        path: &[String],
        location: &Location,
        derived_limit: usize,
    ) -> Result<Figure, String> {
        let file = self.file();
        let [root, rest @ ..] = path else {
            return Err(placed(file, location, "a name is empty"));
        };
        if let Some(found) = self.test.measures.iter().find(|found| &found.name == root) {
            // Of a statistic's reading of a value of each sample, its
            // sample's figure, as the plan made its call.
            let sample = match (&found.population, self.sample) {
                (None, _) => Some(0),
                (Some(measure::Population::MonteCarlo(_)), Some(sample)) => Some(sample),
                (Some(_), _) => None,
            };
            return if let Some(sample) = sample {
                let id = format!("{}/{}/{root}/{sample}", self.test.name, self.index);
                let (value, number) = self
                    .evaluation
                    .extracted
                    .figure(&id, root, rest)
                    .map_err(|why| placed(file, location, &why))?;
                Ok(if number {
                    Figure::Number(value.value)
                } else {
                    Figure::Quantity(value)
                })
            } else {
                Err(placed(
                    file,
                    location,
                    &format!(
                        "{root} is a population, which an expression reads through a statistic"
                    ),
                ))
            };
        }
        if let Some(idx) = self.test.derived.iter().position(|d| &d.name == root) {
            if idx >= derived_limit {
                let why = if idx == derived_limit {
                    format!(
                        "{root} reads itself: a derived value reads the derived values bound above it"
                    )
                } else {
                    format!(
                        "{root} is bound below {}: a derived value reads the derived values bound above it",
                        self.test.derived[derived_limit].name
                    )
                };
                return Err(placed(file, location, &why));
            }
            if !rest.is_empty() {
                return Err(placed(
                    file,
                    location,
                    &format!("{root} is a derived value, which has no fields"),
                ));
            }
            return self.derived_get(idx);
        }
        let (value, number) = self
            .scope
            .named(path)
            .map_err(|why| placed(file, location, &why))?;
        Ok(if number {
            Figure::Number(value.value)
        } else {
            Figure::Quantity(value)
        })
    }

    /// The statistic that `read` computes of what its argument reads of each
    /// sample or case of its population, in their order: a figure, as it is,
    /// or an expression of the sample's figures and of the names that the
    /// test reads, typed in their units and evaluated by the quantity crate,
    /// a quantity, as spec.py's statistics took quantities, as a Python
    /// spec's comprehension computed each sample's: a Monte Carlo statistic,
    /// an estimate; a sensitivity to a gradient, the worst over its
    /// direction, a quantity in the unit of the figures' differences over
    /// the gradient's, as spec.py's `Sensitivity.worst` gave it.
    fn statistic(&self, read: &Read, derived_limit: usize) -> Result<Figure, String> {
        let figures = self.sample_figures(read, derived_limit)?;
        let Statistic { name, .. } = read.statistic;
        let fail = |why: String| self.at_read(read, &why);
        // What the samples' units refuse, a kind that the statistic takes
        // none of (`bounds::statistic_unit`) or no unit to read them in
        // (`bounds::arithmetic::samples_unit`), the core says as it reads
        // them, in the words that the checker says where it knows them.
        let refused = |refusal: Refusal| fail(refusal.to_string());
        match *name {
            "sigma" => sigma(&figures).map(Figure::Estimate).map_err(refused),
            "mean" => mean(&figures).map(Figure::Estimate).map_err(refused),
            bounds::GEOMETRIC_SIGMA => geometric_sigma(&figures)
                .map(Figure::Estimate)
                .map_err(refused),
            bounds::GEOMETRIC_MEAN => geometric_mean(&figures)
                .map(Figure::Estimate)
                .map_err(refused),
            "threshold_sensitivity" | "current_factor_sensitivity" => {
                let (numbers, stated) = samples(&figures, name).map_err(refused)?;
                let numbers: [f64; COUNT] = numbers.try_into().map_err(|numbers: Vec<f64>| {
                    fail(format!(
                        "a gradient needs {COUNT} measurements, got {}",
                        numbers.len()
                    ))
                })?;
                let found = sensitivity(&numbers, &stated).map_err(refused)?;
                let per = if *name == "threshold_sensitivity" {
                    found.threshold
                } else {
                    found.current_factor
                };
                Ok(Figure::Quantity(Value::new(
                    per.sensitivity.worst(),
                    &per.unit,
                )))
            }
            other => Err(fail(format!("no statistic {other}"))),
        }
    }

    /// `why` at `read`'s place in the spec's file.
    fn at_read(&self, read: &Read, why: &str) -> String {
        let file = self.file();
        match &read.at {
            Some(at) => format!("{file}:{}:{}: {why}", at.line, at.column),
            None => format!("{file}: {why}"),
        }
    }

    /// The figures that the statistic `read` is computed from (`statistic`),
    /// a quantity of each sample or case of its population, in their order:
    /// what its argument reads of the sample's call, as it is or an
    /// expression of it and of the names that the test reads, typed in
    /// their units and evaluated by the quantity crate; of a derived value
    /// of each sample, its value of that sample, its reduction's members'
    /// figures of that sample at their conditions, the samples paired by
    /// their numbers across its group's conditions. The one place that
    /// takes a statistic's samples, which `Evaluation::samples` gives
    /// readers.
    fn sample_figures(&self, read: &Read, derived_limit: usize) -> Result<Vec<Quantity>, String> {
        let file = self.file();
        let fail = |why: String| self.at_read(read, &why);
        let names = spec_format::names(&read.argument);
        // The derived values of each sample of a population that it reads,
        // by their indices (proposals/done/spec_reductions.md, step 6).
        let sampled: Vec<(&[String], usize)> = names
            .iter()
            .filter(|(path, _)| !self.test.measures.iter().any(|m| m.name == path[0]))
            .filter_map(|(path, _)| {
                let index = self.test.derived.iter().position(|d| d.name == path[0])?;
                each_sample(self.test, &self.test.derived[index]).map(|_| (*path, index))
            })
            .collect();
        // The population that it reads, the measure of the test whose
        // figures its names read, itself or through its derived values of
        // each sample, which the checker held to one.
        let Some(found) = names
            .iter()
            .find_map(|(path, _)| {
                self.test
                    .measures
                    .iter()
                    .find(|found| found.name == path[0] && found.population.is_some())
            })
            .or_else(|| {
                sampled
                    .first()
                    .and_then(|(_, index)| each_sample(self.test, &self.test.derived[*index]))
            })
        else {
            return Err(fail(format!(
                "{} reads no population of its test",
                read.marker
            )));
        };
        let measure = &found.name;
        // What it reads beside the population, the same of every sample.
        let mut values = BTreeMap::new();
        let mut numbers = BTreeSet::new();
        for (path, location) in &names {
            if &path[0] != measure && !sampled.iter().any(|(read, _)| read == path) {
                match self.name(path, location, derived_limit)? {
                    Figure::Quantity(value) => {
                        values.insert(path.to_vec(), value);
                    }
                    Figure::Number(number) => {
                        numbers.insert(path.to_vec());
                        values.insert(path.to_vec(), Value::new(number, "1"));
                    }
                    Figure::Estimate(_) => {
                        return Err(placed(
                            file,
                            location,
                            &format!(
                                "nothing reduces an estimate: {} is a statistic of Monte Carlo samples",
                                path[0]
                            ),
                        ));
                    }
                }
            }
        }
        let Statistic { name, .. } = read.statistic;
        let mut figures = Vec::new();
        for (sample, id) in ids(
            self.test,
            self.index,
            self.condition,
            found,
            self.evaluation.block,
        )
        .into_iter()
        .enumerate()
        {
            let mut values = values.clone();
            let mut numbers = numbers.clone();
            // Each derived value of each sample at this sample, its
            // members' figures of it at its group's conditions, the
            // samples paired by their numbers.
            if !sampled.is_empty() {
                let found = self.evaluation.reading(
                    self.test,
                    self.index,
                    self.condition,
                    self.scope.vdd,
                    self.grouped,
                    Some(sample),
                    |reading| {
                        sampled
                            .iter()
                            .map(|(path, index)| {
                                reading.derived_get(*index).map(|figure| (*path, figure))
                            })
                            .collect::<Result<Vec<_>, String>>()
                    },
                )?;
                for (path, figure) in found {
                    match figure {
                        Figure::Quantity(value) => {
                            values.insert(path.to_vec(), value);
                        }
                        Figure::Number(number) => {
                            numbers.insert(path.to_vec());
                            values.insert(path.to_vec(), Value::new(number, "1"));
                        }
                        Figure::Estimate(_) => {
                            return Err(fail(format!(
                                "nothing reduces an estimate: {} is a statistic of Monte Carlo samples",
                                path[0]
                            )));
                        }
                    }
                }
            }
            for (path, _) in &names {
                if &path[0] == measure {
                    let (value, number) = self
                        .evaluation
                        .extracted
                        .figure(&id, measure, &path[1..])
                        .map_err(&fail)?;
                    if number {
                        numbers.insert(path.to_vec());
                    }
                    values.insert(path.to_vec(), value);
                }
            }
            let units: BTreeMap<Vec<String>, String> = values
                .iter()
                .map(|(name, value)| (name.clone(), value.unit.clone()))
                .collect();
            let placed_all = |errors: Vec<(Location, String)>| {
                errors
                    .iter()
                    .map(|(location, why)| placed(file, location, why))
                    .collect::<Vec<_>>()
                    .join("\n")
            };
            let checked = check(&read.argument, &units).map_err(|errors| {
                placed_all(
                    errors
                        .into_iter()
                        .map(|error| (error.at, error.message))
                        .collect(),
                )
            })?;
            let value = evaluate(&checked, &values)
                .map_err(|error| placed(file, &error.at, &error.message))?;
            if number(&read.argument, &numbers) {
                return Err(fail(format!(
                    "{name} reads quantities, and what {} reads of {id} is a number: a statistic's samples are quantities, each in the unit that it is in",
                    read.marker
                )));
            }
            figures.push(quantity(&value));
        }
        Ok(figures)
    }
}

/// An expression's values, of the file `file`, by their names' dotted
/// paths: of names, those that read numbers among them (`numbers`), and of
/// Monte Carlo statistics, their estimates, by their markers.
struct Arithmetic<'a> {
    file: &'a str,
    values: BTreeMap<Vec<String>, Value>,
    numbers: BTreeSet<Vec<String>>,
    estimates: BTreeMap<Vec<String>, Estimate>,
    allow_nonfinite: bool,
}

/// What `figure` is, to a statistic's arithmetic: a number, a quantity, or
/// a statistic of the kind that its flags say (`Estimate::operand`).
fn operand(figure: &Figure) -> Operand {
    match figure {
        Figure::Number(_) => Operand::Number,
        Figure::Quantity(_) => Operand::Quantity,
        Figure::Estimate(estimate) => estimate.operand(),
    }
}

impl Arithmetic<'_> {
    /// Whether `expr` reads a Monte Carlo statistic.
    fn holds_estimate(&self, expr: &Expr<Location>) -> bool {
        match &expr.node {
            Node::Name(path) => self.estimates.contains_key(path),
            Node::Unary(_, operand) | Node::Convert(operand, _) => self.holds_estimate(operand),
            Node::Binary(_, left, right) => self.holds_estimate(left) || self.holds_estimate(right),
            Node::Call(_, args) => args.iter().any(|arg| self.holds_estimate(arg)),
            Node::Number(_) | Node::Quantity { .. } => false,
        }
    }

    /// The value of `expr`: where it reads no Monte Carlo statistic, the
    /// quantity crate's, typed in its names' units, a number where it is
    /// one (spec_format's `estimates::number`); else the statistic's
    /// arithmetic: the step that the one definition of it chooses of each
    /// operator's operands, numbers, quantities and estimates, as Python's
    /// operators choose `Estimate`'s methods (`bounds::arithmetic`), each
    /// the expectation core's step of the estimate, which takes what it
    /// gives and refuses from that definition too; each refusal at its
    /// place, as Python raises.
    fn of(&self, expr: &Expr<Location>) -> Result<Figure, String> {
        let file = self.file;
        let at = |why: String| placed(file, &expr.at, &why);
        if !self.holds_estimate(expr) {
            let units: BTreeMap<Vec<String>, String> = self
                .values
                .iter()
                .map(|(name, value)| (name.clone(), value.unit.clone()))
                .collect();
            let checked = check(expr, &units).map_err(|errors| {
                errors
                    .iter()
                    .map(|error| placed(file, &error.at, &error.message))
                    .collect::<Vec<_>>()
                    .join("\n")
            })?;
            let value = if self.allow_nonfinite {
                evaluate_allowing_nonfinite(&checked, &self.values)
            } else {
                evaluate(&checked, &self.values)
            }
            .map_err(|error| placed(file, &error.at, &error.message))?;
            return Ok(if number(expr, &self.numbers) {
                Figure::Number(value.value)
            } else {
                Figure::Quantity(value)
            });
        }
        let (step, estimate, other, unit) = match &expr.node {
            Node::Name(path) => {
                return Ok(Figure::Estimate(self.estimates[path].clone()));
            }
            Node::Unary(op, operand) => {
                let found = self.of(operand)?;
                (arithmetic::unary(*op).map_err(at)?, found, None, None)
            }
            Node::Binary(op, left, right) => {
                let (left, right) = (self.of(left)?, self.of(right)?);
                let step = arithmetic::binary(*op, operand(&left), operand(&right)).map_err(at)?;
                match (left, right) {
                    (found @ Figure::Estimate(_), other) | (other, found @ Figure::Estimate(_)) => {
                        (step, found, Some(other), None)
                    }
                    _ => unreachable!("an estimate's step has an estimate"),
                }
            }
            Node::Call(function, args) => {
                let mut found = args
                    .iter()
                    .map(|arg| self.of(arg))
                    .collect::<Result<Vec<_>, _>>()?;
                let operands: Vec<Operand> = found.iter().map(operand).collect();
                let step = arithmetic::call(function, &operands).map_err(at)?;
                (step, found.remove(0), None, None)
            }
            Node::Convert(operand, unit) => {
                (Step::Convert, self.of(operand)?, None, Some(unit.as_str()))
            }
            Node::Number(_) | Node::Quantity { .. } => unreachable!("it holds an estimate"),
        };
        let Figure::Estimate(estimate) = estimate else {
            unreachable!("an estimate's step has an estimate");
        };
        let number = || match &other {
            Some(Figure::Number(number)) => *number,
            _ => unreachable!("the step takes a number"),
        };
        let held = || match &other {
            Some(Figure::Quantity(value)) => quantity(value),
            _ => unreachable!("the step takes a quantity"),
        };
        match step {
            Step::Scale => estimate.scaled(number()),
            Step::Reciprocal => estimate.over(number()),
            Step::Multiply => estimate.multiplied(&held()),
            Step::Divide => estimate.divided(&held()),
            Step::Plus => estimate.plus(&held()),
            Step::PlusNumber => estimate.plus_number(number()),
            Step::Minus => estimate.minus(&held()),
            Step::MinusNumber => estimate.minus_number(number()),
            Step::Negate => estimate.negated(),
            Step::Absolute => estimate.absolute(),
            Step::Convert => estimate.converted(unit.unwrap_or_default()),
            Step::Raise => estimate.raised(number()),
        }
        .map(Figure::Estimate)
        .map_err(|refusal| at(refusal.to_string()))
    }
}

/// The kind of `stated`'s band, `tolerance`, and its tolerance; or why it
/// has none, of a model that no file wrote, which the checker refuses.
fn band_of<'t>(
    stated: &Expectation,
    tolerance: &'t Tolerance,
) -> Result<(Band, &'t Expression), String> {
    spec_format::band(tolerance)
        .ok_or_else(|| format!("{} states within's band of no kind", stated.label))
}

/// What `figure` gives, as the expectation core holds it: a statistic of
/// Monte Carlo samples by its estimate, else a quantity, a number in `1`.
fn given(figure: Figure) -> Given {
    match figure {
        Figure::Estimate(estimate) => Given::Statistic(estimate.0),
        other => Given::Quantity(other.quantity().expect("a number or a quantity")),
    }
}

/// The population of Monte Carlo samples of `test` of which `entry`, a
/// derived value of it, is a reduction over conditions of each sample: the
/// measure whose figures its argument reads, beside no statistic, which
/// the checker held to one; none of any other derived value.
fn each_sample<'t>(test: &'t Test, entry: &Derived) -> Option<&'t spec_format::model::Measure> {
    if !entry.over.is_set() {
        return None;
    }
    let converted = spec_format::tree(entry.value.as_option()?, true).ok()?;
    spec_format::names(&converted.tree)
        .into_iter()
        .find_map(|(path, _)| {
            test.measures.iter().find(|found| {
                found.name == path[0]
                    && matches!(found.population, Some(measure::Population::MonteCarlo(_)))
            })
        })
}

/// Which collection reduction `stated` names, if any.
fn collection_reduction(stated: &Expectation) -> Option<(ReductionKind, &'static str)> {
    if stated.greatest {
        Some((ReductionKind::GREATEST, "greatest"))
    } else if stated.least {
        Some((ReductionKind::LEAST, "least"))
    } else if stated.peak_to_peak {
        Some((ReductionKind::PEAK_TO_PEAK, "peak_to_peak"))
    } else if stated.greatest_to_least_ratio {
        Some((
            ReductionKind::GREATEST_TO_LEAST_RATIO,
            GREATEST_TO_LEAST_RATIO,
        ))
    } else {
        None
    }
}

/// Which collection reduction `entry` (a derived value) names, if any.
fn derived_collection_reduction(entry: &Derived) -> Option<(ReductionKind, &'static str)> {
    if entry.greatest {
        Some((ReductionKind::GREATEST, "greatest"))
    } else if entry.least {
        Some((ReductionKind::LEAST, "least"))
    } else if entry.peak_to_peak {
        Some((ReductionKind::PEAK_TO_PEAK, "peak_to_peak"))
    } else if entry.greatest_to_least_ratio {
        Some((
            ReductionKind::GREATEST_TO_LEAST_RATIO,
            GREATEST_TO_LEAST_RATIO,
        ))
    } else {
        None
    }
}

/// The word of `stated`'s value of several figures, as a message names it.
fn several_word(stated: &Expectation) -> &'static str {
    if stated.every {
        "worst"
    } else if stated.sum {
        "sum"
    } else if stated.greatest {
        "greatest"
    } else if stated.least {
        "least"
    } else if stated.peak_to_peak {
        "peak_to_peak"
    } else if stated.greatest_to_least_ratio {
        GREATEST_TO_LEAST_RATIO
    } else {
        "each"
    }
}

/// `tree` with every name `path` read as `element`, its crossing's
/// element's path (`scope::Crossing::element`).
fn read_at(tree: &mut Expr<Location>, path: &[String], element: &[String]) {
    let mut stack = vec![tree];
    while let Some(expr) = stack.pop() {
        match &mut expr.node {
            Node::Name(found) if found.as_slice() == path => *found = element.to_vec(),
            Node::Unary(_, operand) | Node::Convert(operand, _) => stack.push(operand),
            Node::Binary(_, left, right) => {
                stack.push(left);
                stack.push(right);
            }
            Node::Call(_, args) => stack.extend(args.iter_mut()),
            Node::Number(_) | Node::Quantity { .. } | Node::Name(_) => {}
        }
    }
}

/// The records of `records` that `read` reads, by their positions, with
/// those that their members read, itself or through others, in their
/// order, each member's reads its record's position among them.
fn read_by<'r>(
    records: &[ConditionReduction],
    read: impl Iterator<Item = &'r usize>,
) -> Vec<ConditionReduction> {
    let mut kept = BTreeSet::new();
    let mut stack: Vec<usize> = read.copied().collect();
    while let Some(at) = stack.pop() {
        if at < records.len() && kept.insert(at) {
            stack.extend(
                records[at]
                    .members
                    .iter()
                    .flat_map(|member| member.reads.iter())
                    .filter_map(|&read| usize::try_from(read).ok()),
            );
        }
    }
    let positions: BTreeMap<usize, i32> = kept
        .iter()
        .enumerate()
        .map(|(position, &at)| (at, index_of(position)))
        .collect();
    kept.iter()
        .map(|&at| {
            let mut record = records[at].clone();
            for member in &mut record.members {
                for read in &mut member.reads {
                    if let Some(position) = usize::try_from(*read)
                        .ok()
                        .and_then(|read| positions.get(&read))
                    {
                        *read = *position;
                    }
                }
            }
            record
        })
        .collect()
}

/// `index`, a condition's or a record's, as a report records it.
fn index_of(index: usize) -> i32 {
    i32::try_from(index).unwrap_or(i32::MAX)
}

/// `reduction`'s value, unit and the members that set it, of `figures`, its
/// members' in their order, each in the first's unit, a number where they
/// are; and its figure: on a tie the first in the members' order, of a
/// member that is no number the first such and the value no number, and of
/// `peak_to_peak` of one infinity the first member at both ends and the
/// value no number, as a collection's reduction (`Reading::reduce_of`).
/// Of `greatest_to_least_ratio`, a member that it doesn't take is refused
/// by its name in `named`, one a member, as a refusal names it; of every
/// other kind `named` is unread.
fn reduced_over(
    reduction: &mut ConditionReduction,
    figures: &[Figure],
    named: &[String],
    kind: ReductionKind,
    word: &str,
) -> Result<Figure, String> {
    let Some(first) = figures.first() else {
        return Err(format!(
            "{word}(...) over the test's conditions has no member"
        ));
    };
    let unit = match first {
        Figure::Number(_) => None,
        Figure::Quantity(value) => Some(value.unit.clone()),
        Figure::Estimate(_) => {
            return Err(format!(
                "{word}(...) reduces quantities, not statistics of Monte Carlo samples"
            ));
        }
    };
    // Values in dB, levels and compound units with a logarithmic part,
    // which no peak-to-peak takes, in the checker's words.
    if let Some(unit) = &unit {
        bounds::reduction_unit(word, unit).map_err(|why| why.to_string())?;
    }
    let mut values = Vec::with_capacity(figures.len());
    let ratio = if kind == ReductionKind::GREATEST_TO_LEAST_RATIO {
        let (of, members) = ratio_members(figures, named, unit.as_deref())?;
        values = members;
        Some(of)
    } else {
        None
    };
    for (position, figure) in figures.iter().enumerate().filter(|_| ratio.is_none()) {
        let value = match (figure, &unit) {
            (Figure::Number(number), None) => *number,
            (Figure::Quantity(value), Some(unit)) => {
                // Each member's kind, not the first's alone.
                bounds::reduction_unit(word, &value.unit).map_err(|why| why.to_string())?;
                value_in(value, unit, &format!("{word}(...)'s member {position}"))?
            }
            _ => {
                return Err(format!(
                    "{word}(...) reduces figures of one kind, and its member {position} is a number or a quantity where the first's isn't"
                ));
            }
        };
        values.push(value);
    }
    for (member, value) in reduction.members.iter_mut().zip(&values) {
        member.value = *value;
    }
    reduction.member_unit = unit.clone().unwrap_or_default();
    let reduced = if let Some(nan) = values.iter().position(|value| value.is_nan()) {
        reduction.nan = Some(index_of(nan));
        f64::NAN
    } else {
        let (mut greatest, mut least) = (0, 0);
        for (position, &value) in values.iter().enumerate().skip(1) {
            if value > values[greatest] {
                greatest = position;
            }
            if value < values[least] {
                least = position;
            }
        }
        match kind {
            ReductionKind::GREATEST => {
                reduction.greatest = Some(index_of(greatest));
                values[greatest]
            }
            ReductionKind::LEAST => {
                reduction.least = Some(index_of(least));
                values[least]
            }
            ReductionKind::PEAK_TO_PEAK => {
                reduction.greatest = Some(index_of(greatest));
                reduction.least = Some(index_of(least));
                values[greatest] - values[least]
            }
            ReductionKind::GREATEST_TO_LEAST_RATIO => {
                reduction.greatest = Some(index_of(greatest));
                reduction.least = Some(index_of(least));
                let of = ratio.expect("a spread by ratio's members are checked");
                let spread = of.spread(values[greatest], values[least]);
                let shown = |value: f64| joined(value, unit.as_deref());
                if let Some(why) =
                    spread_refusal(spread, &shown(values[greatest]), &shown(values[least]))
                {
                    return Err(why);
                }
                spread
            }
            ReductionKind::REDUCTION_KIND_UNSPECIFIED => {
                unreachable!("a reduction over conditions is of a known kind")
            }
        }
    };
    let unit = match (unit, ratio) {
        (Some(unit), _) if kind == ReductionKind::PEAK_TO_PEAK => {
            Some(quantity::difference_unit(&unit).map_err(|error| error.to_string())?)
        }
        (Some(unit), Some(of)) => Some(of.unit(&unit)?),
        (other, _) => other,
    };
    reduction.value = reduced;
    reduction.unit = unit.clone().unwrap_or_default();
    Ok(match unit {
        None => Figure::Number(reduced),
        Some(unit) => Figure::Quantity(Value::new(reduced, &unit)),
    })
}

/// Of a spread by ratio, `greatest_to_least_ratio(...)`, of `figures`,
/// each named as a refusal names it in `named`, the first in `unit`, none
/// of numbers: its members' kind, the first's (`RatioOf::of`), and each
/// member's value in the first's unit; or why one isn't a member: of a kind
/// that it takes no ratio of, of another kind than the first's, a number
/// beside a quantity, or a value that it doesn't take
/// (`ratios::member_refusal`), each said of the member as given.
fn ratio_members(
    figures: &[Figure],
    named: &[String],
    unit: Option<&str>,
) -> Result<(RatioOf, Vec<f64>), String> {
    let of = RatioOf::of(unit)?;
    let mut values = Vec::with_capacity(figures.len());
    for (figure, member) in figures.iter().zip(named) {
        let (value, found) = match (figure, unit) {
            (Figure::Number(number), None) => (*number, None),
            (Figure::Quantity(value), Some(_)) => (value.value, Some(value.unit.as_str())),
            _ => {
                return Err(format!(
                    "{member} is a number or a quantity where the first's isn't: {GREATEST_TO_LEAST_RATIO}(...) reduces figures of one kind"
                ));
            }
        };
        if let (Some(found), Some(first)) = (found, unit) {
            let kind = RatioOf::of(Some(found))?;
            if kind != of {
                let first_value = match &figures[0] {
                    Figure::Quantity(first) => first.value,
                    _ => f64::NAN,
                };
                return Err(spec_format::ratios::mixed_refusal(
                    member,
                    (value, found),
                    kind,
                    (first_value, first),
                    of,
                ));
            }
        }
        if let Some(why) = spec_format::ratios::member_refusal(member, value, found, of) {
            return Err(why);
        }
        values.push(match (figure, unit) {
            (Figure::Quantity(value), Some(unit)) => value_in(value, unit, member)?,
            _ => value,
        });
    }
    Ok((of, values))
}

/// `value` in `unit`, none of a number, as a message shows it.
fn joined(value: f64, unit: Option<&str>) -> String {
    match unit {
        Some(unit) => format!("{value} {unit}"),
        None => format!("{value}"),
    }
}

/// `condition`'s values of `axes`, of a test's axes `test`, those alone,
/// each written, a nominal one too: as a reduction over conditions records a
/// member's point and a group's, its supply `vdd`, in V.
fn point_condition(
    condition: &Condition,
    vdd: f64,
    axes: &[String],
    test: &TestAxes,
) -> RecordedCondition {
    let mut found = RecordedCondition::default();
    for axis in axes {
        match axis.as_str() {
            "corner" => found.corner = condition.corner.clone(),
            "passive_corner" => found.passive_corner = condition.passive_corner.clone(),
            "temperature" => {
                found.temperature =
                    MessageField::some(quantity(&Value::new(condition.temperature_c, "degC")));
            }
            "supply" => found.vdd = MessageField::some(quantity(&Value::new(vdd, "V"))),
            own => found.swept.extend(assigned_by(condition, own, test)),
        }
    }
    found.swept.sort_by(|a, b| a.name.cmp(&b.name));
    found
}

/// The values that the axis of the block's own `axis` assigns at
/// `condition`, of a test's axes `test`, by their names.
fn assigned_by<'c>(
    condition: &'c Condition,
    axis: &'c str,
    test: &'c TestAxes,
) -> impl Iterator<Item = NamedQuantity> + 'c {
    condition
        .values
        .iter()
        .filter(move |(name, _, _)| test.assigned.get(name).map(String::as_str) == Some(axis))
        .map(|(name, value, unit)| NamedQuantity {
            name: name.clone(),
            quantity: MessageField::some(quantity(&Value::new(*value, unit))),
            ..Default::default()
        })
}

/// The condition that a group's measurement records, of its first
/// condition `condition`, whose supply is `vdd`, in V, of the test's axes
/// `test`, the group keeping `kept`: as a condition records itself, but
/// each axis of the test's that the group doesn't keep absent, and a kept
/// passive corner written, the typical one too.
pub fn group_condition(
    condition: &Condition,
    vdd: f64,
    test: &TestAxes,
    kept: &[String],
) -> RecordedCondition {
    let mut found = condition.recorded(vdd);
    let dropped =
        |axis: &str| test.axes.iter().any(|a| a == axis) && !kept.iter().any(|k| k == axis);
    if dropped("corner") {
        found.corner = String::new();
    }
    if dropped("passive_corner") {
        found.passive_corner = String::new();
    } else if kept.iter().any(|k| k == "passive_corner") {
        found.passive_corner = condition.passive_corner.clone();
    }
    if dropped("temperature") {
        found.temperature = MessageField::none();
    }
    if dropped("supply") {
        found.vdd = MessageField::none();
    }
    found
        .swept
        .retain(|swept| match test.assigned.get(&swept.name) {
            Some(axis) => !dropped(axis),
            None => true,
        });
    found
}
