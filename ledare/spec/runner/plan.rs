// SPDX-FileCopyrightText: Lumiary AB
// SPDX-License-Identifier: GPL-3.0-only

//! A spec check's plan: every call on its types' programs that plans its
//! tests' simulations (decisions/specs.md, "The runner plans a spec check
//! as calls on its types' programs, ..."). Each test that the check runs,
//! at each of its conditions, reads each of its measures' instances, alone
//! or as a population around it, the Monte Carlo samples or the gradients'
//! cases of the condition, each at the instance's own condition where it
//! states one (`at`): a plan's call, its id `<test>/<index>/<measure>/<sample>`
//! as the Python check's entry's was, with its instance's parameters
//! evaluated there and its fixture built there, each fixture once among its
//! type's requests, by its testbench's name, which its content names.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use buffa::MessageField;
use buffa_descriptor::reflect::{DynamicMessage, ReflectMessageMut, Value as Field};
use buffa_descriptor::{DescriptorPool, FieldDescriptor};
use pdk_rust_proto::ledare::Pdk;
use quantity::evaluator::Value;
use reference_kinds::Kind;
use spec_format::axes::TestAxes;
use spec_format::model::{
    Bench, Expression, Fixture, Instance, Measure, Reference, Spec, Test, argument, measure,
};
use spec_format::{At, Binds, FieldType, Formulas, MeasurementType, Owned, Values, field_type};
use spec_report_rust_proto::ledare::spec_report::Netlist;

use crate::BlockUnderTest;
use crate::compile;
use crate::conditions::{
    Condition, Mask, SupplyCap, ablated, gradients, has_duplicate_authored, monte_carlo,
    overridden, resolve, supply_cap,
};
use crate::groups;
use crate::hooks::fixture_of;
use crate::limit_units;
use crate::lookup::{LookupCache, base_fixture_view, insert_view_probe, mistaken, net_refusal};
use crate::matching::{agrees, branches};
use crate::protocol;
use crate::scope::{Messages, Owner, Scope, evaluated, evaluated_list, number_of};
use crate::testbench::built;

/// The kinds of simulation that a target's checks may leave out
/// (`unsimulated`), by its key, as ledare/listing.bzl's `UNSIMULATED`:
/// a test that measures a population of the kind is left out.
pub const UNSIMULATED: &[(&str, &str)] = &[
    ("gradients", "gradients(bench().<instance>)"),
    (
        "monte_carlo",
        "monte_carlo(bench().<instance>, samples = n)",
    ),
];

/// What a spec check plans from: its block's bench and spec, the
/// descriptors of the block's messages and of its types, which `pool`
/// holds, its types, what its block's Python wrote of it, and its schedule's
/// stages and its target's unsimulated kinds.
pub struct Check<'a> {
    pub bench: &'a Bench,
    pub spec: &'a Spec,
    /// The bench's file and the spec's, as an error names them.
    pub bench_file: &'a str,
    pub spec_file: &'a str,
    pub pool: Arc<DescriptorPool>,
    pub types: &'a [MeasurementType],
    pub block: &'a BlockUnderTest,
    pub messages: &'a Messages,
    /// The stages that the block's schedule allocates a search.
    pub stages: u32,
    pub unsimulated: &'a [String],
    /// Whether the check leaves the tests that need the block's drawn
    /// layout to the check after layout (`needs_layout`): a check before
    /// layout of a block with a layout, which reads none of its cells.
    pub defers_layout: bool,
}

/// The population that a measure reads, by `UNSIMULATED`'s key.
fn kind(measure: &spec_format::model::Measure) -> Option<&'static str> {
    match measure.population {
        Some(measure::Population::MonteCarlo(_)) => Some("monte_carlo"),
        Some(measure::Population::Gradients(_)) => Some("gradients"),
        None => None,
    }
}

/// The tests of `spec` that a check runs when its target leaves out the
/// simulations of `unsimulated`: every test but
/// those that measure a population of one of those kinds; or why there are
/// none, or a kind that names no simulation or that no test measures.
pub fn simulated<'s>(spec: &'s Spec, unsimulated: &[String]) -> Result<Vec<&'s Test>, String> {
    for name in unsimulated {
        let Some((_, declared)) = UNSIMULATED.iter().find(|(key, _)| key == name) else {
            let keys: Vec<&str> = UNSIMULATED.iter().map(|(key, _)| *key).collect();
            return Err(format!(
                "unsimulated: {name} is no simulation that a spec check leaves out; those are {}",
                keys.join(", ")
            ));
        };
        let measured = spec
            .tests
            .iter()
            .flat_map(|test| &test.measures)
            .any(|found| kind(found) == Some(name.as_str()));
        if !measured {
            return Err(format!(
                "unsimulated names {name}, but the spec has no test that measures {declared}: remove it"
            ));
        }
    }
    let kept: Vec<&Test> = spec
        .tests
        .iter()
        .filter(|test| {
            !test
                .measures
                .iter()
                .any(|found| kind(found).is_some_and(|k| unsimulated.iter().any(|u| u == k)))
        })
        .collect();
    if kept.is_empty() {
        return Err("unsimulated leaves none of the spec's tests to run".to_string());
    }
    Ok(kept)
}

/// Why `test` needs the block's drawn layout, which a check before layout
/// of a block with a layout reads none of, or None: a measure of the
/// gradients' cases, which shift each finger by its place in the drawn
/// cell, or an expectation that reads the drawn cell's size,
/// `layout().area` or `layout().width`. A read of the wiring's coupling
/// (`layout().coupling`) needs none: before layout it is 0 of every
/// aggressor.
pub fn needs_layout(test: &Test) -> Option<String> {
    let gradients: Vec<&str> = test
        .measures
        .iter()
        .filter(|found| matches!(found.population, Some(measure::Population::Gradients(_))))
        .map(|found| found.name.as_str())
        .collect();
    if !gradients.is_empty() {
        return Some(format!(
            "it measures {} under the gradients across the die, which shift each finger by its place in the drawn cell",
            gradients.join(", ")
        ));
    }
    spec_format::test_reads_layout_size(test)
        .then(|| "it reads the drawn cell's size, layout().area or layout().width".to_string())
}

/// The tests of a check: those that it runs, those that it leaves to the
/// check after layout, as they need the drawn layout, each with why
/// (`needs_layout`), and, where the spec marks tests `run_only`, those
/// marks keep (`kept`) and those that they leave out, each in the spec's
/// order.
pub struct Tests<'s> {
    pub run: Vec<&'s Test>,
    pub left_to_layout: Vec<(&'s Test, String)>,
    pub run_only: Option<RunOnly<'s>>,
}

/// What the spec's `run_only` marks narrow a check to: the marked tests that
/// it runs or leaves to the check after layout, and the tests that it would
/// otherwise run, which the marks leave out (decisions/specs.md, "The tests
/// that a spec marks `run_only` are all that its checks run, ...").
pub struct RunOnly<'s> {
    pub kept: Vec<&'s Test>,
    pub left_out: Vec<&'s Test>,
}

/// The tests of `spec` that a check runs, those that its target's
/// `unsimulated` leaves (`simulated`), of those only the tests marked
/// `run_only` where the spec marks any, and of those, where it
/// `defers_layout`, the tests that need the drawn layout, which it leaves
/// to the check after layout. A check that leaves every test so runs
/// none, which is no error: the check after layout runs them; it is an
/// error where `unsimulated` leaves none, or where it leaves none of the
/// marked tests.
pub fn checked<'s>(
    spec: &'s Spec,
    unsimulated: &[String],
    defers_layout: bool,
) -> Result<Tests<'s>, String> {
    let mut found = Tests {
        run: Vec::new(),
        left_to_layout: Vec::new(),
        run_only: None,
    };
    let mut simulated = simulated(spec, unsimulated)?;
    if spec.tests.iter().any(|test| test.run_only.is_set()) {
        let (kept, left_out): (Vec<&Test>, Vec<&Test>) = simulated
            .into_iter()
            .partition(|test| test.run_only.is_set());
        if kept.is_empty() {
            let marked: Vec<&str> = spec
                .tests
                .iter()
                .filter(|test| test.run_only.is_set())
                .map(|test| test.name.as_str())
                .collect();
            return Err(format!(
                "run_only marks {}, which unsimulated leaves out, so the check would run no test",
                marked.join(", ")
            ));
        }
        simulated = kept.clone();
        found.run_only = Some(RunOnly { kept, left_out });
    }
    for test in simulated {
        match needs_layout(test).filter(|_| defers_layout) {
            Some(why) => found.left_to_layout.push((test, why)),
            None => found.run.push(test),
        }
    }
    Ok(found)
}

/// What planning produces for one measurement type: the calls and fixture views
/// that the type's program sees (`requests`), and the PDK, full fixtures and
/// per-call conditions that only the deck compiler, decoder and spec view read
/// (`compile_inputs`).
#[derive(Debug, PartialEq)]
pub struct PlannedType {
    pub requests: protocol::Requests,
    pub compile_inputs: protocol::CompileInputs,
}

/// Whether `block` is an extracted post-layout netlist check.
pub fn is_extracted(block: &BlockUnderTest) -> bool {
    block
        .report
        .as_option()
        .is_some_and(|report| report.netlist.as_known() == Some(Netlist::EXTRACTED))
}

/// Whether `pdks`, an optional PDK filter (`pdks = ["<pdk>"]`), applies on
/// `pdk_name`: always where `pdks` is empty, else when `pdk_name` is listed.
pub fn pdk_matches(pdks: &[Reference], pdk_name: &str) -> bool {
    pdks.is_empty() || pdks.iter().any(|p| p.name == pdk_name)
}

/// Validates that every PDK named in any test's `after_layout.pdks` belongs to
/// `block_pdks`, when `block_pdks` is non-empty.
pub fn validate_block_pdks(spec: &Spec, block_pdks: &[String]) -> Result<(), Vec<String>> {
    if block_pdks.is_empty() {
        return Ok(());
    }
    let mut errors = Vec::new();
    let known = block_pdks.join(", ");
    for test in &spec.tests {
        if let Some(after) = test.after_layout.as_option() {
            for pdk in &after.pdks {
                if !block_pdks.iter().any(|b| b == &pdk.name) {
                    errors.push(format!(
                        "test {}: after_layout's pdks names {:?}, which is not among the block's PDKs ({known})",
                        test.name, pdk.name
                    ));
                }
            }
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors)
    }
}

/// Effective Monte Carlo sample count for `found` on `test` for the given
/// netlist and PDK, or `None` if `found` is not a Monte Carlo measure.
pub fn effective_samples(
    test: &Test,
    found: &Measure,
    extracted: bool,
    pdk_name: &str,
) -> Option<u32> {
    let Some(measure::Population::MonteCarlo(mc)) = &found.population else {
        return None;
    };
    if extracted
        && let Some(after) = test.after_layout.as_option()
        && after.samples > 0
        && pdk_matches(&after.pdks, pdk_name)
    {
        return Some(after.samples);
    }
    Some(mc.samples)
}

/// Resolved execution parameters of one `Test` on a given `Pdk` and netlist
/// (`SCHEMATIC` vs `EXTRACTED`), shared by planning, reporting and views.
#[derive(Clone, Debug)]
pub struct EffectiveTest {
    /// All resolved pre-layout conditions on `pdk` (after `supply_cap`).
    pub full_conditions: Vec<Condition>,
    /// Indices into `full_conditions` that this check actually runs, in run
    /// order. Preserving full-list indices as `<index>` in call IDs keeps
    /// curves, figures, returned fields and samples aligned in `view/spec`.
    pub run_indices: Vec<usize>,
    /// `(full_conditions, subset_conditions)` when `after_layout.conditions`
    /// actively narrowed this `EXTRACTED` check.
    pub subset_conditions: Option<(u32, u32)>,
    /// `(measure, full_samples, subset_samples)` for each Monte Carlo measure
    /// narrowed by `after_layout.samples` on this `EXTRACTED` check.
    pub sample_subsets: Vec<(String, u32, u32)>,
    /// Why `after_layout` narrowed this check (empty when no subset applies).
    pub subset_why: String,
    /// Indices into `full_conditions` of `after_layout.conditions` where it
    /// applies to `pdk`, on both checks, so that what holds of the subset is
    /// held before layout too; none where it doesn't.
    pub after_layout_indices: Option<Vec<usize>>,
    /// Indices into `full_conditions` that this check would run but for the
    /// conditions of the test's `run_only` mark, in run order: `run_indices`
    /// where the test states none.
    pub unmarked_run_indices: Vec<usize>,
}

/// Resolves `test`'s full conditions, validates any `after_layout.conditions`
/// subset on `pdk` (on both schematic and extracted checks when `pdks`
/// matches), and computes the active run indices and Monte Carlo sample
/// subsets for `(extracted, pdk)`, of those indices only the conditions that
/// the test's `run_only` mark states, where it states any.
pub fn effective_test(
    test: &Test,
    formulas: &Formulas,
    spec_file: &str,
    pdk: &Pdk,
    extracted: bool,
) -> Result<EffectiveTest, String> {
    let expanded = formulas.expanded(&test.conditions, &test.added, spec_file)?;
    let full_conditions = resolve(&expanded, pdk)?;
    let mut run_indices: Vec<usize> = (0..full_conditions.len()).collect();
    let mut subset_conditions = None;
    let mut sample_subsets = Vec::new();
    let mut subset_why = String::new();
    let mut after_layout_indices = None;

    if let Some(after) = test.after_layout.as_option()
        && pdk_matches(&after.pdks, &pdk.name)
    {
        if !after.conditions.is_empty() {
            let after_expanded = formulas.expanded(&after.conditions, &after.added, spec_file)?;
            if has_duplicate_authored(&after_expanded)? {
                return Err(format!(
                    "test {}: after_layout's conditions contain a duplicate condition on {}",
                    test.name, pdk.name
                ));
            }
            let resolved_subset = resolve(&after_expanded, pdk)?;
            if resolved_subset.is_empty() {
                return Err(format!(
                    "test {}: after_layout's conditions resolve to no conditions",
                    test.name
                ));
            }
            let mut distinct_full: Vec<&Condition> = Vec::new();
            for cond in &full_conditions {
                if !distinct_full.contains(&cond) {
                    distinct_full.push(cond);
                }
            }
            let mut seen_subset: Vec<&Condition> = Vec::new();
            let mut subset_indices = Vec::with_capacity(resolved_subset.len());
            for cond in &resolved_subset {
                if seen_subset.contains(&cond) {
                    return Err(format!(
                        "test {}: after_layout's conditions contain a duplicate condition on {}",
                        test.name, pdk.name
                    ));
                }
                seen_subset.push(cond);
                let Some(pos) = full_conditions.iter().position(|full| full == cond) else {
                    return Err(format!(
                        "test {}: after_layout's conditions include a condition that is not in \
                         the test's pre-layout conditions on {}",
                        test.name, pdk.name
                    ));
                };
                subset_indices.push(pos);
            }
            if subset_indices.len() >= distinct_full.len() {
                return Err(format!(
                    "test {}: after_layout's conditions ({}) cover all {} pre-layout conditions \
                     on {}: omit conditions from after_layout",
                    test.name,
                    subset_indices.len(),
                    distinct_full.len(),
                    pdk.name
                ));
            }
            after_layout_indices = Some(subset_indices.clone());
            if extracted {
                let full_len = u32::try_from(full_conditions.len()).expect("conditions fit in u32");
                let sub_len = u32::try_from(subset_indices.len()).expect("conditions fit in u32");
                run_indices = subset_indices;
                subset_conditions = Some((full_len, sub_len));
            }
        }
        if extracted && after.samples > 0 {
            for found in &test.measures {
                if let Some(measure::Population::MonteCarlo(mc)) = &found.population {
                    sample_subsets.push((found.name.clone(), mc.samples, after.samples));
                }
            }
        }
        if subset_conditions.is_some() || !sample_subsets.is_empty() {
            subset_why = after
                .why
                .as_option()
                .map(|r| r.why.clone())
                .unwrap_or_default();
        }
    }

    // A reading's mark's conditions, intersected with those that the check
    // runs, as a look's `where` chooses among them: each kept that agrees
    // with a condition of a branch of the mark's on every axis that the
    // branch names, by its index in the full list, so that its calls are the
    // whole check's. None kept is refused, as the marked test would run
    // nothing; a branch that keeps none of this test's is no error, as one
    // formula may mark tests of other conditions.
    let unmarked_run_indices = run_indices.clone();
    if let Some(marked) = test.run_only.as_option()
        && !marked.conditions.is_empty()
    {
        let marked_expanded = formulas.expanded(&marked.conditions, &marked.added, spec_file)?;
        let mut kept = vec![false; full_conditions.len()];
        for branch in branches(&marked_expanded) {
            let branch = spec_format::Expanded::product(&branch);
            let named = TestAxes::of(&branch);
            for choice in resolve(&branch, pdk)? {
                for &index in &run_indices {
                    if agrees(&full_conditions[index], &choice, &named) {
                        kept[index] = true;
                    }
                }
            }
        }
        run_indices.retain(|&index| kept[index]);
        if run_indices.is_empty() {
            return Err(format!(
                "test {}: run_only's conditions keep none of the {} condition{} that the check \
                 runs it at on {}",
                test.name,
                unmarked_run_indices.len(),
                if unmarked_run_indices.len() == 1 {
                    ""
                } else {
                    "s"
                },
                pdk.name
            ));
        }
    }

    Ok(EffectiveTest {
        full_conditions,
        run_indices,
        subset_conditions,
        sample_subsets,
        subset_why,
        after_layout_indices,
        unmarked_run_indices,
    })
}

/// Every type's calls and compile inputs that plan `check`'s tests, by the
/// type's name, each type of `check.types` with its requests (empty where no
/// test reads it) and its compile inputs; or every reason that it can't plan
/// them.
pub fn plan(check: &Check) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    plan_kept(check, &Own::default())
}

/// What a pool of a look's own plans of its tests beside what a check's
/// plan does, as `spec_lowered` lowers a look's queries that simulate to
/// them (proposals/done/looks.md, steps 8 and 9); a check's plan has none of it.
#[derive(Clone, Debug, Default)]
pub struct Own {
    /// Of each test that keeps some samples alone, by its name, their seeds:
    /// of each Monte Carlo population only those samples, sample *k* seed
    /// *k*, each by its place in the whole population, which its call's id
    /// keeps, a call of no population planned whatever they are.
    pub seeds: BTreeMap<String, Vec<u32>>,
    /// Of each test whose calls save nets inside the block under test, by
    /// its name, their paths, which each call's compile inputs hold
    /// (`CompileCall.saves`) and `gather` gives each of its simulations
    /// where its type doesn't probe them.
    pub saves: BTreeMap<String, Vec<String>>,
    /// Of each test whose calls meter devices' terminals inside the block
    /// under test, by its name, their paths, which each call's compile
    /// inputs hold (`CompileCall.meters`) and `gather` gives each of its
    /// simulations; each is walked of each call's fixture before any type
    /// runs, and one that no look meters is refused there.
    pub meters: BTreeMap<String, Vec<String>>,
    /// Of each test whose calls read the voltage at a connection inside the block
    /// under test, by its name, the connections' paths: each is walked of each
    /// call's fixture before any type runs, which each call's compile inputs
    /// hold (`CompileCall.readings`) and `gather` gives each of its
    /// simulations.
    pub readings: BTreeMap<String, Vec<String>>,
    /// Of each instance of the check's bench that a look writes or alters,
    /// by its name, the parts that are the look's, which read the spec's
    /// formulas, the look's, at the call's condition, where the rest reads
    /// the bench's.
    pub owned: BTreeMap<String, Owned>,
    /// Of each measure that is a wiring ablation, by its test's name and its
    /// own, what each of its cases leaves out of the block's wiring, none of
    /// the case of all of it: its population at each condition, each by its
    /// place, which its call's id keeps (`spec_wiring_cases`).
    pub ablated: BTreeMap<(String, String), Vec<Option<compile::WiringAblation>>>,
}

/// As [`plan`], of a pool of a look's own, its tests what `own` says of
/// them beside it: each test's kept samples, its calls' saves, and its
/// instances' parts that are the look's (`Own`). A check's plan keeps every
/// sample, saves nothing and reads its bench alone.
pub fn plan_kept(check: &Check, own: &Own) -> Result<BTreeMap<String, PlannedType>, Vec<String>> {
    planned(check, own).map(|(planned, _)| planned)
}

/// The nets that the loop breaks of `check`'s tests cut in modules extracted
/// from a layout, by module, each as the flat schematic names it
/// (`sim_compile_cut::Cut::net`): what [`plan_kept`] finds on the way, or why
/// it can't plan them. A reduction of the wiring keeps these nets' wires
/// whole, so that a break finds the cut that the extraction has.
pub fn broken_nets(check: &Check, own: &Own) -> Result<BrokenNets, Vec<String>> {
    planned(check, own).map(|(_, broken)| broken)
}

/// Nets by the name of the extracted module that they are of.
pub type BrokenNets = BTreeMap<String, BTreeSet<String>>;

type Planned = (BTreeMap<String, PlannedType>, BrokenNets);

fn planned(check: &Check, own: &Own) -> Result<Planned, Vec<String>> {
    // Each file's formulas, each converted or expanded once.
    let bench_formulas =
        Formulas::of(&check.bench.formulas, check.bench_file).map_err(|why| vec![why])?;
    let spec_formulas =
        Formulas::of(&check.spec.formulas, check.spec_file).map_err(|why| vec![why])?;
    let mut planner = Planner {
        check,
        formulas: &bench_formulas,
        spec_formulas: &spec_formulas,
        planned: check
            .types
            .iter()
            .map(|found| {
                let entry = PlannedType {
                    requests: protocol::Requests::default(),
                    compile_inputs: protocol::CompileInputs {
                        // The block's choices of its simulator's estimates,
                        // which `gather` gives each Monte Carlo sample
                        // (`StageSimulations.estimates`), so that the pool's
                        // identity binds them.
                        estimates: check.block.taken.clone(),
                        ..Default::default()
                    },
                };
                (found.name.clone(), entry)
            })
            .collect(),
        lookups: LookupCache::new(),
        broken: BrokenNets::new(),
        errors: Vec::new(),
        own,
    };
    let tests = checked(check.spec, check.unsimulated, check.defers_layout)
        .map_err(|why| vec![why])?
        .run;
    let pdk = check
        .block
        .pdk
        .as_option()
        .ok_or_else(|| vec!["the block under test names no PDK".to_string()])?;
    let cap = supply_cap(pdk).map_err(|why| vec![why])?;
    let extracted = is_extracted(check.block);
    let mut planned_tests: Vec<(&Test, EffectiveTest)> = Vec::with_capacity(tests.len());
    let mut grouped = Vec::new();
    for test in tests {
        let effective = effective_test(test, &spec_formulas, check.spec_file, pdk, extracted)
            .map_err(|why| vec![why])?;
        // A reduction over conditions' groups, of the conditions as they
        // resolve, the PDK's cap among them, held before any solve.
        if spec_format::axes::reduces_over_conditions(test) {
            let expanded = spec_formulas
                .expanded(&test.conditions, &test.added, check.spec_file)
                .map_err(|why| vec![why])?;
            let points = groups::Points::of(TestAxes::of(&expanded), &effective.full_conditions)
                .map_err(|why| vec![format!("{}: test {}: {why}", check.spec_file, test.name)])?;
            grouped.extend(
                groups::held(test, &points, &spec_formulas)
                    .into_iter()
                    .map(|why| format!("{}: {why}", check.spec_file)),
            );
            // A subset after layout runs each group whole or not at all,
            // held on both checks, as after_layout's subset is.
            if let Some(subset) = &effective.after_layout_indices {
                grouped.extend(
                    groups::whole_after_layout(test, &points, &spec_formulas, subset)
                        .into_iter()
                        .map(|why| format!("{}: {why}", check.spec_file)),
                );
            }
            // A reading's mark runs each group whole or not at all too.
            if effective.run_indices != effective.unmarked_run_indices {
                grouped.extend(
                    groups::whole_marked(test, &points, &spec_formulas, &effective.run_indices)
                        .into_iter()
                        .map(|why| format!("{}: {why}", check.spec_file)),
                );
            }
        }
        planned_tests.push((test, effective));
    }
    if !grouped.is_empty() {
        return Err(grouped);
    }
    let full_for_limits: Vec<(&Test, Vec<Condition>)> = planned_tests
        .iter()
        .map(|(test, eff)| (*test, eff.full_conditions.clone()))
        .collect();
    let limit_errors = limit_units::check_plan_limits(check, &full_for_limits);
    if !limit_errors.is_empty() {
        return Err(limit_errors);
    }
    for (test, effective) in &planned_tests {
        for &index in &effective.run_indices {
            let condition = &effective.full_conditions[index];
            for found in &test.measures {
                let samples = effective_samples(test, found, extracted, &pdk.name);
                planner.measure(test, index, condition, found, samples, cap.as_ref());
            }
        }
    }
    if planner.errors.is_empty() {
        Ok((planner.planned, planner.broken))
    } else {
        planner.errors.dedup();
        Err(planner.errors)
    }
}

struct Planner<'c> {
    check: &'c Check<'c>,
    /// The bench's formulas, which its fixtures and instances read.
    formulas: &'c Formulas,
    /// The spec's formulas, of a look's own pool the look's, which the
    /// parts of an instance that the look writes or alters read.
    spec_formulas: &'c Formulas,
    planned: BTreeMap<String, PlannedType>,
    /// Memoized probe resolution across calls that share a fixture.
    lookups: LookupCache,
    /// The nets that the breaks planned so far cut ([`broken_nets`]).
    broken: BrokenNets,
    errors: Vec<String>,
    /// What a pool of a look's own plans beside (`plan_kept`).
    own: &'c Own,
}

impl Planner<'_> {
    /// The calls of `found`, a measure of `test` at its condition `index`,
    /// `condition`: one, or one a sample or case of its population.
    fn measure(
        &mut self,
        test: &Test,
        index: usize,
        condition: &Condition,
        found: &spec_format::model::Measure,
        mc_samples: Option<u32>,
        cap: Option<&SupplyCap>,
    ) {
        let check = self.check;
        let named = &found.instance.name;
        let Some(instance) = check.bench.measurements.iter().find(|i| &i.name == named) else {
            self.errors.push(format!(
                "{}: the bench has no measurement {named}",
                check.bench_file
            ));
            return;
        };
        let type_name = &instance.r#type.name;
        let Some(measurement) = check.types.iter().find(|t| &t.name == type_name) else {
            self.errors.push(format!(
                "{}: {named} is of {type_name}, which the bench's types don't hold",
                check.bench_file
            ));
            return;
        };
        let cases = (self.own.ablated).get(&(test.name.clone(), found.name.clone()));
        let population = match (&found.population, cases) {
            (Some(measure::Population::MonteCarlo(population)), _) => monte_carlo(
                condition,
                mc_samples.unwrap_or(population.samples),
                Mask::of(population).as_ref(),
            ),
            (Some(measure::Population::Gradients(_)), _) => gradients(condition),
            (None, Some(cases)) => ablated(condition, cases),
            (None, None) => vec![condition.clone()],
        };
        // Each sample that the test keeps, by its place in the population:
        // of a test that `kept` names, a call of no population, which has
        // no seed, and each sample whose seed it lists; of any other, every
        // one.
        let kept = self.own.seeds.get(&test.name);
        let planned: Vec<(usize, &Condition)> = population
            .iter()
            .enumerate()
            .filter(|(_, at)| kept.is_none_or(|seeds| at.sample == 0 || seeds.contains(&at.sample)))
            .collect();
        // A measure of which the test keeps no sample plans nothing, and
        // takes no stage of the schedule; one that plans a call of a
        // search takes its stages, whichever samples it plans.
        if planned.is_empty() && kept.is_some() {
            return;
        }
        if measurement.search && measurement.max_stages > check.stages {
            self.errors.push(format!(
                "{}/{index}/{}: {type_name} requires {} stages; BUILD allocates {}",
                test.name, found.name, measurement.max_stages, check.stages
            ));
            return;
        }
        for (sample, at) in planned {
            let own = match instance.at.as_option() {
                Some(over) => overridden(at, over, cap),
                None => at.clone(),
            };
            let id = format!("{}/{index}/{}/{sample}", test.name, found.name);
            let saves = self
                .own
                .saves
                .get(&test.name)
                .map_or(&[][..], Vec::as_slice);
            let meters = self
                .own
                .meters
                .get(&test.name)
                .map_or(&[][..], Vec::as_slice);
            let readings = self
                .own
                .readings
                .get(&test.name)
                .map_or(&[][..], Vec::as_slice);
            match self.call(instance, measurement, &own, &id, (saves, meters, readings)) {
                Ok(()) => {}
                Err(why) => self.errors.push(format!("{id}: {why}")),
            }
        }
    }

    /// The plan's call `id` on `instance`, of `measurement`, at `condition`,
    /// saving the nets, metering the terminals and reading the voltages at
    /// the connections of `looked`, a look's, beside its type's probes: the
    /// parts of the instance that a look writes or alters evaluated by the
    /// spec's formulas, the look's, and the rest by the bench's.
    fn call(
        &mut self,
        instance: &Instance,
        measurement: &MeasurementType,
        condition: &Condition,
        id: &str,
        looked: (&[String], &[String], &[String]),
    ) -> Result<(), String> {
        let (saves, meters, readings) = looked;
        let check = self.check;
        let pdk = check.block.pdk.as_option().ok_or("no PDK")?;
        let vdd = condition.vdd(pdk)?;
        let none = BTreeMap::new();
        // The bench's formulas at the call's condition, its instance's own
        // where it states one, each evaluated once, when first read.
        let formulas = Values::new(self.formulas, check.bench_file);
        let bench_scope = Scope {
            messages: check.messages,
            condition,
            vdd,
            local: &none,
            formulas: &formulas,
            block: None,
        };
        // What a look writes of the instance reads the look's formulas, of
        // the lowered spec, at the same condition.
        let look_formulas = Values::new(self.spec_formulas, check.spec_file);
        let look_scope = Scope {
            formulas: &look_formulas,
            ..bench_scope
        };
        let owner = self.own.owned.get(&instance.name).map(|owned| Owner {
            owned,
            scope: &look_scope,
            file: check.spec_file,
        });
        let (fixture, local) = fixture_of(
            check.bench,
            &instance.fixture,
            &bench_scope,
            check.bench_file,
            owner,
        )?;
        let scope = Scope {
            local: &local,
            ..bench_scope
        };
        let testbench = built(fixture, &scope, dut(check)?, check.bench_file)?;
        let fixture_name = testbench
            .testbench
            .as_option()
            .map(|package| package.top.clone())
            .ok_or("a fixture without its testbench")?;
        let parameters = parameters(check, instance, measurement, fixture, &bench_scope, owner)?;
        let Inside {
            probes: call_probes,
            terminals,
        } = inside(&check.pool, instance, measurement)?;
        // A terminal's own walk, before any type runs, through the
        // schematic of an extracted block (ledare/sim/compile/terminal.rs).
        for terminal in &terminals {
            if let Some((module, net)) = resolved_terminal(&testbench, terminal)? {
                self.broken.entry(module).or_default().insert(net);
            }
        }
        // A look's meter's, before any type runs, by the walk that a
        // break's shares, with the meter's rules: what it refuses after
        // layout, inside a block extracted from its layout, the compile
        // program refuses (proposals/done/looks.md, step 15).
        for terminal in meters {
            resolved_meter(&testbench, terminal)?;
        }
        if let Some(held) = self
            .planned
            .get(&measurement.name)
            .ok_or("a type without its requests")?
            .compile_inputs
            .fixtures
            .get(&fixture_name)
            && held != &testbench
        {
            return Err(format!(
                "two fixtures of different content are named {fixture_name}"
            ));
        }
        // A diode's side that is read, its diffusion's, of the PDK's diode
        // classes.
        let side = |cell: &str| sim_compile_reading::diode_side(pdk, cell);
        let mut resolved_probes = Vec::with_capacity(call_probes.len());
        for probe in &call_probes {
            let Probed { kind, path } = probe;
            // A device's terminal or an instance's port, whose voltage its
            // simulations read, walked before any type runs
            // (proposals/done/names_and_terminals.md, "Only what an author
            // writes is read so").
            if kind.is_connection() {
                if let Some(why) = mistaken(&testbench, *kind, path) {
                    return Err(why);
                }
                resolved_probes.push(self.lookups.resolve_reading(
                    &measurement.name,
                    &fixture_name,
                    &testbench,
                    path,
                    side,
                )?);
                continue;
            }
            if let Some(why) = net_refusal(&testbench, path) {
                return Err(why);
            }
            let found =
                self.lookups
                    .resolve_probe(&measurement.name, &fixture_name, &testbench, path)?;
            resolved_probes.push(protocol::Probe {
                path: found.path,
                inside: found.inside,
                net: found.net,
                ..Default::default()
            });
        }
        // A look's voltages at connections, each walked before any type runs.
        for path in readings {
            self.lookups.resolve_reading(
                &measurement.name,
                &fixture_name,
                &testbench,
                path,
                side,
            )?;
        }
        let entry = self
            .planned
            .get_mut(&measurement.name)
            .ok_or("a type without its requests")?;
        if !entry.compile_inputs.fixtures.contains_key(&fixture_name) {
            let view = base_fixture_view(&testbench)?;
            entry
                .compile_inputs
                .fixtures
                .insert(fixture_name.clone(), testbench);
            entry.requests.views.insert(fixture_name.clone(), view);
        }
        if !resolved_probes.is_empty() {
            let view = entry
                .requests
                .views
                .get_mut(&fixture_name)
                .ok_or("a fixture without its view")?;
            for probe in resolved_probes {
                insert_view_probe(view, probe);
            }
        }
        entry.requests.requests.push(protocol::Request {
            id: id.to_string(),
            parameters: MessageField::some(parameters),
            fixture: fixture_name.clone(),
            call: Some(protocol::request::Call::Plan(Box::default())),
            ..Default::default()
        });
        entry.compile_inputs.calls.push(protocol::CompileCall {
            id: id.to_string(),
            fixture: fixture_name,
            condition: MessageField::some(condition.proto()),
            saves: saves.to_vec(),
            meters: meters.to_vec(),
            readings: readings.to_vec(),
            ..Default::default()
        });
        Ok(())
    }
}

/// A path that a `ledare.Probe` role binds, and whether the file says that it
/// names a net or a connection.
pub struct Probed {
    pub kind: Kind,
    pub path: String,
}

impl Probed {
    /// `reference`, which the checker held to the role's kinds.
    fn of(reference: &Reference) -> Result<Probed, String> {
        Ok(Probed {
            kind: spec_format::references::kind(reference).ok_or_else(|| {
                format!(
                    "a probe says no kind: {}",
                    ledare_literals::quoted(&reference.name)
                )
            })?,
            path: reference.name.clone(),
        })
    }
}

/// The paths inside the block under test that an instance binds to its type's
/// roles, each in argument order: where a voltage is read (`ledare.Probe`), and
/// where a loop breaks (`ledare.Terminal`).
pub struct Inside {
    pub probes: Vec<Probed>,
    pub terminals: Vec<String>,
}

/// The paths that `instance`, of `measurement`, whose parameters' descriptors
/// `pool` holds, binds inside the block under test.
pub fn inside(
    pool: &DescriptorPool,
    instance: &Instance,
    measurement: &MeasurementType,
) -> Result<Inside, String> {
    let descriptor = pool
        .message_by_name(&measurement.parameters)
        .ok_or_else(|| format!("the descriptors have no {}", measurement.parameters))?;
    let mut found = Inside {
        probes: Vec::new(),
        terminals: Vec::new(),
    };
    for given in &instance.arguments {
        let names = match &given.value {
            Some(argument::Value::Reference(one)) => std::slice::from_ref(&**one),
            Some(argument::Value::References(many)) => &many.names,
            _ => continue,
        };
        let Some(FieldType::Role { role, .. }) = descriptor
            .field_by_name(&given.name)
            .map(|field| field_type(pool, field))
        else {
            continue;
        };
        for name in names {
            match role.binds {
                Binds::Probe => found.probes.push(Probed::of(name)?),
                Binds::Terminal => found.terminals.push(name.name.clone()),
                Binds::Net | Binds::Element(_) => {}
            }
        }
    }
    Ok(found)
}

/// That `path`, a terminal that a look meters, names one of `fixture`'s by
/// the walk that a break's shares, with the meter's rules
/// (`sim_compile_terminal::metered_with`), through the schematic of an
/// extracted block; or why it doesn't, in its words.
fn resolved_meter(fixture: &compile::Fixture, path: &str) -> Result<(), String> {
    let package = fixture
        .testbench
        .as_option()
        .ok_or("a fixture without its testbench")?;
    sim_compile_terminal::metered_with(package, path, |module| {
        fixture
            .annotated
            .iter()
            .find(|annotated| annotated.module == module)
            .and_then(|annotated| annotated.schematic.as_option())
    })?;
    Ok(())
}

/// The terminal `path` that a `ledare.Terminal` role binds, found in
/// `fixture`'s testbench by the terminal walk, an extracted block's devices
/// through its source schematic (`Annotated.schematic`), and there, the cut
/// at which a break splits its net, of the fingers that the block's places
/// name (ledare/sim/compile/cut.rs); or why it names none, or there is none,
/// which is the call's error, before any type runs. Gives the extracted
/// module and the net that the cut is of; nothing for a device of a
/// schematic, whose break needs no cut.
pub fn resolved_terminal(
    fixture: &compile::Fixture,
    path: &str,
) -> Result<Option<(String, String)>, String> {
    let package = fixture
        .testbench
        .as_option()
        .ok_or("a fixture without its testbench")?;
    let annotated = |module: &str| {
        fixture
            .annotated
            .iter()
            .find(|annotated| annotated.module == module)
    };
    let found = sim_compile_terminal::terminal_with(package, path, |module| {
        annotated(module).and_then(|annotated| annotated.schematic.as_option())
    })?;
    let Some(extracted) = &found.extracted else {
        return Ok(None);
    };
    let module = package
        .modules
        .iter()
        .find(|module| module.name == extracted.module)
        .ok_or_else(|| format!("the testbench has no module {}", extracted.module))?;
    let own = annotated(&extracted.module);
    let schematic = own
        .and_then(|own| own.schematic.as_option())
        .ok_or_else(|| format!("{} has no schematic", extracted.module))?;
    let places: Option<Vec<(&str, &str)>> =
        own.and_then(|own| own.places.as_option()).map(|places| {
            places
                .places
                .iter()
                .map(|place| (place.instance.as_str(), place.device.as_str()))
                .collect()
        });
    let cut = sim_compile_cut::cut(
        module,
        schematic,
        places.as_deref(),
        &extracted.device,
        found.pin,
    )
    .map_err(|refusal| format!("terminal {}: {refusal}", ledare_literals::quoted(path)))?;
    Ok(Some((module.name.clone(), cut.net)))
}

/// `instance`'s parameters, a message of `measurement`'s parameters
/// type, each argument evaluated in `scope`, of the bench's file, or where
/// a look writes it, of `owner`, in its scope, of the look's, and each role
/// bound to what its argument names of `fixture`.
fn parameters(
    check: &Check,
    instance: &Instance,
    measurement: &MeasurementType,
    fixture: &Fixture,
    bench_scope: &Scope,
    owner: Option<Owner>,
) -> Result<protocol::Packed, String> {
    let pool = &check.pool;
    let mut message = DynamicMessage::new_by_name(pool.clone(), &measurement.parameters)
        .ok_or_else(|| format!("the descriptors have no {}", measurement.parameters))?;
    let descriptor = pool.message(message.message_index());
    for given in &instance.arguments {
        let name = &given.name;
        let (scope, file) = match owner {
            Some(owner) if owner.owned.argument(name) => (owner.scope, owner.file),
            _ => (bench_scope, check.bench_file),
        };
        let field = descriptor
            .field_by_name(name)
            .ok_or_else(|| format!("{} has no parameter {name}", measurement.name))?;
        let value = match (field_type(pool, field), &given.value) {
            (FieldType::Role { role, repeated }, Some(argument::Value::Reference(one)))
                if !repeated =>
            {
                bound(check, fixture, role.binds, role.message, name, &one.name)?
            }
            (FieldType::Role { role, repeated }, Some(argument::Value::References(many)))
                if repeated =>
            {
                let mut roles = Vec::new();
                for one in &many.names {
                    roles.push(bound(
                        check,
                        fixture,
                        role.binds,
                        role.message,
                        name,
                        &one.name,
                    )?);
                }
                Field::List(roles)
            }
            (FieldType::Role { role, repeated }, Some(argument::Value::SourcesFor(sf)))
                if repeated =>
            {
                Field::List(
                    sf.sources
                        .iter()
                        .map(|one| bound(check, fixture, role.binds, role.message, name, &one.name))
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
            (FieldType::Quantity(_), Some(argument::Value::Expression(expression))) => {
                let found = evaluated(expression, scope, file)?;
                Field::Message(quantity(pool, &found)?)
            }
            (
                field_type @ (FieldType::Real | FieldType::Integer(_)),
                Some(argument::Value::Expression(expression)),
            ) => number(field, &field_type, expression, scope, file, name)?,
            (
                field_type @ (FieldType::RealList | FieldType::IntegerList(_)),
                Some(argument::Value::Expressions(expressions)),
            ) => {
                let each = format!("each of {name}");
                let mut numbers = Vec::new();
                for expression in &expressions.values {
                    numbers.push(number(field, &field_type, expression, scope, file, &each)?);
                }
                Field::List(numbers)
            }
            // A list of the block's read whole, `plates = r().plates`.
            (FieldType::QuantityList(_), Some(argument::Value::Expression(expression))) => {
                Field::List(evaluated_list(expression, scope, file, |found| {
                    quantity(pool, &found).map(Field::Message)
                })?)
            }
            (FieldType::QuantityList(_), Some(argument::Value::Expressions(expressions))) => {
                let mut quantities = Vec::new();
                for expression in &expressions.values {
                    let found = evaluated(expression, scope, file)?;
                    quantities.push(Field::Message(quantity(pool, &found)?));
                }
                Field::List(quantities)
            }
            // A list of the block's numbers read whole, `codes = r().codes`,
            // each held to its field as an element of a list of them is.
            (
                field_type @ (FieldType::RealList | FieldType::IntegerList(_)),
                Some(argument::Value::Expression(expression)),
            ) => {
                let each = format!("each of {name}");
                Field::List(evaluated_list(expression, scope, file, |found| {
                    number_of(field, &field_type, &found, &each)
                })?)
            }
            // An empty list, which reads as one of names, of none.
            (
                FieldType::QuantityList(_) | FieldType::RealList | FieldType::IntegerList(_),
                Some(argument::Value::References(none)),
            ) if none.names.is_empty() => Field::List(Vec::new()),
            (FieldType::Bool, Some(argument::Value::Flag(flag))) => Field::Bool(flag.value),
            (FieldType::String, Some(argument::Value::Reference(text))) => {
                Field::String(text.name.clone())
            }
            _ => {
                return Err(format!(
                    "{name} of {} is given a value of another kind than its field",
                    measurement.name
                ));
            }
        };
        message
            .try_set(field, value)
            .map_err(|error| format!("{name}: {error}"))?;
    }
    Ok(protocol::Packed {
        type_name: measurement.parameters.clone(),
        payload: message.encode_to_vec(),
        ..Default::default()
    })
}

/// A role's message, of the full name `message`, binding `name`, what
/// `field` names of `fixture`: never its ground, which the testbench
/// names `gnd`, SPICE's node 0, whose voltage is no measurement's.
fn bound(
    check: &Check,
    fixture: &Fixture,
    binds: Binds,
    message: &str,
    field: &str,
    name: &str,
) -> Result<Field, String> {
    if binds == Binds::Net && name == fixture.ground.name {
        return Err(format!(
            "{field} binds {name}, {}'s ground, which the testbench names gnd, SPICE's node 0: a role binds another net",
            fixture.name
        ));
    }
    let mut role = DynamicMessage::new_by_name(check.pool.clone(), message)
        .ok_or_else(|| format!("the descriptors have no {message}"))?;
    set(&mut role, "name", Field::String(name.to_string()))?;
    Ok(Field::Message(role))
}

/// The block under test, as a fixture of it alone.
fn dut<'c>(check: &'c Check) -> Result<&'c compile::Fixture, String> {
    check
        .block
        .dut
        .as_option()
        .ok_or_else(|| "the block under test has no circuit".to_string())
}

/// `value` as a `ledare.Quantity` of `pool`, in its unit.
fn quantity(pool: &Arc<DescriptorPool>, value: &Value) -> Result<DynamicMessage, String> {
    let mut message = DynamicMessage::new_by_name(pool.clone(), "ledare.Quantity")
        .ok_or("the descriptors have no ledare.Quantity")?;
    set(&mut message, "value", Field::F64(value.value))?;
    set(&mut message, "unit", Field::String(value.unit.clone()))?;
    Ok(message)
}

/// `message`'s field `name` set to `value`, by the field of its own
/// descriptor, which buffa's reflection tells by its address.
pub(crate) fn set(message: &mut DynamicMessage, name: &str, value: Field) -> Result<(), String> {
    let pool = message.pool().clone();
    let descriptor = pool.message(message.message_index());
    let field = descriptor
        .field_by_name(name)
        .ok_or_else(|| format!("{} has no field {name}", descriptor.full_name()))?;
    message
        .try_set(field, value)
        .map_err(|error| format!("{name}: {error}"))
}

/// `expression`, evaluated in `scope`, as the value of `name`, of `field`,
/// a number (`Real`) or an integer, or of an element of a list of them
/// (`RealList`, `IntegerList`): of no dimension, and an integer whole and
/// in its field's range; or why not, at the expression's place in `file`,
/// as an evaluation's error is, since a list's elements share one call.
fn number(
    field: &FieldDescriptor,
    field_type: &FieldType,
    expression: &Expression,
    scope: &Scope,
    file: &str,
    name: &str,
) -> Result<Field, String> {
    let placed = |why: String| match At::of(&expression.place) {
        Some(at) => format!("{file}:{}:{}: {why}", at.line, at.column),
        None => format!("{file}: {why}"),
    };
    let found = evaluated(expression, scope, file)?;
    number_of(field, field_type, &found, name).map_err(placed)
}
